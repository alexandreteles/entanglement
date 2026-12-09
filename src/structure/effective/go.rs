use super::{Declaration, EffectiveDeclaration};
use crate::model::{FileFacts, Resolution};
use crate::structure::{
    extract,
    model::{CoverageStatus, RelationshipKind, ResolutionStatus, StructureSnapshot},
    types::TypeExpression,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

mod eligibility;
mod proofs;
mod signatures;

use eligibility::eligible;
use proofs::{receiver_proofs, requirements};
use signatures::method_signatures;

/// A structural interface proof. It does not create a nominal dependency.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Satisfaction {
    pub contract: String,
    pub receiver: String,
    pub status: CoverageStatus,
    pub members: Vec<String>,
}

pub(super) fn go_record<'a>(
    records: &'a BTreeMap<String, Declaration<'a>>,
    unit: &str,
) -> Option<&'a Declaration<'a>> {
    records
        .get(unit)
        .filter(|record| record.store.semantic.structure_language.as_deref() == Some("source.go"))
}

/// Prove method-set satisfaction only with complete, resolved signatures.
/// Generic substitutions and type-set constraints remain symbolic.
pub(super) fn analyze(
    facts: &[FileFacts],
    records: &BTreeMap<String, Declaration<'_>>,
    snapshot: &StructureSnapshot,
    resolver: &crate::resolver::StructuralResolver<'_>,
    declarations: &mut [EffectiveDeclaration],
) {
    if !records
        .values()
        .any(|record| record.store.semantic.structure_language.as_deref() == Some("source.go"))
    {
        return;
    }
    let packages = resolver.go_contexts();
    let signatures = method_signatures(facts, &packages);
    let contracts = declarations
        .iter()
        .filter(|declaration| {
            go_record(records, &declaration.unit).is_some_and(|record| {
                record.record.kind == "interface"
                    && packages.contains_key(&(record.file, record.store.semantic.context_id))
            }) && eligible(declaration, records, snapshot)
        })
        .cloned()
        .collect::<Vec<_>>();
    for declaration in declarations
        .iter_mut()
        .filter(|declaration| eligible(declaration, records, snapshot))
    {
        let Some(record) = go_record(records, &declaration.unit) else {
            continue;
        };
        if !packages.contains_key(&(record.file, record.store.semantic.context_id)) {
            continue;
        }
        declaration.satisfies = contracts
            .iter()
            .filter(|contract| contract.unit != declaration.unit)
            .filter_map(|contract| {
                requirements(contract, &signatures).map(|requirements| (contract, requirements))
            })
            .flat_map(|(contract, requirements)| {
                receiver_proofs(
                    declaration,
                    contract,
                    &requirements,
                    &signatures,
                    record.record.kind == "interface",
                )
            })
            .collect();
    }
}
