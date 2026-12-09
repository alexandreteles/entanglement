mod adapter_members;
mod adapter_ownership;
mod adapter_relations;
mod adapter_visibility;
mod c_family_modules;
mod canonical;
mod facts;
mod ownership;
mod references;
mod relationship_capture;
pub(crate) mod signatures;
pub(crate) use ownership::type_owner;
mod adapters;
mod capture;
use std::collections::BTreeMap;

use canonical::{canonical_modules, canonical_types};
use facts::{coverage, symbol_targets, units};
use relationship_capture::capture_relationships;

use super::model::*;
pub(crate) use super::syntax::{SyntaxDeclaration, SyntaxRelation};
use crate::model::{
    Definition, FileFacts, Reference, ReferenceKind, Resolution, SemanticStore, SymbolId,
};
pub(crate) use capture::capture;

type SymbolTargets = BTreeMap<(String, usize, String), (String, Option<String>)>;

/// Build module and type facts from the canonical stores and resolved references.
/// Embedded contexts retain their existing context IDs. Containment is not an edge.
pub(crate) fn snapshot(
    facts: &[FileFacts],
    scope: &str,
    source_snapshot: &crate::snapshot::Snapshot,
    resolver: &crate::resolver::StructuralResolver<'_>,
) -> StructureSnapshot {
    use rayon::prelude::*;
    let symbols = symbol_targets(facts);
    let relationships = facts
        .par_iter()
        .flat_map_iter(|fact| {
            let resolutions = relationship_capture::index_resolutions(fact);
            let mut local = Vec::new();
            for store in fact
                .contexts
                .iter()
                .filter(|store| store.semantic.csharp.is_none())
            {
                local.extend(capture_relationships(
                    facts,
                    fact,
                    store,
                    &symbols,
                    &resolutions,
                ));
            }
            local
        })
        .collect();
    let mut result = StructureSnapshot {
        scope: scope.to_owned(),
        units: units(facts),
        coverage: coverage(facts),
        relationships,
        ..Default::default()
    };
    canonical_modules(facts, resolver, &mut result.relationships);
    result.relationships.extend(c_family_modules::relationships(
        facts,
        &source_snapshot.c_project,
    ));
    canonical_types(
        facts,
        source_snapshot,
        resolver,
        &symbols,
        &mut result.relationships,
    );
    result
        .relationships
        .extend(super::resources::relationships(facts, resolver));
    result.relationships = deduplicate(result.relationships);
    result
}

pub(crate) fn containing_type<'a>(
    _fact: &FileFacts,
    store: &'a SemanticStore,
    position: usize,
) -> Option<&'a SyntaxDeclaration> {
    let enclosing = store
        .semantic
        .structure
        .iter()
        .filter(|record| record.start <= position && position < record.end)
        .min_by_key(|record| record.end - record.start)?;
    if enclosing.is_type {
        return Some(enclosing);
    }
    store
        .semantic
        .structure
        .iter()
        .filter(|record| {
            record.is_type
                && (record.start <= position && position < record.end
                    || enclosing
                        .owner
                        .last()
                        .is_some_and(|owner| owner == &record.name))
        })
        .min_by_key(|record| record.end - record.start)
}

pub(crate) fn iter_records(
    facts: &[FileFacts],
) -> impl Iterator<Item = (usize, &FileFacts, &SemanticStore, &SyntaxDeclaration)> {
    facts.iter().enumerate().flat_map(|(file, fact)| {
        fact.contexts.iter().flat_map(move |store| {
            store
                .semantic
                .structure
                .iter()
                .map(move |record| (file, fact, store, record))
        })
    })
}

pub(crate) fn find_symbol_record<'a>(
    facts: &'a [FileFacts],
    symbol: &SymbolId,
    predicate: impl Fn(&SyntaxDeclaration) -> bool,
) -> Option<(&'a FileFacts, &'a SemanticStore, &'a SyntaxDeclaration)> {
    let fact = facts
        .iter()
        .find(|fact| fact.analysis.path == symbol.file)?;
    fact.contexts
        .iter()
        .flat_map(|store| {
            store
                .semantic
                .structure
                .iter()
                .filter(|record| {
                    record.start <= symbol.start_byte
                        && symbol.start_byte < record.end
                        && record.name == symbol.name
                        && predicate(record)
                })
                .map(move |record| (fact, store, record))
        })
        .min_by_key(|(_, _, record)| record.end - record.start)
}

pub(crate) fn record_id(
    fact: &FileFacts,
    store: &SemanticStore,
    record: &SyntaxDeclaration,
) -> String {
    format!(
        "{}#{}:{}",
        fact.analysis.path,
        store
            .semantic
            .structure_language
            .as_deref()
            .unwrap_or("unknown"),
        qualified(record)
    )
}

pub(crate) fn type_id(
    fact: &FileFacts,
    store: &SemanticStore,
    record: &SyntaxDeclaration,
) -> String {
    format!("type:{}", record_id(fact, store, record))
}

pub(crate) fn qualified(record: &SyntaxDeclaration) -> String {
    record
        .owner
        .iter()
        .chain(std::iter::once(&record.name))
        .cloned()
        .collect::<Vec<_>>()
        .join("::")
}

fn module_id(path: &str) -> String {
    format!("module:{path}")
}

fn symbol_key(path: &str, definition: &Definition) -> (String, usize, String) {
    (
        path.to_owned(),
        definition.start_byte,
        definition.name.clone(),
    )
}
fn resolved_key(symbol: &SymbolId) -> (String, usize, String) {
    (symbol.file.clone(), symbol.start_byte, symbol.name.clone())
}

pub(super) fn resolve_symbol_target(
    resolution: Option<&Resolution>,
    written: &str,
    symbols: &SymbolTargets,
) -> (ResolutionStatus, String, Option<String>) {
    match resolution {
        Some(Resolution::Exact(symbol)) => match symbols.get(&resolved_key(symbol)) {
            Some((module, target)) => (ResolutionStatus::Resolved, module.clone(), target.clone()),
            None => (ResolutionStatus::Unresolved, written.to_owned(), None),
        },
        Some(other) => (
            crate::structure::resolution_status(other),
            written.to_owned(),
            None,
        ),
        None => (ResolutionStatus::Unresolved, written.to_owned(), None),
    }
}

pub(super) fn deduplicate(relationships: Vec<Relationship>) -> Vec<Relationship> {
    let mut edges = BTreeMap::<_, Relationship>::new();
    for relationship in relationships {
        let key = (
            relationship.source.clone(),
            relationship.target.clone(),
            relationship.kind,
            relationship.contract,
            relationship.ordered,
            relationship.resolution,
        );
        match edges.entry(key) {
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(relationship);
            }
            std::collections::btree_map::Entry::Occupied(mut entry) => {
                entry.get_mut().evidence.extend(relationship.evidence)
            }
        }
    }
    edges
        .into_values()
        .map(|mut edge| {
            edge.evidence.sort();
            edge.evidence.dedup();
            edge
        })
        .collect()
}
