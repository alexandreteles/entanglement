use std::collections::HashSet;
use std::path::{Path, PathBuf};

use tree_sitter::InputEdit;

use crate::metrics::selection::{Metric, Selection};
use crate::{analysis, input, model, resolver, snapshot};

use super::changes::PatchChange;
use super::patch_paths::PatchPaths;
use super::paths;

/// Apply a diff in memory and resolve the full before and after file sets.
///
/// A file target accepts one patch whose old path matches that file. A
/// directory target accepts patches relative to that directory. Reject empty
/// diffs and attempts to overwrite another file. Never write source bytes.
pub(super) fn analyze(
    path: &Path,
    diff: &Path,
    single: bool,
    selection: Selection,
    mut before_snapshot: snapshot::Snapshot,
) -> crate::Result<model::AnalysisResult> {
    let scope = if single || path.is_file() {
        "local"
    } else {
        "repo"
    };
    let diff = input::read_diff(diff)?;
    let patches = input::parse_diff(&diff)?;
    let (root, source_paths) = paths::patch_sources(path, &patches, single)?;
    let target = std::path::absolute(path)?;
    before_snapshot.csharp_root = Some(
        if target.is_file() && crate::languages::csharp::is_source(&target) {
            paths::nearest_project_root(&target, &root)?.to_owned()
        } else {
            root.clone()
        },
    );
    let patched_targets: HashSet<PathBuf> = patches
        .iter()
        .filter_map(|patch| patch.old_path.as_ref().map(|entry| root.join(entry)))
        .map(|entry| input::path_identity(&entry))
        .collect::<crate::Result<_>>()?;
    let patch_selection = selection.with_halstead_tokens(selection.includes(Metric::Halstead));
    let mut parsed = analysis::analyze_paths_for(
        source_paths,
        |target| {
            if patched_targets.contains(target) {
                patch_selection
            } else {
                selection
            }
        },
        std::convert::identity,
    )?;
    if single && parsed.is_empty() {
        return Err("The selected file has no supported language".into());
    }
    let prepare_selection = if parsed.iter().any(|file| {
        patched_targets.contains(&file.facts.target)
            && matches!(
                file.language.as_str(),
                "source.c" | "source.cpp" | "source.cs" | "source.razor"
            )
    }) {
        patch_selection
    } else {
        selection
    };
    analysis::prepare(&mut parsed, &[], prepare_selection, &mut before_snapshot)?;
    let mut before: Vec<_> = parsed.iter().map(|file| file.facts.clone()).collect();
    if selection.needs_resolution() {
        resolver::resolve_with_snapshot(&mut before, selection, &before_snapshot);
    }
    let before_structure = selection
        .includes(Metric::Structure)
        .then(|| crate::structure::analyze(&before, scope, &before_snapshot));
    let mut after_snapshot = before_snapshot.clone();
    let mut worker = analysis::Worker::new(patch_selection)?;
    let changes: Vec<_> = patches
        .iter()
        .map(|patch| apply_file_patch(&mut worker, &mut parsed, &root, patch, &after_snapshot))
        .collect::<crate::Result<_>>()?;
    let after_prepare_selection = if changes.iter().any(|change| {
        change.paths.new_path.as_ref().is_some_and(|entry| {
            crate::languages::c_family::project::is_source(entry)
                || crate::languages::csharp::is_source(entry)
        })
    }) {
        patch_selection
    } else {
        selection
    };
    analysis::prepare(
        &mut parsed,
        &[],
        after_prepare_selection,
        &mut after_snapshot,
    )?;
    let mut after: Vec<_> = parsed.into_iter().map(|file| file.facts).collect();
    after.sort_by(|left, right| left.path.cmp(&right.path));
    if selection.needs_resolution() {
        resolver::resolve_with_snapshot(&mut after, selection, &after_snapshot);
    }
    let structure = before_structure.map(|before| {
        let mut report = crate::structure::analyze(&after, scope, &after_snapshot);
        report.state.snapshot.removed_paths = changes
            .iter()
            .filter(|change| change.paths.new_path.is_none())
            .filter_map(|change| change.paths.old_path.as_ref())
            .map(|path| path.display().to_string())
            .collect();
        crate::structure::compare(before, report)
    });
    let files = changes
        .into_iter()
        .map(|change| change.compare(&before, &after, selection))
        .collect();
    Ok(model::AnalysisResult {
        structure,
        files: after.into_iter().map(|file| file.analysis).collect(),
        patch: Some(model::PatchAnalysis { files }),
        maintainability_index_bands: crate::metrics::maintainability::BANDS,
    })
}

fn apply_file_patch(
    worker: &mut analysis::Worker,
    parsed: &mut Vec<analysis::ParsedFile>,
    root: &Path,
    patch: &input::FilePatch,
    source_snapshot: &snapshot::Snapshot,
) -> crate::Result<PatchChange> {
    let paths = PatchPaths::new(root, patch)?;
    paths.ensure_destination_available(parsed)?;
    let old_index = paths.old_index(parsed);
    let source = paths.source(parsed, old_index)?;
    let applied = source_snapshot.apply_patch(
        &source,
        patch,
        paths.old_path.as_deref(),
        paths.new_path.as_deref(),
    )?;
    let new_file = analyze_after_patch(
        worker,
        parsed,
        &paths,
        old_index,
        applied.source,
        &applied.edits,
    )?;
    replace_parsed_file(parsed, old_index, new_file);
    Ok(PatchChange {
        paths,
        edits: applied.edits,
    })
}

fn analyze_after_patch(
    worker: &mut analysis::Worker,
    parsed: &[analysis::ParsedFile],
    paths: &PatchPaths,
    old_index: Option<usize>,
    source: Vec<u8>,
    edits: &[InputEdit],
) -> crate::Result<Option<analysis::ParsedFile>> {
    let Some(path) = &paths.new_path else {
        if !source.is_empty() {
            return Err("A deletion patch must remove the complete file".into());
        }
        return Ok(None);
    };
    let analysis_path = paths.analysis_path(parsed, old_index, path);
    let Some(choice) = worker.select_file(analysis_path)? else {
        return Ok(None);
    };
    worker
        .analyze_selected_source(
            analysis_path,
            source,
            old_index.map(|index| &parsed[index]),
            edits,
            choice,
        )
        .map(Some)
}

fn replace_parsed_file(
    parsed: &mut Vec<analysis::ParsedFile>,
    old_index: Option<usize>,
    new_file: Option<analysis::ParsedFile>,
) {
    if let Some(index) = old_index {
        parsed.remove(index);
    }
    if let Some(file) = new_file {
        parsed.push(file);
    }
}
