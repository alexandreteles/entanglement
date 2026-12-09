//! Compare metric reports across an in-memory source edit.

use std::collections::{BTreeMap, HashMap, VecDeque};

use tree_sitter::InputEdit;

use crate::metrics::halstead::{HalsteadMetrics, HalsteadToken, HalsteadTokenKind};
use crate::metrics::maintainability::MaintainabilityIndex;
use crate::metrics::selection::{Metric, Selection};
use crate::model;

mod functions;

pub(crate) use functions::{function_deltas, header_end};

/// Preserve absent sides and explain matched score changes by input metric.
pub(crate) fn maintainability_delta(
    before: Option<&MaintainabilityIndex>,
    after: Option<&MaintainabilityIndex>,
) -> model::MaintainabilityDelta {
    let Some((before_index, after_index)) = before.zip(after) else {
        return model::MaintainabilityDelta {
            before: before.cloned(),
            after: after.cloned(),
            ..model::MaintainabilityDelta::default()
        };
    };
    let change = (*before_index).change_to(*after_index);
    model::MaintainabilityDelta {
        score: Some(model::MetricDelta {
            before: before_index.score,
            after: after_index.score,
            delta: change.score_delta,
        }),
        volume_effect: Some(change.volume_effect),
        cyclomatic_effect: Some(change.cyclomatic_effect),
        nloc_effect: Some(change.nloc_effect),
        clamp_adjustment: Some(change.clamp_adjustment),
        before: Some(*before_index),
        after: Some(*after_index),
    }
}

type TokenIdentity<'a> = (HalsteadTokenKind, &'a str);
type TokenPosition<'a> = (HalsteadTokenKind, &'a str, usize);
type TokenIndexes<'a> = (
    HashMap<TokenPosition<'a>, VecDeque<usize>>,
    HashMap<TokenIdentity<'a>, VecDeque<usize>>,
);

/// Compare the whole-file Halstead indicators and token occurrences.
pub(super) fn halstead_delta(
    before: Option<&HalsteadMetrics>,
    after: Option<&HalsteadMetrics>,
    edits: &[InputEdit],
    selection: Selection,
) -> model::HalsteadDelta {
    if !selection.includes(Metric::Halstead) {
        return model::HalsteadDelta::default();
    }
    let zero = HalsteadMetrics::default();
    let before = before.unwrap_or(&zero);
    let after = after.unwrap_or(&zero);
    let (added_tokens, removed_tokens) = token_changes(before, after, edits);
    model::HalsteadDelta {
        distinct_operators: usize_delta(before.distinct_operators, after.distinct_operators),
        distinct_operands: usize_delta(before.distinct_operands, after.distinct_operands),
        total_operators: usize_delta(before.total_operators, after.total_operators),
        total_operands: usize_delta(before.total_operands, after.total_operands),
        vocabulary: usize_delta(before.vocabulary, after.vocabulary),
        length: usize_delta(before.length, after.length),
        estimated_length: float_delta(before.estimated_length, after.estimated_length),
        volume: float_delta(before.volume, after.volume),
        difficulty: float_delta(before.difficulty, after.difficulty),
        effort: float_delta(before.effort, after.effort),
        time: float_delta(before.time, after.time),
        program_level: float_delta(before.program_level, after.program_level),
        estimated_bugs: float_delta(before.estimated_bugs, after.estimated_bugs),
        added_tokens,
        removed_tokens,
    }
}

/// Compare token identity by kind and spelling, preferring mapped positions.
///
/// Position matching keeps contributors attached to the actual insertion or
/// deletion when a token is repeated. The identity fallback ensures shifts
/// caused by comments or formatting do not appear as token changes.
fn token_changes(
    before: &HalsteadMetrics,
    after: &HalsteadMetrics,
    edits: &[InputEdit],
) -> (
    Vec<model::HalsteadTokenChange>,
    Vec<model::HalsteadTokenChange>,
) {
    let old = before.tokens();
    let new = after.tokens();
    let mut matched_new = vec![false; new.len()];
    let (mut by_position, mut by_identity) = token_indexes(&new);
    let unmatched_old = match_positions(&old, edits, &mut by_position, &mut matched_new);
    let removed = match_identities(unmatched_old, &mut by_identity, &mut matched_new);
    let added = unmatched_tokens(&new, &matched_new);

    (group_tokens(added), group_tokens(removed))
}

fn token_indexes<'a>(tokens: &[&'a HalsteadToken]) -> TokenIndexes<'a> {
    let mut positions = HashMap::new();
    let mut identities: HashMap<_, VecDeque<_>> = HashMap::new();
    for (index, token) in tokens.iter().enumerate() {
        positions
            .entry((token.kind, token.token.as_str(), token.start_byte))
            .or_insert_with(VecDeque::new)
            .push_back(index);
        identities
            .entry((token.kind, token.token.as_str()))
            .or_insert_with(VecDeque::new)
            .push_back(index);
    }
    (positions, identities)
}

fn match_positions<'a>(
    old: &[&'a HalsteadToken],
    edits: &[InputEdit],
    by_position: &mut HashMap<TokenPosition<'a>, VecDeque<usize>>,
    matched_new: &mut [bool],
) -> Vec<&'a HalsteadToken> {
    let mut unmatched = Vec::new();
    for &token in old {
        let matched = edited_position(token.start_byte, edits).and_then(|position| {
            by_position
                .get_mut(&(token.kind, token.token.as_str(), position))
                .and_then(VecDeque::pop_front)
        });
        if let Some(index) = matched {
            matched_new[index] = true;
        } else {
            unmatched.push(token);
        }
    }
    unmatched
}

fn match_identities<'a>(
    unmatched: Vec<&'a HalsteadToken>,
    by_identity: &mut HashMap<TokenIdentity<'a>, VecDeque<usize>>,
    matched_new: &mut [bool],
) -> Vec<&'a HalsteadToken> {
    let mut removed = Vec::new();
    for token in unmatched {
        let key = (token.kind, token.token.as_str());
        if let Some(index) = pop_unmatched(by_identity.get_mut(&key), matched_new) {
            matched_new[index] = true;
        } else {
            removed.push(token);
        }
    }
    removed
}

fn pop_unmatched(indices: Option<&mut VecDeque<usize>>, matched: &[bool]) -> Option<usize> {
    let indices = indices?;
    while let Some(index) = indices.pop_front() {
        if !matched[index] {
            return Some(index);
        }
    }
    None
}

fn unmatched_tokens<'a>(tokens: &[&'a HalsteadToken], matched: &[bool]) -> Vec<&'a HalsteadToken> {
    tokens
        .iter()
        .enumerate()
        .filter_map(|(index, &token)| (!matched[index]).then_some(token))
        .collect()
}

fn group_tokens(tokens: Vec<&HalsteadToken>) -> Vec<model::HalsteadTokenChange> {
    let mut grouped: Vec<model::HalsteadTokenChange> = Vec::new();
    let mut positions: BTreeMap<TokenPosition<'_>, usize> = BTreeMap::new();
    for token in tokens {
        let key = (token.kind, token.token.as_str(), token.line);
        if let Some(index) = positions.get(&key) {
            grouped[*index].count += 1;
        } else {
            positions.insert(key, grouped.len());
            grouped.push(model::HalsteadTokenChange {
                kind: token.kind,
                token: token.token.clone(),
                line: token.line,
                count: 1,
            });
        }
    }
    grouped
}

fn usize_delta(before: usize, after: usize) -> model::MetricDelta<usize, i64> {
    model::MetricDelta {
        before,
        after,
        delta: after as i64 - before as i64,
    }
}

fn float_delta(before: f64, after: f64) -> model::MetricDelta<f64, f64> {
    model::MetricDelta {
        before,
        after,
        delta: after - before,
    }
}

fn contribution_changes(
    before: Option<&[model::ComplexityContribution]>,
    after: Option<&[model::ComplexityContribution]>,
    edits: &[InputEdit],
) -> (
    Vec<model::ComplexityContribution>,
    Vec<model::ComplexityContribution>,
) {
    let mut added = after.map_or_else(Vec::new, |contributions| contributions.to_vec());
    let mut removed = Vec::new();
    for old in before.into_iter().flatten() {
        let mapped = edited_position(old.start_byte, edits);
        let index = added.iter().position(|new| {
            new.kind == old.kind
                && new.value == old.value
                && (old.kind == "baseline" || mapped == Some(new.start_byte))
        });
        if let Some(index) = index {
            added.remove(index);
        } else {
            let mut contribution = old.clone();
            contribution.value = -contribution.value;
            removed.push(contribution);
        }
    }
    (added, removed)
}

/// Map a byte position through ordered edits; return none for replaced bytes.
fn edited_position(position: usize, edits: &[InputEdit]) -> Option<usize> {
    edits.iter().try_fold(position, |position, edit| {
        if position < edit.start_byte {
            Some(position)
        } else if position >= edit.old_end_byte {
            position
                .checked_sub(edit.old_end_byte - edit.start_byte)?
                .checked_add(edit.new_end_byte - edit.start_byte)
        } else {
            None
        }
    })
}
