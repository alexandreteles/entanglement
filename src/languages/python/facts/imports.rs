mod parse;

use std::ops::Range;

use tree_sitter::Node;

use crate::model::{Export, Import, LocalBinding};

use super::SemanticFacts;
use super::syntax::{ancestors, body, is_top_level};
use parse::ImportedName;

pub(super) fn collect(
    root: Node<'_>,
    nodes: &[Node<'_>],
    source: &[u8],
    facts: &mut SemanticFacts,
) -> Vec<Range<usize>> {
    let mut excluded = Vec::new();
    for &statement in nodes
        .iter()
        .filter(|node| matches!(node.kind(), "import_statement" | "import_from_statement"))
    {
        excluded.push(statement.byte_range());
        let module_level = is_top_level(statement);
        for name in parse::imports(statement, source) {
            add_import(statement, &name, root, module_level, facts);
            if module_level && !name.wildcard {
                add_export(statement, &name, root, facts);
            }
        }
    }
    excluded
}

fn add_import(
    statement: Node<'_>,
    item: &ImportedName,
    root: Node<'_>,
    module_level: bool,
    facts: &mut SemanticFacts,
) {
    for scope in scopes(statement, root, module_level) {
        facts.imports.push(Import {
            path: Vec::new(),
            alias: item
                .alias
                .clone()
                .or_else(|| item.namespace.then(|| item.binding.clone())),
            source: Some(item.source.clone()),
            imported_name: item.imported_name.clone(),
            namespace: item.namespace,
            start_byte: statement.start_byte(),
            end_byte: statement.end_byte(),
            module: Default::default(),
            scope_start: scope.start,
            scope_end: scope.end,
            is_public: module_level,
            context_id: 0,
        });
    }
    if !module_level && !item.wildcard {
        add_local(statement, item, facts);
    }
}

fn add_export(statement: Node<'_>, item: &ImportedName, root: Node<'_>, facts: &mut SemanticFacts) {
    facts.exports.push(Export {
        source: Some(item.source.clone()),
        imported_name: item.imported_name.clone(),
        local_name: Some(item.binding.clone()),
        exported_name: item.binding.clone(),
        namespace: item.namespace,
        start_byte: statement.start_byte(),
        end_byte: statement.end_byte(),
        scope_start: root.start_byte(),
        scope_end: root.end_byte(),
        context_id: 0,
    });
}

fn scopes(statement: Node<'_>, root: Node<'_>, module_level: bool) -> Vec<Range<usize>> {
    if module_level {
        return vec![root.byte_range()];
    }
    let owner = ancestors(statement).skip(1).find(|item| {
        matches!(
            item.kind(),
            "function_definition" | "class_definition" | "lambda"
        )
    });
    match owner {
        Some(owner) if owner.kind() == "class_definition" => {
            super::bindings::class_segments(owner, statement.end_byte())
        }
        Some(owner) => std::iter::once(
            statement.end_byte().max(body(owner).start_byte())..body(owner).end_byte(),
        )
        .collect(),
        None => std::iter::once(statement.end_byte()..root.end_byte()).collect(),
    }
}

fn add_local(statement: Node<'_>, item: &ImportedName, facts: &mut SemanticFacts) {
    let Some(owner) = ancestors(statement)
        .skip(1)
        .take_while(|item| item.kind() != "class_definition")
        .find(|item| matches!(item.kind(), "function_definition" | "lambda"))
    else {
        return;
    };
    let scope = body(owner);
    facts.locals.push(LocalBinding {
        name: item.binding.clone(),
        start_byte: statement.start_byte(),
        end_byte: statement.end_byte(),
        scope_start: scope.start_byte(),
        scope_end: scope.end_byte(),
        context_id: 0,
        ..LocalBinding::default()
    });
}
