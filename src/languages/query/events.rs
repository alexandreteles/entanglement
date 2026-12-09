use std::collections::HashSet;

use tree_sitter::QueryCapture;

use crate::languages::syntax::deduplicate;
use crate::metrics::{SyntaxEvent, SyntaxRole, cyclomatic::FunctionScope};

use super::{QueryAnalyzer, QueryFacts, ranges};

impl QueryFacts {
    pub(super) fn record_syntax(
        &mut self,
        analyzer: &QueryAnalyzer,
        captures: &[QueryCapture<'_>],
        included: &[tree_sitter::Range],
        source: &[u8],
    ) {
        for capture in captures {
            let node = capture.node;
            if Some(capture.index) == analyzer.syntax_node {
                self.parents
                    .insert(node.id(), node.parent().map(|parent| parent.id()));
            }
            if let Some(role) = analyzer
                .roles
                .get(capture.index as usize)
                .copied()
                .flatten()
            {
                match (role, node.child_count()) {
                    (SyntaxRole::Comment, _) | (SyntaxRole::Node, 0) => {
                        if ranges::fully_included(node, included) {
                            self.events.push(event(role, node));
                        } else {
                            self.events.extend(
                                ranges::node_segments(node, included)
                                    .into_iter()
                                    .map(|range| event_range(role, node, range)),
                            );
                        }
                    }
                    (SyntaxRole::Node, _) => {
                        self.events.push(event(role, node));
                    }
                    _ if ranges::fully_included(node, included) => {
                        self.events.push(event(role, node));
                    }
                    _ => {}
                }
            }
            if Some(capture.index) == analyzer.function && ranges::fully_included(node, included) {
                let explicit_name = analyzer.function_name.and_then(|name_id| {
                    captures
                        .iter()
                        .filter(|item| item.index == name_id)
                        .min_by_key(|item| item.node.start_byte().abs_diff(node.start_byte()))
                        .map(|item| node_text(item.node, source).unwrap_or_default())
                });
                let name = explicit_name
                    .or_else(|| {
                        node.child_by_field_name("name")
                            .and_then(|name| node_text(name, source))
                    })
                    .unwrap_or_else(|| format!("anonymous@{}", node.start_position().row + 1));
                self.functions.push(FunctionScope {
                    name,
                    range: node.start_byte()..node.end_byte(),
                    line: node.start_position().row + 1,
                });
            }
        }
    }

    pub(super) fn deduplicate(&mut self) {
        let else_if_parents = self
            .events
            .iter()
            .filter(|event| event.role == SyntaxRole::CognitiveElseIf)
            .filter_map(|event| event.parent_id)
            .collect::<HashSet<_>>();
        if !else_if_parents.is_empty() {
            self.events.retain(|event| {
                event.role != SyntaxRole::CognitiveElse || !else_if_parents.contains(&event.node_id)
            });
        }
        deduplicate(&mut self.events, |event| {
            (event.role, event.node_id, event.start_byte, event.end_byte)
        });
        deduplicate_functions(&mut self.functions);
    }
}

pub(super) fn event(role: SyntaxRole, node: tree_sitter::Node<'_>) -> SyntaxEvent {
    event_range(role, node, node.range())
}

fn event_range(
    role: SyntaxRole,
    node: tree_sitter::Node<'_>,
    range: tree_sitter::Range,
) -> SyntaxEvent {
    SyntaxEvent {
        role,
        start_byte: range.start_byte,
        end_byte: range.end_byte,
        start_row: range.start_point.row,
        end_row: range.end_point.row,
        end_column: range.end_point.column,
        node_id: node.id(),
        parent_id: node.parent().map(|parent| parent.id()),
        terminal: node.child_count() == 0,
    }
}

fn node_text(node: tree_sitter::Node<'_>, source: &[u8]) -> Option<String> {
    Some(String::from_utf8_lossy(source.get(node.byte_range())?).into_owned())
}

fn deduplicate_functions(functions: &mut Vec<FunctionScope>) {
    functions.sort_by_key(|function| {
        (
            function.range.start,
            function.range.end,
            is_anonymous(&function.name),
        )
    });
    functions.dedup_by_key(|function| (function.range.start, function.range.end));
}

fn is_anonymous(name: &str) -> bool {
    name.starts_with("anonymous@")
}
