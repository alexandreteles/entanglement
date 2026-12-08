use super::{declarator, *};
use crate::languages::syntax::{ancestors, collect_parse_errors};
use crate::model::{
    Definition, DefinitionKind, LocalBinding, ModulePath, Reference, ReferenceKind, SemanticStore,
};
use std::collections::BTreeMap;
use tree_sitter::Node;

pub(crate) mod calls;
mod declarations;
mod expressions;
mod values;

#[derive(Clone, Debug, Default)]
pub(crate) struct Data {
    pub cpp: bool,
    pub lambdas: BTreeMap<usize, usize>,
    pub receivers: BTreeMap<usize, String>,
    pub global_names: std::collections::BTreeSet<usize>,
    pub missing_build: bool,
    pub visibility: BTreeMap<usize, String>,
    pub virtual_bases: std::collections::BTreeSet<usize>,
    pub tags: BTreeMap<usize, DefinitionKind>,
    pub aliases: BTreeMap<String, (usize, usize, Vec<String>)>,
    pub classes: BTreeMap<Vec<String>, Vec<Base>>,
    pub errors: Vec<(usize, usize)>,
    pub symbols: BTreeMap<(usize, String), Symbol>,
    pub calls: BTreeMap<usize, Invocation>,
    pub using: Vec<(usize, usize, Vec<String>, bool)>,
    pub module: Option<String>,
    pub module_interface: bool,
    pub imports: Vec<(usize, usize, String, bool)>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Symbol {
    pub parameters: Option<Vec<String>>,
    pub qualifiers: String,
    pub minimum: usize,
    pub variadic: bool,
    pub body: bool,
    pub internal: bool,
    pub c_linkage: bool,
    pub dynamic: bool,
    pub member: bool,
    pub instance_field: bool,
    pub enum_qualifier: Option<String>,
    pub exported: bool,
    pub result: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Base {
    pub name: Vec<String>,
    pub global: bool,
    pub virtual_base: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Invocation {
    pub constructor: bool,
    pub operator: bool,
    pub arguments: Vec<Option<String>>,
    pub receiver: Option<String>,
    pub indirect: bool,
    pub qualified: bool,
}

/// Capture declarations, bindings and references from one preprocessing view.
pub(crate) fn capture(
    tree: &Tree,
    source: &[u8],
    cpp: bool,
    include_structure: bool,
) -> SemanticStore {
    let mut store = SemanticStore::default();
    if include_structure {
        store.semantic.structure_language =
            Some(if cpp { "source.cpp" } else { "source.c" }.into());
        store.semantic.structure_fingerprint = Some(crate::structure::syntax::fingerprint(
            tree.root_node(),
            None,
            source,
            &[],
        ));
        store.semantic.structure_errors = tree.root_node().has_error();
    }
    let mut data = Data {
        cpp,
        errors: collect_parse_errors(tree.root_node())
            .into_iter()
            .map(|range| (range.start, range.end))
            .collect(),
        ..Default::default()
    };
    let mut pending = vec![tree.root_node()];
    while let Some(node) = pending.pop() {
        if node.kind() == "qualified_identifier" && source[node.byte_range()].starts_with(b"::") {
            data.global_names.insert(node.start_byte());
        }
        if cpp
            && node.kind() == "call_expression"
            && node
                .child_by_field_name("function")
                .is_some_and(|function| &source[function.byte_range()] == b"noexcept")
        {
            continue;
        }
        match node.kind() {
            "function_definition"
            | "declaration"
            | "field_declaration"
            | "type_definition"
            | "alias_declaration"
            | "struct_specifier"
            | "class_specifier"
            | "enum_specifier"
            | "enumerator"
            | "union_specifier"
            | "lambda_expression"
            | "for_range_loop"
            | "parameter_declaration"
            | "optional_parameter_declaration" => {
                declarations::capture(node, source, &mut data, &mut store, include_structure)
            }
            "call_expression" => calls::call(node, source, &mut data, &mut store),
            "field_initializer" => {
                if let Some(target) = named_children(node).find(|child| child.kind() != "comment") {
                    calls::reference(
                        target,
                        path(&text(target, source)),
                        ReferenceKind::MemberInitializer,
                        source,
                        &mut store,
                    );
                }
            }
            "identifier" | "field_expression" => {
                values::capture(node, source, &mut data, &mut store)
            }
            "init_declarator"
            | "binary_expression"
            | "pointer_expression"
            | "namespace_alias_definition" => {
                expressions::special(node, source, &mut data, &mut store)
            }
            "type_identifier" => calls::type_reference(node, source, &mut data, &mut store),
            "qualified_identifier"
                if node.parent().is_some_and(|parent| {
                    parent.kind() == "function_declarator"
                        && parent.child_by_field_name("declarator") == Some(node)
                }) =>
            {
                if let Some(owner) = node.child_by_field_name("scope") {
                    calls::reference(
                        owner,
                        path(&text(owner, source)),
                        ReferenceKind::Type,
                        source,
                        &mut store,
                    );
                }
            }
            "qualified_identifier" => values::capture(node, source, &mut data, &mut store),
            "using_declaration" => {
                let written = text(node, source);
                let value = written
                    .trim_end_matches(';')
                    .trim_start_matches("using ")
                    .trim();
                let target = value.trim_start_matches("namespace ");
                data.using.push((
                    node.start_byte(),
                    scope(node).end_byte(),
                    path(target),
                    value != target,
                ));
            }
            "module_declaration" => {
                let written = text(node, source);
                if let Some((_, name)) = written.split_once("module") {
                    let name = name.trim().trim_end_matches(';').trim();
                    if !name.is_empty() && !name.starts_with(':') {
                        data.module_interface = exported(node) || name.contains(':');
                        data.module = Some(name.replace(' ', ""));
                    }
                }
            }
            "import_declaration" => {
                let written = text(node, source);
                let name = written
                    .trim_start_matches("import")
                    .trim()
                    .trim_end_matches(';')
                    .trim();
                data.imports.push((
                    node.parent()
                        .filter(|parent| parent.kind() == "export_declaration")
                        .map_or(node.start_byte(), |parent| parent.start_byte()),
                    node.end_byte(),
                    if name.starts_with(['"', '<']) {
                        name.into()
                    } else {
                        name.replace(' ', "")
                    },
                    exported(node),
                ));
            }
            _ => {}
        }
        if !matches!(
            node.kind(),
            "sizeof_expression"
                | "alignof_expression"
                | "decltype"
                | "noexcept"
                | "requires_expression"
                | "requires_clause"
                | "static_assert_declaration"
        ) {
            pending.extend(named_children(node).rev());
        }
    }
    store.semantic.c_family = Some(Box::new(data));
    store
}

fn path(name: &str) -> Vec<String> {
    name.split("::")
        .filter(|part| !part.is_empty())
        .map(|part| part.trim().to_owned())
        .collect()
}

fn scope(node: Node<'_>) -> Node<'_> {
    ancestors(node)
        .skip(1)
        .find(|parent| {
            matches!(
                parent.kind(),
                "compound_statement"
                    | "for_statement"
                    | "for_range_loop"
                    | "if_statement"
                    | "while_statement"
                    | "switch_statement"
                    | "catch_clause"
                    | "function_definition"
                    | "lambda_expression"
                    | "field_declaration_list"
                    | "translation_unit"
            )
        })
        .unwrap_or(node)
}

fn exported(node: Node<'_>) -> bool {
    ancestors(node).any(|parent| {
        parent.kind() == "export_declaration"
            || parent.kind() == "module_declaration"
                && parent
                    .child(0)
                    .is_some_and(|child| child.kind() == "export")
    })
}

pub(crate) fn visibility(node: Node<'_>, source: &[u8]) -> &'static str {
    let Some(mut member) = ancestors(node).find(|parent| {
        parent
            .parent()
            .is_some_and(|outer| outer.kind() == "field_declaration_list")
    }) else {
        return "public";
    };
    let class_default = member
        .parent()
        .and_then(|body| body.parent())
        .is_some_and(|class| class.kind() == "class_specifier");
    while let Some(previous) = member.prev_named_sibling() {
        if previous.kind() == "access_specifier" {
            return match &source[previous.byte_range()] {
                b"private" => "private",
                b"protected" => "protected",
                _ => "public",
            };
        }
        member = previous;
    }
    if class_default { "private" } else { "public" }
}

fn owner_path(node: Node<'_>, source: &[u8]) -> Vec<String> {
    ancestors(node)
        .skip(1)
        .find(|parent| parent.kind() == "function_definition" || declarator::scoped_enum(*parent))
        .and_then(|parent| parent.child_by_field_name("declarator"))
        .and_then(|declaration| declarator::callable(declaration, source))
        .map(|mut callable| {
            callable.path.pop();
            callable.path
        })
        .unwrap_or_else(|| declarator::owners(node, source))
}
