mod calls;
mod imports;
mod paths;

use calls::call_owner;
use paths::path_segments;

use std::ops::Range;

use super::scopes::{lexical_scope, relative_module};
use super::{CaptureFacts, ModuleSpan, RawReference};
use crate::languages::claiming::SpanSet;
use crate::model::{Reference, ReferenceKind};

impl<'a> CaptureFacts<'a> {
    pub(super) fn normalize_references(
        &mut self,
        modules: &[ModuleSpan],
        root: &Range<usize>,
    ) -> Vec<Reference> {
        let use_spans: SpanSet = self
            .import_roots
            .iter()
            .map(|node| node.byte_range())
            .collect();
        let mut blocked = use_spans.clone();
        blocked.extend(
            self.definitions
                .iter()
                .map(|definition| definition.name.byte_range()),
        );
        blocked.extend(
            self.locals
                .iter()
                .flat_map(|local| local.names.iter().map(|(_, range)| range.clone())),
        );
        blocked.extend(
            self.references
                .iter()
                .filter(|reference| {
                    matches!(reference.kind, ReferenceKind::Call | ReferenceKind::Method)
                })
                .map(|reference| reference.node.byte_range()),
        );
        let mut references = std::mem::take(&mut self.references);
        references.extend(self.qualified_paths(&use_spans));
        let qualified_spans: SpanSet = references
            .iter()
            .filter(|reference| {
                matches!(
                    reference.kind,
                    ReferenceKind::Qualified | ReferenceKind::Type
                )
            })
            .map(|reference| reference.node.byte_range())
            .collect();
        references.retain(|reference| {
            let range = reference.node.byte_range();
            !matches!(reference.kind, ReferenceKind::Value | ReferenceKind::Type)
                || (!blocked.contains(&range) && !qualified_spans.strictly_contains(&range))
        });
        references
            .into_iter()
            .map(|reference| {
                let module = relative_module(reference.node.start_byte(), modules);
                let (scope_start, scope_end) = lexical_scope(reference.node, false, root);
                let call_owner =
                    call_owner(reference.node, &reference.node.byte_range(), reference.kind);
                Reference {
                    path: reference.path,
                    module,
                    kind: reference.kind,
                    start_byte: reference.node.start_byte(),
                    end_byte: reference.node.end_byte(),
                    scope_start,
                    scope_end,
                    call_owner,
                    execution_owner: call_owner,
                    access: None,
                    context_id: 0,
                }
            })
            .collect()
    }

    fn qualified_paths(&self, use_spans: &SpanSet) -> Vec<RawReference<'a>> {
        let candidates = self
            .paths
            .iter()
            .filter_map(|path| {
                let segments = path_segments(path.node, self.source);
                (!segments.is_empty()).then_some(RawReference {
                    node: path.node,
                    path: segments,
                    kind: path.kind,
                })
            })
            .filter(|reference| !use_spans.contains(&reference.node.byte_range()))
            .collect::<Vec<_>>();
        let candidate_spans: SpanSet = candidates
            .iter()
            .map(|reference| reference.node.byte_range())
            .collect();
        candidates
            .into_iter()
            .filter(|inner| !candidate_spans.strictly_contains(&inner.node.byte_range()))
            .collect()
    }
}

pub(super) fn raw_reference<'tree>(
    node: tree_sitter::Node<'tree>,
    kind: ReferenceKind,
    source: &[u8],
) -> RawReference<'tree> {
    RawReference {
        node,
        path: vec![super::node_text(node, source)],
        kind,
    }
}
