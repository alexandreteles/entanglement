use tree_sitter::Node;

use crate::languages::CapturedTree;
use crate::metrics::cyclomatic::FunctionScope;
use crate::model::{Definition, DefinitionKind, Export, Import, ModulePath};

pub(super) fn add_component_surface(root: Node<'_>, captured: &mut CapturedTree) {
    let range = root.byte_range();
    captured.functions.push(FunctionScope {
        name: "<component>".into(),
        range: range.clone(),
        line: root.start_position().row + 1,
    });
    captured.facts.definitions.push(Definition {
        declaration: None,
        name: "<component>".into(),
        kind: DefinitionKind::Other,
        module: ModulePath::default(),
        start_byte: range.start,
        end_byte: range.end,
        scope_start: range.start,
        scope_end: range.end,
        is_public: true,
        inline_module: false,
        external_module: false,
        context_id: 0,
    });
    captured.facts.exports.push(Export {
        source: None,
        imported_name: None,
        local_name: Some("<component>".into()),
        exported_name: "default".into(),
        namespace: false,
        start_byte: range.start,
        end_byte: range.end,
        scope_start: range.start,
        scope_end: range.end,
        context_id: 0,
    });
}

pub(super) fn import_fact(
    statement: Node<'_>,
    module_source: &str,
    imported_name: Option<String>,
    alias: Option<String>,
    namespace: bool,
) -> Import {
    Import {
        path: Vec::new(),
        alias,
        source: Some(module_source.to_owned()),
        imported_name,
        namespace,
        start_byte: statement.start_byte(),
        end_byte: statement.end_byte(),
        module: ModulePath::default(),
        scope_start: 0,
        scope_end: 0,
        is_public: false,
        context_id: 0,
    }
}

pub(super) fn export_fact(
    statement: Node<'_>,
    module_source: Option<String>,
    imported_name: Option<String>,
    local_name: Option<String>,
    exported_name: String,
    namespace: bool,
) -> Export {
    Export {
        source: module_source,
        imported_name,
        local_name,
        exported_name,
        namespace,
        start_byte: statement.start_byte(),
        end_byte: statement.end_byte(),
        scope_start: 0,
        scope_end: 0,
        context_id: 0,
    }
}
