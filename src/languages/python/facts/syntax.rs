pub(super) use super::super::syntax::is_comprehension;
pub(super) use crate::languages::syntax::{ancestors, children, collect_named_nodes, text};
use std::ops::Range;

use tree_sitter::Node;

pub(super) fn field<'tree>(node: Node<'tree>, name: &str) -> Option<Node<'tree>> {
    node.child_by_field_name(name)
}

pub(super) fn body(node: Node<'_>) -> Node<'_> {
    field(node, "body").unwrap_or(node)
}

pub(super) fn is_top_level(node: Node<'_>) -> bool {
    !ancestors(node)
        .skip(1)
        .any(|item| matches!(item.kind(), "function_definition" | "class_definition"))
}

pub(super) fn target_names(node: Node<'_>, source: &[u8]) -> Vec<(String, Range<usize>)> {
    let mut result = Vec::new();
    let mut pending = vec![node];
    while let Some(item) = pending.pop() {
        match item.kind() {
            "identifier" | "as_pattern_target" => {
                result.push((text(item, source), item.byte_range()));
            }
            "attribute" | "subscript" | "type" | "keyword_identifier" => {}
            "tuple_pattern"
            | "list_pattern"
            | "pattern_list"
            | "pattern"
            | "list_splat_pattern"
            | "dictionary_splat_pattern"
            | "splat_pattern" => {
                pending.extend(children(item));
            }
            _ => {}
        }
    }
    result
}

pub(super) fn direct_function(node: Node<'_>) -> Option<Node<'_>> {
    let value = field(node, "right")?;
    (value.kind() == "lambda").then_some(value)
}
