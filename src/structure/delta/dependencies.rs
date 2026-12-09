use super::*;
use std::collections::{HashMap, HashSet};

pub(super) fn compare_dependencies(
    current: &GraphAnalysis,
    coverage_lost: bool,
    changed: &[Relationship],
    events: &mut Vec<StructuralEvent>,
) {
    let current_keys: HashSet<_> = current.edges.iter().map(edge_key).collect();
    for edge in changed {
        let added = current_keys.contains(&edge_key(edge));
        if !added && coverage_lost {
            continue;
        }
        let mut finding = event(
            if added {
                "dependency_added"
            } else {
                "dependency_removed"
            },
            current,
            vec![edge.source.clone(), edge.target.clone()],
            std::slice::from_ref(edge),
        );
        if added {
            finding.after = vec![format!("{:?}", edge.kind)];
        } else {
            finding.before = vec![format!("{:?}", edge.kind)];
        }
        events.push(finding);
    }
}

pub(super) fn compare_reachability(
    previous: &GraphAnalysis,
    current: &GraphAnalysis,
    matched: &BTreeSet<String>,
    coverage_lost: bool,
    changed: &[Relationship],
    events: &mut Vec<StructuralEvent>,
) {
    let matched_units: Vec<&str> = matched.iter().map(String::as_str).collect();
    let matched_count = matched_units.len();
    if matched_count < 2 {
        return;
    }
    let words = matched_count.div_ceil(64);
    let previous_bits = reachability_bitset(previous, &matched_units, words);
    let current_bits = reachability_bitset(current, &matched_units, words);

    for (source_idx, &source) in matched_units.iter().enumerate() {
        let row_start = source_idx * words;
        let prev_row = &previous_bits[row_start..row_start + words];
        let curr_row = &current_bits[row_start..row_start + words];
        // Word-wise XOR skips 64 unchanged pairs per instruction (auto-vectorizable).
        for word_index in 0..words {
            let prev_word = prev_row[word_index];
            let curr_word = curr_row[word_index];
            let mut diff = prev_word ^ curr_word;
            if coverage_lost {
                diff &= curr_word;
            }
            while diff != 0 {
                let bit = diff.trailing_zeros() as usize;
                diff &= diff - 1;
                let target_idx = (word_index << 6) + bit;
                if target_idx == source_idx || target_idx >= matched_count {
                    continue;
                }
                let target = matched_units[target_idx];
                let old = graph::witness(previous, source, target);
                let new = graph::witness(current, source, target);
                let mut finding = event(
                    if new.is_some() {
                        "reach_added"
                    } else {
                        "reach_removed"
                    },
                    current,
                    vec![source.to_owned(), target.to_owned()],
                    &path_changes(old.as_ref(), new.as_ref(), changed),
                );
                finding.before_path = old;
                finding.after_path = new;
                events.push(finding);
            }
        }
    }
}

fn reachability_bitset(graph: &GraphAnalysis, matched_units: &[&str], words: usize) -> Vec<u64> {
    let matched_index: HashMap<&str, usize> = matched_units
        .iter()
        .enumerate()
        .map(|(index, &unit)| (unit, index))
        .collect();
    let unit_to_matched: Vec<Option<usize>> = graph
        .units
        .iter()
        .map(|unit| matched_index.get(unit.as_str()).copied())
        .collect();
    let mut bits = vec![0u64; matched_units.len() * words];
    for impact in &graph.impacts {
        let Some(source_matched) = unit_to_matched.get(impact.unit).copied().flatten() else {
            continue;
        };
        let row = &mut bits[source_matched * words..(source_matched + 1) * words];
        for &target in &impact.dependencies {
            if let Some(target_matched) = unit_to_matched.get(target).copied().flatten() {
                row[target_matched >> 6] |= 1u64 << (target_matched & 63);
            }
        }
    }
    bits
}

fn edge_key(edge: &Relationship) -> (&str, &str, RelationshipKind) {
    (&edge.source, &edge.target, edge.kind)
}

pub(super) fn changed_edges(before: &[Relationship], after: &[Relationship]) -> Vec<Relationship> {
    let before_keys: HashSet<_> = before.iter().map(edge_key).collect();
    let after_keys: HashSet<_> = after.iter().map(edge_key).collect();
    before
        .iter()
        .filter(|edge| !after_keys.contains(&edge_key(edge)))
        .chain(
            after
                .iter()
                .filter(|edge| !before_keys.contains(&edge_key(edge))),
        )
        .cloned()
        .collect()
}

fn path_changes(
    before: Option<&Witness>,
    after: Option<&Witness>,
    changed: &[Relationship],
) -> Vec<Relationship> {
    changed
        .iter()
        .filter(|edge| {
            before.into_iter().chain(after).any(|path| {
                path.units
                    .windows(2)
                    .any(|pair| pair[0] == edge.source && pair[1] == edge.target)
            })
        })
        .cloned()
        .collect()
}
