use super::*;

impl Records<'_> {
    pub(super) fn enumerator(&mut self, node: Node<'_>) {
        let Some(name) = node.child_by_field_name("name") else {
            return;
        };
        let enumeration = ancestors(node).find(|parent| parent.kind() == "enum_specifier");
        let qualifier = enumeration
            .filter(|parent| self.data.cpp && !declarator::scoped_enum(*parent))
            .and_then(|parent| parent.child_by_field_name("name"))
            .map(|name| text(name, self.source));
        let scope = scope(node).kind();
        self.add(
            node,
            text(name, self.source),
            declarator::owners(node, self.source),
            DefinitionKind::Constant,
            Symbol {
                body: true,
                internal: !matches!(scope, "translation_unit" | "field_declaration_list"),
                member: self.data.cpp && scope == "field_declaration_list",
                enum_qualifier: qualifier,
                ..Default::default()
            },
        );
    }

    pub(super) fn aggregate(&mut self, node: Node<'_>) {
        let source = self.source;
        let kind = node.kind();
        let body = node.child_by_field_name("body");
        if body.is_none()
            && node.parent().is_some_and(|parent| {
                !matches!(
                    parent.kind(),
                    "translation_unit"
                        | "field_declaration_list"
                        | "compound_statement"
                        | "declaration_list"
                )
            })
        {
            return;
        }
        let name = node.child_by_field_name("name").or_else(|| {
            node.parent()
                .filter(|parent| parent.kind() == "type_definition")
                .and_then(|parent| parent.child_by_field_name("declarator"))
        });
        if let Some(name) = name {
            let mut base_clauses = Vec::new();
            if let Some(body) = body {
                if matches!(kind, "struct_specifier" | "class_specifier") {
                    let mut class = declarator::owners(node, source);
                    class.push(text(name, source));
                    let mut class_bases = Vec::new();
                    for clause in
                        named_children(node).filter(|child| child.kind() == "base_class_clause")
                    {
                        collect_bases(
                            clause,
                            kind != "class_specifier",
                            source,
                            &mut class_bases,
                            &mut base_clauses,
                        );
                    }
                    self.data.classes.insert(class, class_bases);
                }
                if self.include_structure && !name.has_error() {
                    self.structure_aggregate(node, name, body, &base_clauses);
                }
            }
            let kind = match kind {
                "enum_specifier" => DefinitionKind::Enum,
                "union_specifier" => DefinitionKind::Union,
                _ => DefinitionKind::Struct,
            };
            self.add(
                node,
                text(name, source),
                declarator::owners(node, source),
                kind,
                Symbol {
                    body: body.is_some(),
                    ..Default::default()
                },
            );
        }
    }
    pub(super) fn alias(&mut self, node: Node<'_>, name: Node<'_>) {
        self.add(
            node,
            text(name, self.source),
            declarator::owners(node, self.source),
            DefinitionKind::TypeAlias,
            Symbol {
                body: true,
                ..Default::default()
            },
        );
    }
}

fn collect_bases<'tree>(
    clause: Node<'tree>,
    default_public: bool,
    source: &[u8],
    bases: &mut Vec<Base>,
    clauses: &mut Vec<(Node<'tree>, bool, bool)>,
) {
    let mut public = default_public;
    let mut virtual_base = false;
    for child in clause.children(&mut clause.walk()) {
        match child.kind() {
            "virtual" => virtual_base = true,
            "," => {
                public = default_public;
                virtual_base = false;
            }
            "access_specifier" => public = text(child, source) != "private",
            "qualified_identifier" | "type_identifier" | "template_type" => {
                let spelling = text(child, source);
                bases.push(Base {
                    name: path(&spelling),
                    global: spelling.starts_with("::"),
                    virtual_base,
                });
                clauses.push((child, public, virtual_base));
            }
            _ => {}
        }
    }
}
