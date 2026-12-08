use std::collections::HashMap;

use tree_sitter::Node;

use crate::metrics::{SyntaxEvent, SyntaxRole};

/// Add Kotlin-specific branches that are not explicit in the parse tree.
/// A `when` without `else` may be exhaustive by type information, but that
/// cannot be established from syntax alone. Count a conservative implicit
/// fall-through arm for source-only analysis.
pub(in crate::languages::kotlin) fn append_kotlin_decision_events(
    nodes: &[Node<'_>],
    events: &mut Vec<SyntaxEvent>,
    parents: &mut HashMap<usize, Option<usize>>,
) {
    for node in nodes
        .iter()
        .copied()
        .filter(|node| node.kind() == "when_expression")
    {
        let entries = (0..node.child_count())
            .filter_map(|index| node.child(index))
            .filter(|child| child.kind() == "when_entry")
            .collect::<Vec<_>>();
        let has_else = entries.iter().any(|entry| {
            (0..entry.child_count())
                .filter_map(|index| entry.child(index))
                .any(|child| child.kind() == "else")
        });
        if has_else {
            continue;
        }
        if let Some(entry) = entries.first() {
            parents.insert(entry.id(), Some(node.id()));
            let position = node.end_position();
            events.push(SyntaxEvent {
                role: SyntaxRole::Case,
                start_byte: node.end_byte(),
                end_byte: node.end_byte(),
                start_row: position.row,
                end_row: position.row,
                end_column: position.column,
                node_id: entry.id(),
                parent_id: Some(node.id()),
                terminal: true,
            });
        } else {
            let start = node.start_position();
            let end = node.end_position();
            events.push(SyntaxEvent {
                role: SyntaxRole::Condition,
                start_byte: node.start_byte(),
                end_byte: node.end_byte(),
                start_row: start.row,
                end_row: end.row,
                end_column: end.column,
                node_id: node.id(),
                parent_id: node.parent().map(|parent| parent.id()),
                terminal: false,
            });
        }
    }
}
