mod adapters;
mod assembly;
mod comparison;
mod comparison_values;
mod cpp;
mod evidence;
mod go;
mod hierarchy;
mod members;
mod python;
mod selection;
mod types;

/// Compare established requirements, type structure, and selected bodies.
/// Reduced coverage produces a coverage event instead of a claimed removal.
pub(crate) use comparison::compare;
use hierarchy::{parent_map, provenance};
use members::{direct_members, member_id, symbol_member, symbol_unit};
use selection::candidates;
use types::{expand_alias, member_types};

use super::extract::{self, SyntaxDeclaration};
use super::model::*;
use super::types::TypeStructure;
use crate::model::{FileFacts, SemanticStore, SymbolId};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

/// A member requirement and its established implementation origin.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectiveMember {
    pub name: String,
    pub required: bool,
    pub optional: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub receiver: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub member_kind: Option<String>,
    pub origin: String,
    pub contracts: Vec<String>,
    pub visibility: String,
    pub body: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selection: Option<String>,
    pub provenance: Vec<String>,
    pub evidence: Vec<Evidence>,
}

/// Source-backed requirements and members for one declaration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectiveDeclaration {
    pub unit: String,
    pub evidence: Vec<Evidence>,
    pub status: CoverageStatus,
    pub members: Vec<EffectiveMember>,
    pub types: Vec<TypeStructure>,
    pub obligations: Vec<String>,
    pub conflicts: Vec<String>,
    pub satisfies: Vec<go::Satisfaction>,
}

pub(super) struct Declaration<'a> {
    pub(super) file: usize,
    pub(super) fact: &'a FileFacts,
    pub(super) store: &'a SemanticStore,
    pub(super) record: &'a SyntaxDeclaration,
}

struct Analysis<'a> {
    virtual_bases: BTreeSet<(&'a str, &'a str)>,
    facts: &'a [FileFacts],
    snapshot: &'a StructureSnapshot,
    declarations: BTreeMap<String, Declaration<'a>>,
    direct: BTreeMap<String, Vec<EffectiveMember>>,
    origin_to_unit: HashMap<String, String>,
    parents: BTreeMap<String, Vec<String>>,
    selections_by_unit: HashMap<String, Vec<crate::resolver::StructuralMemberSelection>>,
    relationships_by_source: HashMap<&'a str, Vec<&'a Relationship>>,
    member_types_by_origin: HashMap<String, Vec<&'a super::types::TypeExpression>>,
    declaration_evidence_by_unit: HashMap<String, Vec<Evidence>>,
    ambiguous: BTreeSet<String>,
}

/// Collect source-backed candidates and apply the selected language policy.
/// Unknown runtime structure and external obligations remain explicit.
pub(crate) fn analyze(
    facts: &[FileFacts],
    snapshot: &StructureSnapshot,
    source_snapshot: &crate::snapshot::Snapshot,
    resolver: &crate::resolver::StructuralResolver<'_>,
) -> Vec<EffectiveDeclaration> {
    let mut records = Vec::new();
    let mut declaration_evidence_by_unit = HashMap::<String, Vec<Evidence>>::new();
    let mut member_types_by_origin = HashMap::<String, Vec<&super::types::TypeExpression>>::new();
    for (file, fact, store, record) in extract::iter_records(facts) {
        if record.is_type {
            let unit = extract::type_id(fact, store, record);
            declaration_evidence_by_unit
                .entry(unit.clone())
                .or_default()
                .push(Evidence {
                    path: fact.analysis.path.clone(),
                    start: record.start,
                    end: record.end,
                    owner: unit.clone(),
                    detail: record.kind.clone(),
                });
            records.push((
                unit,
                Declaration {
                    file,
                    fact,
                    store,
                    record,
                },
            ));
        }
        if record.public && !record.types.is_empty() {
            let origin = member_id(fact, store, record);
            member_types_by_origin
                .entry(origin)
                .or_default()
                .extend(record.types.iter());
        }
    }
    let mut identities = BTreeSet::new();
    let ambiguous = records
        .iter()
        .filter(|(unit, _)| !identities.insert(unit.clone()))
        .map(|(unit, _)| unit.clone())
        .collect::<BTreeSet<_>>();
    let declarations_map: BTreeMap<String, Declaration<'_>> = records.into_iter().collect();
    let direct: BTreeMap<String, Vec<EffectiveMember>> = direct_members(facts)
        .into_iter()
        .filter(|(unit, _)| !ambiguous.contains(unit))
        .collect();
    let mut origin_to_unit = HashMap::new();
    for (source, members) in &direct {
        for member in members {
            origin_to_unit
                .entry(member.origin.clone())
                .or_insert_with(|| source.clone());
        }
    }
    let mut relationships_by_source = HashMap::<&str, Vec<&Relationship>>::new();
    for edge in &snapshot.relationships {
        relationships_by_source
            .entry(edge.source.as_str())
            .or_default()
            .push(edge);
    }
    let mut selections_by_unit =
        HashMap::<String, Vec<crate::resolver::StructuralMemberSelection>>::new();
    for selection in resolver.members(source_snapshot) {
        if let Some(unit) = symbol_unit(&selection.owner, &declarations_map) {
            selections_by_unit.entry(unit).or_default().push(selection);
        }
    }
    let analysis = Analysis {
        virtual_bases: snapshot
            .relationships
            .iter()
            .filter(|edge| {
                edge.kind == RelationshipKind::Inherit
                    && edge
                        .evidence
                        .iter()
                        .any(|item| item.detail == "virtual_base")
            })
            .map(|edge| (edge.source.as_str(), edge.target.as_str()))
            .collect(),
        facts,
        snapshot,
        declarations: declarations_map,
        direct,
        origin_to_unit,
        parents: parent_map(snapshot),
        selections_by_unit,
        relationships_by_source,
        member_types_by_origin,
        declaration_evidence_by_unit,
        ambiguous,
    };
    let declaration_entries: Vec<_> = analysis.declarations.iter().collect();
    let mut declarations: Vec<_> = declaration_entries
        .into_par_iter()
        .map(|(unit, declaration)| analysis.declaration(unit, declaration))
        .collect();
    go::analyze(
        facts,
        &analysis.declarations,
        snapshot,
        resolver,
        &mut declarations,
    );
    declarations
}
