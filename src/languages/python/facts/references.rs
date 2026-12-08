mod paths;

use std::collections::HashSet;
use std::ops::Range;

use tree_sitter::Node;

use crate::languages::claiming::SpanSet;
use crate::languages::syntax::{contains, deduplicate};
use crate::model::{ModulePath, Reference, ReferenceKind};

use super::syntax::{ancestors, field, is_comprehension, text};

pub(super) fn collect(
    root: Node<'_>,
    nodes: &[Node<'_>],
    source: &[u8],
    excluded: &[Range<usize>],
) -> Vec<Reference> {
    let mut capture = References {
        root,
        source,
        excluded: excluded.iter().cloned().collect(),
        claimed: SpanSet::new(),
        exact_claimed: HashSet::new(),
        result: Vec::new(),
    };
    capture.calls(nodes);
    capture.qualified(nodes);
    capture.values(nodes);
    deduplicate(&mut capture.result, |item| {
        (item.path.clone(), item.start_byte, item.end_byte)
    });
    capture.result
}

struct References<'tree, 'source> {
    root: Node<'tree>,
    source: &'source [u8],
    excluded: SpanSet,
    claimed: SpanSet,
    exact_claimed: HashSet<(usize, usize)>,
    result: Vec<Reference>,
}

impl References<'_, '_> {
    fn calls(&mut self, tree: &[Node<'_>]) {
        for call in tree.iter().copied().filter(|node| node.kind() == "call") {
            if let Some(target) = field(call, "function") {
                self.add_path(target, ReferenceKind::Call, Some(call));
            }
        }
    }

    fn qualified(&mut self, tree: &[Node<'_>]) {
        for node in tree {
            let is_path = node.kind() == "dotted_name"
                || node.kind() == "attribute" && paths::is_outer_attribute(*node);
            if is_path && !paths::is_store_target(*node) {
                self.add_path(*node, paths::kind_for(*node), None);
            }
        }
    }

    fn values(&mut self, tree: &[Node<'_>]) {
        for node in tree
            .iter()
            .copied()
            .filter(|node| node.kind() == "identifier")
        {
            let span = node.byte_range();
            if self.excluded.contains(&span)
                || self.claimed.contains(&span)
                || paths::is_label(node)
                || paths::is_attribute_label(node)
            {
                continue;
            }
            self.record(
                node,
                vec![text(node, self.source)],
                span,
                paths::kind_for(node),
                None,
            );
        }
    }

    fn add_path(&mut self, node: Node<'_>, kind: ReferenceKind, call: Option<Node<'_>>) {
        let span = node.byte_range();
        if self.excluded.contains(&span) || !self.exact_claimed.insert((span.start, span.end)) {
            return;
        }
        self.claimed.claim(span.clone());
        let path = paths::path_segments(node, self.source);
        if !path.is_empty() {
            self.record(node, path, span, kind, call);
        }
    }

    fn record(
        &mut self,
        node: Node<'_>,
        path: Vec<String>,
        span: Range<usize>,
        kind: ReferenceKind,
        call: Option<Node<'_>>,
    ) {
        let scope = containing_scope(node, self.root);
        let call_owner = call.and_then(|node| call_owner(node, &span));
        self.result.push(Reference {
            path,
            module: ModulePath::default(),
            kind,
            start_byte: span.start,
            end_byte: span.end,
            scope_start: scope.start,
            scope_end: scope.end,
            call_owner,
            execution_owner: call_owner,
            access: None,
            context_id: 0,
        });
    }
}

fn containing_scope(node: Node<'_>, root: Node<'_>) -> Range<usize> {
    let reference = node.byte_range();
    ancestors(node)
        .find_map(|owner| {
            let body = match owner.kind() {
                "function_definition" | "class_definition" | "lambda" => field(owner, "body"),
                kind if is_comprehension(kind) => Some(owner),
                _ => None,
            }?;
            let scope = body.byte_range();
            contains(&scope, &reference).then_some(scope)
        })
        .unwrap_or_else(|| root.byte_range())
}

fn call_owner(call: Node<'_>, target: &Range<usize>) -> Option<usize> {
    ancestors(call)
        .find(|node| {
            matches!(node.kind(), "function_definition" | "lambda")
                && field(*node, "body").is_some_and(|body| contains(&body.byte_range(), target))
        })
        .map(|node| node.start_byte())
}
