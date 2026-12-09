//! Tree operations shared by language adapters.

use std::collections::HashSet;
use std::hash::Hash;
use std::ops::Range;
use tree_sitter::Node;

/// Read node text, replacing invalid UTF-8 bytes with the replacement character.
pub(crate) fn text(node: Node<'_>, source: &[u8]) -> String {
    source
        .get(node.byte_range())
        .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
        .unwrap_or_default()
}

/// Read valid UTF-8 node text as a borrowed slice, returning empty on invalid UTF-8 or out-of-range bytes.
pub(crate) fn str_text<'a>(node: Node<'_>, source: &'a [u8]) -> &'a str {
    source
        .get(node.byte_range())
        .and_then(|bytes| std::str::from_utf8(bytes).ok())
        .unwrap_or_default()
}

/// Test whether the outer byte range contains the complete inner range.
pub(crate) fn contains(outer: &Range<usize>, inner: &Range<usize>) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}

/// Test whether the outer syntax node's byte span contains the inner node's byte span.
pub(crate) fn contains_node(outer: Node<'_>, inner: Node<'_>) -> bool {
    contains(&outer.byte_range(), &inner.byte_range())
}

/// Visit the node and then its ancestors, from nearest to farthest.
pub(crate) fn ancestors(node: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    std::iter::successors(Some(node), Node::parent)
}

/// Visit named children in source order without allocating a collection.
pub(crate) fn named_children(node: Node<'_>) -> impl DoubleEndedIterator<Item = Node<'_>> {
    (0..node.named_child_count()).filter_map(move |index| node.named_child(index as u32))
}

/// Collect named children for adapters that need indexing or a traversal stack.
pub(crate) fn children(node: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).collect()
}

/// Collect the node and all named descendants in pre-order source traversal.
pub(crate) fn collect_named_nodes(root: Node<'_>) -> Vec<Node<'_>> {
    let mut nodes = Vec::new();
    let mut cursor = root.walk();
    loop {
        let node = cursor.node();
        if node.is_named() {
            nodes.push(node);
        }
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return nodes;
            }
        }
    }
}

/// Collect byte ranges for all missing or error nodes under `root`.
pub(crate) fn collect_parse_errors(root: Node<'_>) -> Vec<Range<usize>> {
    let mut errors = Vec::new();
    if !root.has_error() {
        return errors;
    }
    let mut cursor = root.walk();
    loop {
        let node = cursor.node();
        if node.is_error() || node.is_missing() {
            errors.push(node.byte_range());
        } else if node.has_error() && cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return errors;
            }
        }
    }
}

/// Retain only the first item for each distinct key while preserving order.
pub(crate) fn deduplicate<T, K: Eq + Hash>(values: &mut Vec<T>, key: impl Fn(&T) -> K) {
    let mut seen = HashSet::new();
    values.retain(|value| seen.insert(key(value)));
}
