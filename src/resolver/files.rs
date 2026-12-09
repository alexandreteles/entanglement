//! Resolve imports between files using language-neutral file-module facts.

use crate::graph::FileFactsView;

use rayon::prelude::*;

use crate::graph::ProgramGraph;
use crate::model::{ReferenceAnalysis, Resolution};

mod bindings;
mod exports;
pub(super) mod indexing;
mod layout;
mod references;
mod symbols;

use indexing::Index;

/// Build results for file-module languages without exposing another syntax parser.
pub(super) fn resolve(
    facts: &[FileFactsView<'_>],
    graph: &ProgramGraph<'_>,
) -> Vec<Option<Vec<ReferenceAnalysis>>> {
    if !facts
        .iter()
        .any(|fact| fact.resolution_family == crate::languages::ResolutionFamily::FileModules)
    {
        return vec![None; facts.len()];
    }
    let index = Index::new(facts, graph);
    facts
        .par_iter()
        .enumerate()
        .map(|(file, fact)| index.resolve_file(file, fact))
        .collect()
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Target {
    Symbol(crate::model::SymbolId),
    Namespace(usize),
    External,
    Unresolved,
}

fn to_resolution(targets: Vec<Target>) -> Resolution {
    super::outcomes::agree_resolutions(targets.into_iter().map(|target| match target {
        Target::Symbol(symbol) => Resolution::Exact(symbol),
        Target::External => Resolution::External,
        Target::Namespace(_) | Target::Unresolved => Resolution::Unresolved,
    }))
}

fn namespace_resolution(
    facts: &[FileFactsView<'_>],
    targets: &[Target],
    source: &str,
) -> Resolution {
    match targets {
        [Target::Namespace(target)] => Resolution::Exact(crate::model::SymbolId {
            file: facts[*target].analysis.path.clone(),
            module: crate::model::ModulePath::default(),
            name: source.to_owned(),
            kind: crate::model::DefinitionKind::Module,
            start_byte: 0,
        }),
        [Target::External] => Resolution::External,
        _ => Resolution::Unresolved,
    }
}

fn unique_targets(mut targets: Vec<Target>) -> Vec<Target> {
    targets.sort();
    targets.dedup();
    targets
}

/// Read static resource targets without adding compiler or runtime assumptions.
pub(super) fn structural_resources(
    facts: &[FileFactsView<'_>],
    graph: &ProgramGraph<'_>,
    sources: Vec<(usize, usize, crate::structure::resources::ResourceFact)>,
) -> Vec<(
    usize,
    usize,
    crate::structure::resources::ResourceFact,
    Resolution,
)> {
    let index = Index::new(facts, graph);
    sources
        .into_iter()
        .map(|(file, context, resource)| {
            let targets = if resource.dynamic {
                vec![Target::Unresolved]
            } else {
                index.resolve_resource(file, &resource.source)
            };
            let resolution = namespace_resolution(facts, &targets, &resource.source);
            (file, context, resource, resolution)
        })
        .collect()
}

/// Read module targets with the same import rules used by reference resolution.
pub(super) fn structural_modules(
    facts: &[FileFactsView<'_>],
    graph: &ProgramGraph<'_>,
) -> Vec<(usize, usize, usize, String, Resolution)> {
    let index = Index::new(facts, graph);
    facts
        .iter()
        .enumerate()
        .flat_map(|(file, fact)| {
            let sources = fact
                .imports()
                .filter_map(|import| {
                    import
                        .source
                        .as_ref()
                        .map(|source| (import.start_byte, import.end_byte, source))
                })
                .chain(fact.exports().filter_map(|export| {
                    export
                        .source
                        .as_ref()
                        .map(|source| (export.start_byte, export.end_byte, source))
                }));
            sources
                .map(|(start, end, source)| {
                    let targets = index.resolve_module(file, source);
                    let resolution = namespace_resolution(facts, &targets, source);
                    (file, start, end, source.clone(), resolution)
                })
                .collect::<Vec<_>>()
        })
        .collect()
}
