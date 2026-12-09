use tree_sitter::Node;

use crate::metrics::halstead::{HalsteadToken, HalsteadTokenKind};

use super::ranges::{fully_included, node_segments};

#[derive(Clone, Copy, Default)]
pub(crate) struct TokenRules {
    pub skip_kinds: &'static [&'static str],
    pub operator_kinds: &'static [&'static str],
}

pub(super) fn capture(
    root: Node<'_>,
    source: &[u8],
    included: &[tree_sitter::Range],
    rules: TokenRules,
) -> Vec<HalsteadToken> {
    let mut tokens = Vec::new();
    let has_errors = root.has_error();
    let mut cursor = root.walk();
    loop {
        let node = cursor.node();
        let node_kind = node.kind();
        let skip = node.is_missing()
            || matches!(node_kind, "jsx_text" | "html_character_reference")
            || rules.skip_kinds.contains(&node_kind)
            || (has_errors && node.child_count() == 0 && recovered_jsx_prose(node, source));
        if !skip {
            if cursor.goto_first_child() {
                continue;
            }
            let kind = if rules.operator_kinds.contains(&node_kind) {
                HalsteadTokenKind::Operator
            } else if node.is_named() || recovered_jsx_attribute(node) {
                HalsteadTokenKind::Operand
            } else {
                HalsteadTokenKind::Operator
            };
            if fully_included(node, included) {
                if let Some(token) = source
                    .get(node.start_byte()..node.end_byte())
                    .and_then(|bytes| std::str::from_utf8(bytes).ok())
                    && !token.is_empty()
                {
                    tokens.push(HalsteadToken {
                        kind,
                        token: token.to_owned(),
                        start_byte: node.start_byte(),
                        end_byte: node.end_byte(),
                        line: node.start_position().row + 1,
                    });
                }
            } else {
                tokens.extend(
                    node_segments(node, included)
                        .into_iter()
                        .filter_map(|range| {
                            let token =
                                std::str::from_utf8(source.get(range.start_byte..range.end_byte)?)
                                    .ok()?;
                            (!token.is_empty()).then(|| HalsteadToken {
                                kind,
                                token: token.to_owned(),
                                start_byte: range.start_byte,
                                end_byte: range.end_byte,
                                line: range.start_point.row + 1,
                            })
                        }),
                );
            }
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return tokens;
            }
        }
    }
}

/// Ignore bare-ampersand prose recovered directly under JSX markup.
/// Keep expression and nested element boundaries intact.
/// Remove when tree-sitter-javascript#366 is fixed in the pinned grammar.
pub(super) fn recovered_jsx_prose(mut node: Node<'_>, source: &[u8]) -> bool {
    loop {
        if matches!(
            node.kind(),
            "jsx_expression" | "jsx_element" | "jsx_self_closing_element"
        ) {
            return false;
        }
        let Some(parent) = node.parent() else {
            return false;
        };
        if node.is_error()
            && parent.kind() == "jsx_element"
            && source.get(node.start_byte()) == Some(&b'&')
        {
            return true;
        }
        node = parent;
    }
}

/// Keep the reserved JSX attribute `in` in the operand class (#387 upstream).
fn recovered_jsx_attribute(node: Node<'_>) -> bool {
    node.kind() == "in"
        && node
            .parent()
            .filter(|parent| parent.is_error())
            .and_then(|parent| parent.parent())
            .is_some_and(|parent| {
                matches!(
                    parent.kind(),
                    "jsx_opening_element" | "jsx_self_closing_element"
                )
            })
}
