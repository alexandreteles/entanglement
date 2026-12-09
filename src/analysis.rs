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

use std::collections::{BTreeMap, BTreeSet};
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
    let mut groups = BTreeMap::<PathBuf, BTreeSet<PathBuf>>::new();
    for path in paths {
        let path = path?;
        groups
            .entry(input::path_identity(&path)?)
            .or_default()
            .insert(path);
    }

    let parsed: Vec<_> = groups
        .into_iter()
        .par_bridge()
        .map_init(
            || Worker::new(Selection::default()).map_err(|error| error.to_string()),
            |worker, (target, aliases)| match worker {
                Ok(worker) => {
                    worker.selection = selection_for(&target);
                    worker
                        .analyze_target(target, aliases.into_iter().collect())
                        .map(|file| file.map(|file| (file.facts.path.clone(), project(file))))
                }
                Err(error) => Err(error.clone().into()),
            },
        )
        .collect::<Result<Vec<_>>>()?;
    let mut files: Vec<_> = parsed.into_iter().flatten().collect();
    files.sort_by(|left, right| left.0.cmp(&right.0));
    Ok(files.into_iter().map(|(_, file)| file).collect())
}

#[cfg(test)]
#[path = "../tests/unit/analysis_selection.rs"]
mod selection_tests;
