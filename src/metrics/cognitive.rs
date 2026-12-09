mod indexing;
mod logical;

use std::collections::{HashMap, HashSet};

use crate::model::ComplexityContribution;

use super::{SyntaxEvent, SyntaxRole, cyclomatic::FunctionScope};

/// Return true when the metric needs a syntax role.
///
/// Function and closure events affect nesting, even when they add no points.
pub fn is_event(role: SyntaxRole) -> bool {
    matches!(
        role,
        SyntaxRole::Function
            | SyntaxRole::CognitiveIf
            | SyntaxRole::CognitiveConditionBoundary
            | SyntaxRole::CognitiveElse
            | SyntaxRole::CognitiveElseIf
            | SyntaxRole::CognitiveLoop
            | SyntaxRole::CognitiveLetElse
            | SyntaxRole::CognitiveMultiway
            | SyntaxRole::CognitiveCatch
            | SyntaxRole::CognitiveLogicalExpression
            | SyntaxRole::CognitiveLogicalAnd
            | SyntaxRole::CognitiveLogicalOr
            | SyntaxRole::CognitiveParentheses
            | SyntaxRole::CognitiveClosure
            | SyntaxRole::CognitiveLabeledJump
    )
}

/// Keep indexes for one syntax tree and analyze its functions.
///
/// Build one context per tree. Then call [`Context::analyze_functions`] to
/// reuse its indexes across all function metrics.
pub struct Context<'a> {
    events: &'a [SyntaxEvent],
    parents: &'a HashMap<usize, Option<usize>>,
    roles: HashMap<usize, SyntaxRole>,
    function_ranges_by_node: HashMap<usize, std::ops::Range<usize>>,
    else_if_nodes: HashSet<usize>,
    else_if_parent: HashMap<usize, usize>,
    condition_parent: HashMap<usize, usize>,
}

impl Context<'_> {
    /// Calculate metrics for all functions, in input order.
    pub fn analyze_functions(
        &self,
        functions: &[FunctionScope],
    ) -> Vec<(usize, Vec<ComplexityContribution>)> {
        let owned = super::assign_to_functions(
            functions,
            self.events
                .iter()
                .filter(|event| is_scored_event(event.role)),
            |event| event.range(),
        );
        functions
            .iter()
            .zip(owned)
            .map(|(function, events)| self.analyze_owned(function, &events))
            .collect()
    }

    fn analyze_owned(
        &self,
        function: &FunctionScope,
        owned_events: &[&SyntaxEvent],
    ) -> (usize, Vec<ComplexityContribution>) {
        let mut contributions = Vec::new();
        for event in owned_events {
            let (kind, value) = match event.role {
                SyntaxRole::CognitiveIf if self.else_if_nodes.contains(&event.node_id) => ("if", 1),
                SyntaxRole::CognitiveIf => ("if", 1 + self.nesting(event, function)),
                SyntaxRole::CognitiveElse => ("else", 1),
                SyntaxRole::CognitiveLoop => ("loop", 1 + self.nesting(event, function)),
                SyntaxRole::CognitiveLetElse => ("let_else", 1 + self.nesting(event, function)),
                SyntaxRole::CognitiveMultiway => ("match", 1 + self.nesting(event, function)),
                SyntaxRole::CognitiveCatch => ("catch", 1 + self.nesting(event, function)),
                SyntaxRole::CognitiveLabeledJump => ("labeled_jump", 1),
                _ => continue,
            };
            contributions.push(contribution(event, kind, value));
        }
        contributions.extend(self.logical_contributions(owned_events));
        contributions.sort_by(|left, right| {
            (left.start_byte, left.end_byte, left.kind.as_str()).cmp(&(
                right.start_byte,
                right.end_byte,
                right.kind.as_str(),
            ))
        });
        let complexity = contributions
            .iter()
            .map(|item| item.value.max(0) as usize)
            .sum();
        (complexity, contributions)
    }
}

fn is_scored_event(role: SyntaxRole) -> bool {
    matches!(
        role,
        SyntaxRole::CognitiveIf
            | SyntaxRole::CognitiveElse
            | SyntaxRole::CognitiveLoop
            | SyntaxRole::CognitiveLetElse
            | SyntaxRole::CognitiveMultiway
            | SyntaxRole::CognitiveCatch
            | SyntaxRole::CognitiveLogicalAnd
            | SyntaxRole::CognitiveLogicalOr
            | SyntaxRole::CognitiveLabeledJump
    )
}

fn contribution(event: &SyntaxEvent, kind: &str, value: usize) -> ComplexityContribution {
    ComplexityContribution {
        kind: kind.into(),
        value: value.min(i32::MAX as usize) as i32,
        start_byte: event.start_byte,
        end_byte: event.end_byte,
        line: event.start_row + 1,
    }
}

/// Iterate from the immediate parent to the root of one syntax node.
fn ancestors(
    node: usize,
    parents: &HashMap<usize, Option<usize>>,
) -> impl Iterator<Item = usize> + '_ {
    std::iter::successors(parents.get(&node).copied().flatten(), |node| {
        parents.get(node).copied().flatten()
    })
}
