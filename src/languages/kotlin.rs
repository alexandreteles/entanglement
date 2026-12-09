use crate::languages::syntax::ancestors;
use crate::languages::syntax::children as named_children;
mod conventions;
mod facts;
mod scopes;
mod syntax;
mod tokens;

use tree_sitter::{Language, Node, Tree};

use super::query::QueryAnalyzer;
use super::{CaptureOptions, CapturedTree, LanguageHandler, LanguageSpec, ResolutionFamily};
use crate::Result;
use crate::metrics::{SyntaxEvent, SyntaxRole};

const KOTLIN_PROJECT_MANIFESTS: &[&str] = &[
    "settings.gradle.kts",
    "build.gradle.kts",
    "settings.gradle",
    "build.gradle",
    "pom.xml",
];

pub(super) const LANGUAGE_SPEC: LanguageSpec = LanguageSpec {
    scope: "source.kotlin",
    resolution_family: ResolutionFamily::KotlinModules,
    project_manifests: KOTLIN_PROJECT_MANIFESTS,
    file_module_rules: None,
    build,
};

pub(super) fn build(_: &str, language: &Language) -> Result<Box<dyn LanguageHandler>> {
    let query = QueryAnalyzer::new(language, include_str!("../queries/kotlin.scm"))?;
    Ok(Box::new(Analyzer { query }))
}

struct Analyzer {
    query: QueryAnalyzer,
}

impl LanguageHandler for Analyzer {
    fn capture(&self, tree: &Tree, source: &[u8], options: CaptureOptions) -> Result<CapturedTree> {
        let root = tree.root_node();
        let scope_index = scopes::ScopeIndex::new(root, source);
        let mut shared = self.query.capture(tree, source, false);
        syntax::append_kotlin_decision_events(
            scope_index.nodes(),
            &mut shared.events,
            &mut shared.parents,
        );
        let query_functions = std::mem::take(&mut shared.functions);
        shared.functions = scopes::capture(&scope_index, query_functions);
        shared.events.retain_mut(|event| {
            if event.role != SyntaxRole::Function {
                return true;
            }
            if let Some(function) = shared
                .functions
                .iter()
                .filter(|function| {
                    function.range.end == event.end_byte && function.range.start == event.start_byte
                })
                .max_by_key(|function| function.range.start)
            {
                event.start_byte = function.range.start;
                event.start_row = function.line - 1;
                true
            } else {
                false
            }
        });
        if let Some(script) = shared
            .functions
            .iter()
            .find(|function| function.name.starts_with("script@"))
        {
            shared.events.push(SyntaxEvent {
                role: SyntaxRole::Function,
                start_byte: script.range.start,
                end_byte: script.range.end,
                start_row: script.line - 1,
                end_row: root.end_position().row,
                end_column: root.end_position().column,
                node_id: root.id(),
                parent_id: None,
                terminal: false,
            });
            shared.parents.entry(root.id()).or_insert(None);
        }
        if options.tokens {
            shared.tokens = tokens::capture(root, source, scope_index.contexts());
        }

        let semantic = if options.semantic {
            facts::capture(&scope_index)
        } else {
            super::SemanticStore::default()
        };
        let mut captured = CapturedTree::from(shared).with_semantics(semantic);
        captured.facts.semantic.resolution_family = Some(ResolutionFamily::KotlinModules);
        captured.facts.semantic.file_module_rules = LANGUAGE_SPEC.file_module_rules;
        Ok(captured)
    }
}

fn is_comment(kind: &str) -> bool {
    matches!(kind, "line_comment" | "multiline_comment")
}

fn all_nodes(root: Node<'_>) -> Vec<Node<'_>> {
    let mut nodes = Vec::new();
    let mut cursor = root.walk();
    loop {
        nodes.push(cursor.node());
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                nodes.sort_by_key(|node| (node.start_byte(), node.end_byte()));
                return nodes;
            }
        }
    }
}
