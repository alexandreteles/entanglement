use std::collections::{BTreeMap, BTreeSet};

use crate::graph::{DeclarationExecutionFacts, SemanticVisibility};
use crate::model::{
    ExecutionTarget, Reference, ReferenceAccess, ReferenceAnalysis, Resolution, SourceRange,
    SymbolId,
};

use super::StructuralMemberSelection;

/// Convert a deduplicated symbol set into `Unresolved`, `Exact`, or `Ambiguous`.
pub(super) fn symbols_to_resolution(symbols: impl IntoIterator<Item = SymbolId>) -> Resolution {
    let mut unique = symbols.into_iter().collect::<BTreeSet<_>>();
    match unique.len() {
        0 => Resolution::Unresolved,
        1 => Resolution::Exact(unique.pop_first().expect("one symbol")),
        _ => Resolution::Ambiguous(unique.into_iter().collect()),
    }
}

/// Combine full context outcomes without discarding unresolved or conflicting branches.
pub(super) fn agree_resolutions(outcomes: impl IntoIterator<Item = Resolution>) -> Resolution {
    let mut symbols = BTreeSet::new();
    let mut external = false;
    for outcome in outcomes {
        match outcome {
            Resolution::Exact(symbol) => {
                symbols.insert(symbol);
            }
            Resolution::Ambiguous(items) => symbols.extend(items),
            Resolution::External => external = true,
            Resolution::Unresolved => return Resolution::Unresolved,
        }
    }
    if external {
        return if symbols.is_empty() {
            Resolution::External
        } else {
            Resolution::Unresolved
        };
    }
    symbols_to_resolution(symbols)
}

/// Return the getter and/or setter executable ranges triggered by a property access.
pub(super) fn accessor_execution_ranges(
    access: Option<ReferenceAccess>,
    execution: &DeclarationExecutionFacts,
) -> Vec<SourceRange> {
    match access {
        Some(ReferenceAccess::Write) => execution.setter.into_iter().collect(),
        Some(ReferenceAccess::ReadWrite) => execution
            .getter
            .into_iter()
            .chain(execution.setter)
            .collect(),
        Some(ReferenceAccess::Read) => execution.getter.into_iter().collect(),
        None => Vec::new(),
    }
}

/// Append execution targets for the reference's enclosing caller scope.
pub(super) fn push_execution_targets(
    report: &mut ReferenceAnalysis,
    reference: &Reference,
    file_index: usize,
    context_id: usize,
    ranges: impl IntoIterator<Item = SourceRange>,
) {
    let Some(caller_start_byte) = reference.execution_owner.or(reference.call_owner) else {
        return;
    };
    report
        .execution_targets
        .extend(ranges.into_iter().map(|range| ExecutionTarget {
            caller_start_byte,
            file_index,
            context_id,
            range,
        }));
}

/// Build one structural member selection from resolved origins and their visibilities.
pub(super) fn structural_member_selection(
    owner: SymbolId,
    name: String,
    origins: impl IntoIterator<Item = (SymbolId, SemanticVisibility)>,
    obligations: Vec<String>,
) -> Option<StructuralMemberSelection> {
    let mut symbols = Vec::new();
    let mut visibility = BTreeMap::new();
    for (symbol, level) in origins {
        visibility.insert(symbol.clone(), format!("{level:?}").to_lowercase());
        symbols.push(symbol);
    }
    (!symbols.is_empty()).then_some(StructuralMemberSelection {
        owner,
        name,
        origins: symbols,
        visibility,
        obligations,
    })
}

/// Retain all items matching the smallest rank, including ties.
pub(super) fn best_ranked<T>(
    items: impl IntoIterator<Item = (usize, T)>,
) -> Option<(usize, Vec<T>)> {
    let mut best: Option<(usize, Vec<T>)> = None;
    for (rank, item) in items {
        match &mut best {
            Some((nearest, items)) if rank == *nearest => items.push(item),
            Some((nearest, _)) if rank > *nearest => {}
            _ => best = Some((rank, vec![item])),
        }
    }
    best
}
