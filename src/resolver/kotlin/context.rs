use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

use super::*;

use super::{Snapshot, build};

mod dependencies;
mod source;

pub(super) use dependencies::{conventional_source_edge, source_set_reaches};
use dependencies::{project_dependencies, transitive_closure};
pub(crate) use source::ProjectCache;
pub(super) use source::SourceContext;
use source::source_context;

type ProjectIndexes = (
    HashMap<PathBuf, BTreeMap<String, BTreeSet<build::ProjectDependency>>>,
    HashMap<PathBuf, BTreeMap<String, BTreeSet<String>>>,
);

impl<'a> Index<'a> {
    pub(super) fn new(
        facts: &'a [FileFactsView<'a>],
        snapshot: &'a Snapshot,
        graph: &'a ProgramGraph<'a>,
        cache: &mut ProjectCache,
        contexts: &[HashSet<usize>],
    ) -> Self {
        let sources = facts
            .iter()
            .zip(contexts)
            .map(|(fact, contexts)| {
                if contexts.is_empty() {
                    SourceContext::default()
                } else {
                    source_context(fact.target, snapshot, cache)
                }
            })
            .collect::<Vec<_>>();
        let active_sources = sources
            .iter()
            .zip(contexts)
            .filter(|(_, contexts)| !contexts.is_empty())
            .map(|(source, _)| source);
        let (dependencies, source_edges) = project_indexes(active_sources.clone(), snapshot, cache);
        let mut visible_modules =
            HashMap::<String, HashMap<Option<String>, BTreeSet<String>>>::new();
        for source in active_sources {
            visible_modules
                .entry(source.module.clone())
                .or_default()
                .entry(source.source_set.clone())
                .or_insert_with(|| {
                    dependencies
                        .get(&source.project_root)
                        .map_or_else(BTreeSet::new, |graph| {
                            transitive_closure(
                                &source.gradle_module,
                                graph,
                                source.source_set.as_deref(),
                            )
                        })
                });
        }
        let (candidates, by_name, by_file, companions_by_owner, member_names_by_owner) =
            indexed_candidates(&sources, graph);
        Self {
            graph,
            sources,
            candidates,
            by_name,
            by_file,
            companions_by_owner,
            member_names_by_owner,
            visible_modules,
            source_edges,
            argument_evidence: RefCell::default(),
        }
    }
}

fn project_indexes<'source>(
    sources: impl Iterator<Item = &'source SourceContext>,
    snapshot: &Snapshot,
    cache: &mut ProjectCache,
) -> ProjectIndexes {
    let mut dependencies = HashMap::new();
    let mut source_edges = HashMap::new();
    for source in sources {
        dependencies
            .entry(source.project_root.clone())
            .or_insert_with(|| project_dependencies(&source.project_root, snapshot, cache));
        source_edges
            .entry(source.module_root.clone())
            .or_insert_with(|| source_set_edges(&source.module_root, snapshot, cache));
    }
    (dependencies, source_edges)
}

fn source_set_edges(
    module_root: &Path,
    snapshot: &Snapshot,
    cache: &mut ProjectCache,
) -> BTreeMap<String, BTreeSet<String>> {
    let mut edges = BTreeMap::new();
    for name in ["build.gradle.kts", "build.gradle"] {
        for (child, parents) in &cache.script(module_root.join(name), snapshot).source_edges {
            edges
                .entry(child.clone())
                .or_insert_with(BTreeSet::new)
                .extend(parents.iter().cloned());
        }
    }
    edges
}

type IndexedCandidates<'a> = (
    Vec<Candidate<'a>>,
    HashMap<String, Vec<usize>>,
    Vec<Vec<usize>>,
    HashMap<OwnerKey<'a>, Vec<usize>>,
    HashMap<OwnerKey<'a>, BTreeSet<&'a str>>,
);

fn indexed_candidates<'a>(
    sources: &[SourceContext],
    graph: &'a ProgramGraph<'a>,
) -> IndexedCandidates<'a> {
    let file_count = sources.len().min(graph.file_count());
    let mut candidates = Vec::new();
    let mut by_name = HashMap::<String, Vec<usize>>::new();
    let mut by_file = vec![Vec::new(); sources.len()];
    let mut companions_by_owner = HashMap::<OwnerKey<'a>, Vec<usize>>::new();
    let mut member_names_by_owner = HashMap::<OwnerKey<'a>, BTreeSet<&'a str>>::new();
    for (file, file_candidates) in by_file.iter_mut().enumerate().take(file_count) {
        for symbol in graph.symbols_for_file(file) {
            let Some(candidate) = candidate_for_symbol(candidates.len(), file, symbol, graph)
            else {
                continue;
            };
            let index = candidate.candidate_index;
            by_name
                .entry(candidate.name.clone())
                .or_default()
                .push(index);
            file_candidates.push(index);
            if !candidate.owner.is_empty() {
                member_names_by_owner
                    .entry((candidate.package, candidate.owner))
                    .or_default()
                    .insert(candidate.definition.name.as_str());
            }
            if candidate
                .declaration
                .is_some_and(|item| item.kind == DeclarationKind::CompanionObject)
            {
                companions_by_owner
                    .entry((candidate.package, candidate.owner))
                    .or_default()
                    .push(index);
            }
            candidates.push(candidate);
        }
    }
    (
        candidates,
        by_name,
        by_file,
        companions_by_owner,
        member_names_by_owner,
    )
}

fn candidate_for_symbol<'a>(
    candidate_index: usize,
    file: usize,
    symbol: &'a crate::graph::ProgramSymbol<'a>,
    graph: &'a ProgramGraph<'a>,
) -> Option<Candidate<'a>> {
    let context_id = symbol.scope.context_id;
    let mut semantic = graph.semantic(file, context_id, Some(ResolutionFamily::KotlinModules));
    semantic.clone().next()?;
    let definition = symbol.definition;
    let package = semantic
        .find_map(|semantic| semantic.semantic.context.as_ref())
        .map_or(definition.module.0.as_slice(), |context| {
            context.package.as_slice()
        });
    let declaration = definition.declaration.as_deref();
    let is_local = graph.is_local_definition(file, definition);
    Some(Candidate {
        candidate_index,
        symbol: &symbol.semantic_id,
        file,
        definition,
        package,
        owner: declaration.map_or(&[][..], |declaration| declaration.owner.as_slice()),
        declaration,
        is_local,
    })
}
