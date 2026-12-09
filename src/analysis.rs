//! Parse source files and derive language-independent metrics.

pub(crate) mod c_family;
mod c_family_metrics;
mod c_family_views;
mod csharp;
mod facts;
mod injections;
mod metrics;
mod worker;

pub(crate) use worker::{ParsedFile, Worker};

use std::collections::BTreeMap;
use std::path::PathBuf;

use rayon::prelude::*;

use crate::Result;
use crate::input;
use crate::metrics::selection::Selection;

/// Prepare configured language views after all source and manifest edits are present.
pub(crate) fn prepare(
    files: &mut [ParsedFile],
    other: &[crate::model::FileFacts],
    selection: Selection,
    snapshot: &mut crate::snapshot::Snapshot,
) -> Result<()> {
    c_family::prepare(files, selection, snapshot)?;
    csharp::prepare(files, other, selection, snapshot)
}

/// Analyze each supported target once and keep its logical paths as aliases.
pub(crate) fn analyze_paths<I, T: Send>(
    paths: I,
    selection: Selection,
    project: impl Fn(ParsedFile) -> T + Sync,
) -> Result<Vec<T>>
where
    I: IntoIterator<Item = Result<PathBuf>>,
    I::IntoIter: Send,
{
    analyze_paths_for(paths, |_| selection, project)
}

/// Analyze each supported target once using a per-target metric selection.
pub(crate) fn analyze_paths_for<I, T: Send>(
    paths: I,
    selection_for: impl Fn(&PathBuf) -> Selection + Sync,
    project: impl Fn(ParsedFile) -> T + Sync,
) -> Result<Vec<T>>
where
    I: IntoIterator<Item = Result<PathBuf>>,
    I::IntoIter: Send,
{
    let raw_paths = paths.into_iter().collect::<Result<Vec<_>>>()?;
    let registry = crate::languages::Registry::shared()?;
    // Canonicalize and select languages in parallel while preserving unsupported
    // aliases of supported canonical targets.
    let entries = raw_paths
        .into_par_iter()
        .map(
            |path| -> Result<(PathBuf, PathBuf, Option<crate::languages::LanguageChoice>)> {
                let choice = registry.select_file(&path)?;
                let target = input::path_identity(&path)?;
                Ok((target, path, choice))
            },
        )
        .collect::<Result<Vec<_>>>()?;

    let mut groups =
        BTreeMap::<PathBuf, BTreeMap<PathBuf, Option<crate::languages::LanguageChoice>>>::new();
    for (target, path, choice) in entries {
        groups.entry(target).or_default().insert(path, choice);
    }
    let tasks: Vec<_> = groups
        .into_iter()
        .filter_map(|(target, aliases)| {
            let mut selected: Option<(PathBuf, crate::languages::LanguageChoice)> = None;
            let mut alias_paths = Vec::with_capacity(aliases.len());
            for (path, choice) in aliases {
                if selected.is_none()
                    && let Some(choice) = choice
                {
                    selected = Some((path.clone(), choice));
                }
                alias_paths.push(path);
            }
            let (primary_path, choice) = selected?;
            Some((target, primary_path, alias_paths, choice))
        })
        .collect();

    let mut files = tasks
        .into_par_iter()
        .map_init(
            || Worker::new(Selection::default()).map_err(|error| error.to_string()),
            |worker, (target, path, aliases, choice)| match worker {
                Ok(worker) => {
                    worker.selection = selection_for(&target);
                    worker
                        .analyze_selected_aliases(target, path, aliases, choice)
                        .map(|file| (file.facts.path.clone(), project(file)))
                }
                Err(error) => Err(error.clone().into()),
            },
        )
        .collect::<Result<Vec<_>>>()?;
    files.sort_by(|left, right| left.0.cmp(&right.0));
    Ok(files.into_iter().map(|(_, file)| file).collect())
}

#[cfg(test)]
#[path = "../tests/unit/analysis_selection.rs"]
mod selection_tests;
