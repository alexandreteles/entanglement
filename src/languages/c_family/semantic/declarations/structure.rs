use super::*;
use crate::structure::model::RelationshipKind;
use crate::structure::syntax::{SyntaxDeclaration, SyntaxRelation, fingerprint};
use crate::structure::types::TypeExpression;

impl Records<'_> {
    pub(super) fn structure_aggregate(
        &mut self,
        node: Node<'_>,
        name: Node<'_>,
        body: Node<'_>,
        base_clauses: &[(Node<'_>, bool, bool)],
    ) {
        let mut record =
            self.structure_record(node, name, node.kind().trim_end_matches("_specifier"));
        record.is_type = true;
        record.body_start = Some(body.start_byte());
        for &(base, public, shared) in base_clauses {
            add_relation(&mut record, base, RelationshipKind::Inherit, self.source);
            if !public {
                record.type_ranges.pop();
            }
            if shared {
                self.data.virtual_bases.insert(base.start_byte());
            }
        }
        self.store.semantic.structure.push(record);
    }

    pub(super) fn structure_alias(&mut self, node: Node<'_>) {
        let Some(name) = node.child_by_field_name("name").or_else(|| {
            node.child_by_field_name("declarator")
                .and_then(declarator::identifier)
        }) else {
            return;
        };
        let Some(ty) = node.child_by_field_name("type") else {
            return;
        };
        if ty.child_by_field_name("body").is_some()
            && ty
                .child_by_field_name("name")
                .is_none_or(|tag| text(tag, self.source) == text(name, self.source))
        {
            return;
        }
        let mut record = self.structure_record(node, name, "alias");
        record.is_type = true;
        record.alias = Some(TypeExpression::from_node(ty, self.source));
        add_relation(&mut record, ty, RelationshipKind::Type, self.source);
        self.store.semantic.structure.push(record);
    }

    pub(super) fn structure_callable(
        &mut self,
        node: Node<'_>,
        declaration: Node<'_>,
        callable: &declarator::Callable,
        static_member: bool,
    ) {
        let Some((leaf, owner)) = callable.path.split_last() else {
            return;
        };
        let mut record = self.structure_record(node, declaration, "member");
        record.name = format!(
            "{}({}){}",
            leaf,
            callable.parameters.join(", "),
            callable.qualifiers
        );
        record.owner = owner.to_vec();
        record.member_kind = Some(
            if static_member {
                "static_method"
            } else {
                "method"
            }
            .into(),
        );
        if static_member && record.owner.is_empty() {
            record.public = false;
        }
        record.body_start = node
            .child_by_field_name("body")
            .map(|body| body.start_byte());
        record.required = node
            .child_by_field_name("default_value")
            .is_some_and(|value| text(value, self.source) == "0");
        if let Some(scope) = qualified_owner(declaration) {
            record.kind = "impl".into();
            add_relation(&mut record, scope, RelationshipKind::Type, self.source);
            self.store.semantic.structure.push(record);
            return;
        }
        if let Some(ty) = node.child_by_field_name("type") {
            add_relation(&mut record, ty, RelationshipKind::Type, self.source);
        }
        if let Some(params) = parameters(declaration) {
            for ty in named_children(params).filter_map(|param| param.child_by_field_name("type")) {
                add_relation(&mut record, ty, RelationshipKind::Type, self.source);
            }
        }
        self.store.semantic.structure.push(record);
    }

    pub(super) fn structure_field(&mut self, node: Node<'_>, name: Node<'_>, static_member: bool) {
        let mut record = self.structure_record(node, name, "property");
        record.member_kind = Some(
            if static_member {
                "static_field"
            } else {
                "field"
            }
            .into(),
        );
        if let Some(ty) = node.child_by_field_name("type") {
            add_relation(&mut record, ty, RelationshipKind::Field, self.source);
        }
        self.store.semantic.structure.push(record);
    }

    fn structure_record(&self, node: Node<'_>, name: Node<'_>, kind: &str) -> SyntaxDeclaration {
        let owner = declarator::owners(node, self.source);
        SyntaxDeclaration {
            start: node.start_byte(),
            end: node.end_byte(),
            name: text(name, self.source),
            fingerprint: Some(fingerprint(node, Some(name), self.source, &owner)),
            owner,
            kind: kind.into(),
            public: visibility(node, self.source) != "private",
            ..Default::default()
        }
    }
}

fn qualified_owner(mut node: Node<'_>) -> Option<Node<'_>> {
    while node.kind() != "qualified_identifier" {
        node = node.child_by_field_name("declarator")?;
    }
    node.child_by_field_name("scope")
}

fn parameters(mut node: Node<'_>) -> Option<Node<'_>> {
    while node.kind() != "function_declarator" {
        node = node.child_by_field_name("declarator")?;
    }
    node.child_by_field_name("parameters")
}

fn add_relation(
    record: &mut SyntaxDeclaration,
    node: Node<'_>,
    kind: RelationshipKind,
    source: &[u8],
) {
    record.relations.push(SyntaxRelation {
        start: node.start_byte(),
        end: node.end_byte(),
        kind,
        ordered: false,
    });
    record.types.push(TypeExpression::from_node(node, source));
    record
        .type_ranges
        .push((node.start_byte(), node.end_byte()));
}
