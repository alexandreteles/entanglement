use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use rayon::iter::{Either, IntoParallelIterator, ParallelIterator};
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
    let analyzed = analysis::analyze_paths_for(
        source_paths,
        |entry| {
            if patched_targets.contains(entry) {
                patch_selection
            } else {
                selection
            }
        },
        |parsed| {
            if patched_targets.contains(&parsed.facts.target)
                || super::needs_prepare_retention(&parsed)
            {
                Either::Left(parsed)
            } else {
                Either::Right(parsed.facts)
            }
        },
    )?;
    let (mut retained, untouched): (Vec<_>, Vec<_>) = analyzed
        .into_par_iter()
        .partition_map(std::convert::identity);
    if single && retained.is_empty() && untouched.is_empty() {
        return Err("The selected file has no supported language".into());
    }
    let prepare_selection = if retained.iter().any(|file| {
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
    analysis::prepare(
        &mut retained,
        &untouched,
        prepare_selection,
        &mut before_snapshot,
    )?;
    let retained_targets: HashSet<PathBuf> = retained
        .iter()
        .map(|file| file.facts.target.clone())
        .collect();
    let mut existing_targets = retained_targets.clone();
    existing_targets.extend(untouched.iter().map(|file| file.target.clone()));

    let mut before = untouched;
    before.extend(retained.iter().map(|file| file.facts.clone()));
    before.sort_by(|left, right| left.path.cmp(&right.path));
    let before_kotlin_cache = if selection.needs_resolution() {
        resolver::resolve_with_snapshot(&mut before, selection, &before_snapshot)
    } else {
        resolver::KotlinProjectCache::default()
    };
    let before_structure = selection
        .includes(Metric::Structure)
        .then(|| crate::structure::analyze(&before, scope, &before_snapshot, before_kotlin_cache));

    let (before_patched, untouched) =
        split_before_facts(before, &patched_targets, &retained_targets);

    let mut after_snapshot = before_snapshot.clone();
    let mut worker = analysis::Worker::new(patch_selection)?;
    let changes: Vec<_> = patches
        .iter()
        .map(|patch| {
            apply_file_patch(
                &mut worker,
                &mut retained,
                &mut existing_targets,
                &root,
                patch,
                &after_snapshot,
            )
        })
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
        &mut retained,
        &untouched,
        after_prepare_selection,
        &mut after_snapshot,
    )?;
    let mut after = untouched;
    after.extend(retained.into_iter().map(|file| file.facts));
    after.sort_by(|left, right| left.path.cmp(&right.path));
    let after_kotlin_cache = if selection.needs_resolution() {
        resolver::resolve_with_snapshot(&mut after, selection, &after_snapshot)
    } else {
        resolver::KotlinProjectCache::default()
    };
    let structure = before_structure.map(|before| {
        let mut report =
            crate::structure::analyze(&after, scope, &after_snapshot, after_kotlin_cache);
        report.state.snapshot.removed_paths = changes
            .iter()
            .filter(|change| change.paths.new_path.is_none())
            .filter_map(|change| change.paths.old_path.as_ref())
            .map(|path| path.display().to_string())
            .collect();
        crate::structure::compare(before, report)
    });
    let after_by_target: HashMap<&Path, &model::FileFacts> = after
        .iter()
        .map(|file| (file.target.as_path(), file))
        .collect();
    let files = changes
        .into_iter()
        .map(|change| change.compare(&before_patched, &after_by_target, selection))
        .collect();
    drop(before_patched);
    Ok(model::AnalysisResult {
        structure,
        files: after.into_iter().map(|file| file.analysis).collect(),
        patch: Some(model::PatchAnalysis { files }),
        maintainability_index_bands: crate::metrics::maintainability::BANDS,
    })
}

/// Retain resolved before-facts only for patched targets and recycle untouched facts without cloning.
fn split_before_facts(
    before: Vec<model::FileFacts>,
    patched_targets: &HashSet<PathBuf>,
    retained_targets: &HashSet<PathBuf>,
) -> (HashMap<PathBuf, model::FileFacts>, Vec<model::FileFacts>) {
    let mut before_patched = HashMap::with_capacity(patched_targets.len());
    let mut untouched = Vec::with_capacity(before.len().saturating_sub(retained_targets.len()));
    for mut fact in before {
        if patched_targets.contains(&fact.target) {
            before_patched.insert(fact.target.clone(), fact);
        } else if !retained_targets.contains(&fact.target) {
            reset_resolution(&mut fact);
            untouched.push(fact);
        }
    }
    (before_patched, untouched)
}

fn reset_resolution(fact: &mut model::FileFacts) {
    fact.analysis.resolution.clear();
    for function in &mut fact.analysis.functions {
        let before_len = function.cognitive_contributions.len();
        function
            .cognitive_contributions
            .retain(|item| item.kind != "recursion");
        let removed = before_len - function.cognitive_contributions.len();
        function.cognitive_complexity = function.cognitive_complexity.saturating_sub(removed);
    }
}

fn apply_file_patch(
    worker: &mut analysis::Worker,
    parsed: &mut Vec<analysis::ParsedFile>,
    existing_targets: &mut HashSet<PathBuf>,
    root: &Path,
    patch: &input::FilePatch,
    source_snapshot: &snapshot::Snapshot,
) -> crate::Result<PatchChange> {
    let paths = PatchPaths::new(root, patch)?;
    paths.ensure_destination_available(existing_targets)?;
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
    if let Some(old_target) = &paths.old_target {
        existing_targets.remove(old_target);
    }
    if let Some(new_target) = &paths.new_target {
        existing_targets.insert(new_target.clone());
    }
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
        parsed.swap_remove(index);
    }
    if let Some(file) = new_file {
        parsed.push(file);
    }
}
