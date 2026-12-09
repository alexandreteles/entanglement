use super::{graph, model::*};
use std::collections::{BTreeMap, BTreeSet};

#[path = "delta/coverage.rs"]
mod coverage;
#[path = "delta/cycles.rs"]
mod cycles;
#[path = "delta/dependencies.rs"]
mod dependencies;
#[path = "delta/matching.rs"]
mod matching;
#[path = "delta/order.rs"]
mod order;

use coverage::coverage_lost;
use cycles::compare_cycles;
use dependencies::{changed_edges, compare_dependencies, compare_reachability};
use matching::rename_candidates;
use order::compare_order;

/// Compare stable identities with complete paths through both snapshots.
///
/// A lost unit or reduced coverage prevents claims of structural improvement.
/// Renames without a stable identity remain unmatched.
#[allow(dead_code)]
pub fn compare(before: &StructureSnapshot, after: &StructureSnapshot) -> StructuralDelta {
    compare_graphs(
        before,
        &graph::analyze(before),
        after,
        &graph::analyze(after),
    )
}

/// Compare snapshots using precomputed projection graphs.
pub fn compare_graphs(
    before: &StructureSnapshot,
    before_graphs: &[GraphAnalysis],
    after: &StructureSnapshot,
    after_graphs: &[GraphAnalysis],
) -> StructuralDelta {
    use rayon::prelude::*;
    let snapshot_coverage_lost = coverage_lost(before, after);
    let duplicated_ids = duplicate_unit_ids(before, after);
    let mut events: Vec<StructuralEvent> = before_graphs
        .par_iter()
        .zip(after_graphs.par_iter())
        .flat_map(|(previous, current)| {
            debug_assert_eq!(previous.granularity, current.granularity);
            debug_assert_eq!(previous.projection, current.projection);
            let mut local = Vec::new();
            compare_projection(
                before,
                after,
                previous,
                current,
                snapshot_coverage_lost,
                &duplicated_ids,
                &mut local,
            );
            local
        })
        .collect();
    events.sort_by(|left, right| {
        (left.granularity, left.projection, &left.kind, &left.units).cmp(&(
            right.granularity,
            right.projection,
            &right.kind,
            &right.units,
        ))
    });
    StructuralDelta { events }
}

fn duplicate_unit_ids(before: &StructureSnapshot, after: &StructureSnapshot) -> BTreeSet<String> {
    let mut duplicated = BTreeSet::new();
    for units in [&before.units, &after.units] {
        let mut seen = BTreeSet::new();
        for unit in units {
            if !seen.insert(unit.id.as_str()) {
                duplicated.insert(unit.id.clone());
            }
        }
    }
    duplicated
}

fn format_uncertain_units(units: &[Unit], uncertain: &BTreeSet<String>) -> Vec<String> {
    units
        .iter()
        .filter(|unit| uncertain.contains(&unit.id))
        .map(|unit| {
            format!(
                "{}:hash={}:shape={}",
                unit.id,
                unit.source_hash.as_deref().unwrap_or("?"),
                unit.structural_fingerprint.as_deref().unwrap_or("?")
            )
        })
        .collect()
}

fn event(
    kind: &str,
    graph: &GraphAnalysis,
    units: Vec<String>,
    changed: &[Relationship],
) -> StructuralEvent {
    StructuralEvent {
        kind: kind.into(),
        granularity: graph.granularity,
        projection: graph.projection,
        units,
        before: Vec::new(),
        after: Vec::new(),
        changed: changed.to_vec(),
        before_path: None,
        after_path: None,
        before_paths: Vec::new(),
        after_paths: Vec::new(),
    }
}

fn compare_projection(
    before: &StructureSnapshot,
    after: &StructureSnapshot,
    previous: &GraphAnalysis,
    current: &GraphAnalysis,
    snapshot_coverage_lost: bool,
    duplicated_ids: &BTreeSet<String>,
    events: &mut Vec<StructuralEvent>,
) {
    let previous_units: BTreeSet<_> = previous.units.iter().cloned().collect();
    let current_units: BTreeSet<_> = current.units.iter().cloned().collect();
    let mut ambiguous: BTreeSet<_> = duplicated_ids
        .iter()
        .filter(|unit| previous_units.contains(*unit) || current_units.contains(*unit))
        .cloned()
        .collect();
    ambiguous.extend(rename_candidates(
        before,
        after,
        &previous_units,
        &current_units,
        previous.granularity,
    ));
    let matched: BTreeSet<_> = previous_units
        .intersection(&current_units)
        .filter(|unit| !ambiguous.contains(*unit))
        .cloned()
        .collect();
    let coverage_lost = snapshot_coverage_lost
        || before.units.iter().any(|unit| {
            !current_units.contains(&unit.id)
                && unit.kind == previous.granularity
                && !after.removed_paths.contains(&unit.path)
                && !after.coverage.iter().any(|coverage| {
                    coverage.path == unit.path
                        && matches!(
                            coverage.status,
                            CoverageStatus::Complete | CoverageStatus::Partial
                        )
                })
        });
    let changed = changed_edges(&previous.edges, &current.edges);
    if coverage_lost {
        let mut finding = event(
            "coverage_lost",
            current,
            previous_units.difference(&current_units).cloned().collect(),
            &changed,
        );
        finding.before = before
            .coverage
            .iter()
            .map(|coverage| format!("{}:{:?}", coverage.path, coverage.status))
            .collect();
        finding.after = after
            .coverage
            .iter()
            .map(|coverage| format!("{}:{:?}", coverage.path, coverage.status))
            .collect();
        events.push(finding);
    }
    compare_order(previous, current, &matched, events);
    let improvement_unavailable = coverage_lost || !ambiguous.is_empty();
    compare_dependencies(current, improvement_unavailable, &changed, events);
    compare_reachability(
        previous,
        current,
        &matched,
        improvement_unavailable,
        &changed,
        events,
    );
    let uncertain: BTreeSet<_> = previous
        .cycles
        .iter()
        .chain(&current.cycles)
        .filter(|cycle| cycle.members.iter().any(|unit| ambiguous.contains(unit)))
        .flat_map(|cycle| cycle.members.iter().cloned())
        .chain(ambiguous.iter().cloned())
        .collect();
    if !uncertain.is_empty() {
        let mut finding = event(
            "match_uncertain",
            current,
            uncertain.iter().cloned().collect(),
            &[],
        );
        finding.before = format_uncertain_units(&before.units, &uncertain);
        finding.after = format_uncertain_units(&after.units, &uncertain);
        events.push(finding);
    }
    compare_cycles(
        previous,
        current,
        coverage_lost,
        &changed,
        &uncertain,
        events,
    );
}
