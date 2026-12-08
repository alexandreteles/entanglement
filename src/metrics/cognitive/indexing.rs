use std::collections::{HashMap, HashSet};

use super::super::{SyntaxEvent, SyntaxRole, cyclomatic::FunctionScope};
use super::{Context, ancestors};

impl<'a> Context<'a> {
    /// Build indexes for one syntax tree.
    pub fn new(events: &'a [SyntaxEvent], parents: &'a HashMap<usize, Option<usize>>) -> Self {
        let mut roles = HashMap::new();
        let mut function_ranges_by_node = HashMap::new();
        let mut condition_boundaries = HashSet::new();
        let mut else_if_nodes = HashSet::new();
        for event in events {
            if matches!(
                event.role,
                SyntaxRole::Function
                    | SyntaxRole::CognitiveIf
                    | SyntaxRole::CognitiveLoop
                    | SyntaxRole::CognitiveLetElse
                    | SyntaxRole::CognitiveMultiway
                    | SyntaxRole::CognitiveCatch
                    | SyntaxRole::CognitiveClosure
                    | SyntaxRole::CognitiveLogicalExpression
                    | SyntaxRole::CognitiveParentheses
            ) {
                roles.insert(event.node_id, event.role);
            }
            match event.role {
                SyntaxRole::Function => {
                    function_ranges_by_node.insert(event.node_id, event.range());
                }
                SyntaxRole::CognitiveConditionBoundary => {
                    condition_boundaries.insert(event.node_id);
                }
                SyntaxRole::CognitiveElseIf => {
                    else_if_nodes.insert(event.node_id);
                }
                _ => {}
            }
        }
        let else_if_parent = else_if_nodes
            .iter()
            .filter_map(|&boundary| {
                let parent_if = ancestors(boundary, parents)
                    .find(|node| roles.get(node) == Some(&SyntaxRole::CognitiveIf))?;
                Some((boundary, parent_if))
            })
            .collect();
        let condition_parent = condition_boundaries
            .into_iter()
            .filter_map(|boundary| {
                let control = ancestors(boundary, parents).find(|node| {
                    matches!(
                        roles.get(node),
                        Some(SyntaxRole::CognitiveIf | SyntaxRole::CognitiveLetElse)
                    )
                })?;
                Some((boundary, control))
            })
            .collect();
        Self {
            events,
            parents,
            roles,
            function_ranges_by_node,
            else_if_nodes,
            else_if_parent,
            condition_parent,
        }
    }

    pub(super) fn nesting(&self, event: &SyntaxEvent, function: &FunctionScope) -> usize {
        let suppressed = self.suppressed_controls(event);
        self.count_nesting(event, function, &suppressed)
    }

    fn suppressed_controls(&self, event: &SyntaxEvent) -> Vec<usize> {
        let mut suppressed = self
            .condition_parent
            .get(&event.node_id)
            .copied()
            .into_iter()
            .collect::<Vec<_>>();
        for node in ancestors(event.node_id, self.parents) {
            suppressed.extend(self.else_if_parent.get(&node).copied());
            suppressed.extend(self.condition_parent.get(&node).copied());
        }
        suppressed
    }

    fn count_nesting(
        &self,
        event: &SyntaxEvent,
        function: &FunctionScope,
        suppressed: &[usize],
    ) -> usize {
        let mut result = 0;
        for node in ancestors(event.node_id, self.parents) {
            match self.roles.get(&node) {
                Some(
                    SyntaxRole::CognitiveIf
                    | SyntaxRole::CognitiveLetElse
                    | SyntaxRole::CognitiveCatch,
                ) if !suppressed.contains(&node) => {
                    result += 1;
                }
                Some(
                    SyntaxRole::CognitiveLoop
                    | SyntaxRole::CognitiveMultiway
                    | SyntaxRole::CognitiveClosure,
                ) => result += 1,
                Some(SyntaxRole::Function)
                    if self.function_ranges_by_node.get(&node) != Some(&function.range) =>
                {
                    result += 1;
                }
                _ => {}
            }
        }
        result
    }
}
