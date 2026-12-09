use super::{ParsedFile, Worker};
use crate::languages::c_family::project::Project;
use crate::{Result, metrics::selection::Selection, snapshot::Snapshot};
use tree_sitter::{Node, Tree};

/// Select one physical metric view after all files and virtual build inputs exist.
pub(crate) fn prepare(
    files: &mut [ParsedFile],
    selection: Selection,
    snapshot: &mut Snapshot,
) -> Result<()> {
    if !files
        .iter()
        .any(|file| matches!(file.language.as_str(), "source.c" | "source.cpp"))
    {
        return Ok(());
    }
    let mut worker = Worker::new(selection)?;
    snapshot.c_project = Project::build(files, snapshot, |file| {
        if file
            .facts
            .path
            .extension()
            .is_some_and(|ext| ext == "h" || ext == "inc")
        {
            prefer_cpp(&mut worker, file)
        } else {
            Ok(file.language == "source.cpp")
        }
    })?;
    for file in files
        .iter_mut()
        .filter(|file| matches!(file.language.as_str(), "source.c" | "source.cpp"))
    {
        let (cpp, reason) = match snapshot.c_project.dialect(&file.facts.target) {
            Some(mode) => mode,
            None if file
                .facts
                .path
                .extension()
                .is_some_and(|ext| ext == "h" || ext == "inc") =>
            {
                (
                    prefer_cpp(&mut worker, file)?,
                    if snapshot.c_project.has_includer(&file.facts.target) {
                        "mixed_includers"
                    } else {
                        "standalone_syntax"
                    },
                )
            }
            None => (
                worker
                    .select_file(&file.facts.path)?
                    .is_some_and(|choice| choice.id == "source.cpp"),
                "extension",
            ),
        };
        let label = if cpp { "cpp" } else { "c" };
        if file.facts.analysis.language != label {
            let choice = worker
                .registry
                .select_injection(label)?
                .ok_or("Missing C-family grammar")?;
            *file = worker.analyze_selected_source(
                &file.facts.path,
                file.facts.source.to_vec(),
                Some(file),
                &[],
                choice,
            )?;
        }
        super::c_family_metrics::recover(file, &snapshot.c_project, &mut worker)?;
        if selection.needs_resolution() {
            super::c_family_views::collect(file, &mut snapshot.c_project, &mut worker)?;
        }
        if crate::languages::c_family::project::header(&file.facts.path) {
            file.facts.analysis.language_selection = Some(reason);
        }
    }
    Ok(())
}

fn prefer_cpp(worker: &mut Worker, file: &ParsedFile) -> Result<bool> {
    let tree = |worker: &mut Worker, label: &str| -> Result<Tree> {
        if file.facts.analysis.language == label {
            return Ok(file.tree.clone());
        }
        let choice = worker
            .registry
            .select_injection(label)?
            .ok_or("Missing C-family grammar")?;
        worker.parse_tree(&choice, &file.facts.source, &[], None)
    };
    let (c_errors, _) = quality(tree(worker, "c")?.root_node());
    let (cpp_errors, cpp_syntax) = quality(tree(worker, "cpp")?.root_node());
    Ok(cpp_errors < c_errors || cpp_syntax && (c_errors > 0 || cpp_errors == 0))
}

fn quality(root: Node<'_>) -> (usize, bool) {
    let mut errors = 0;
    let mut cpp = false;
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        errors += usize::from(node.is_error() || node.is_missing());
        cpp |= matches!(
            node.kind(),
            "namespace_definition"
                | "template_declaration"
                | "class_specifier"
                | "access_specifier"
                | "concept_definition"
                | "lambda_expression"
                | "alias_declaration"
                | "qualified_identifier"
                | "reference_declarator"
                | "using_declaration"
        );
        pending.extend(node.children(&mut node.walk()));
    }
    (errors, cpp)
}
