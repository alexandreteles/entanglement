mod facts;
mod syntax;

use tree_sitter::{Language, Node, Tree};

use super::query::QueryAnalyzer;
use super::syntax::{collect_named_nodes, named_children};
use super::{CaptureOptions, CapturedTree, LanguageHandler, LanguageSpec, ResolutionFamily};
use crate::Result;

const PYTHON_PROJECT_MANIFESTS: &[&str] = &["pyproject.toml", "setup.py", "setup.cfg"];

pub(super) const LANGUAGE_SPEC: LanguageSpec = LanguageSpec {
    scope: "source.python",
    resolution_family: ResolutionFamily::FileModules,
    project_manifests: PYTHON_PROJECT_MANIFESTS,
    file_module_rules: Some(&facts::PYTHON_FILE_MODULE_RULES),
    build,
};

pub(super) fn build(_: &str, language: &Language) -> Result<Box<dyn LanguageHandler>> {
    let query = include_str!("../queries/python.scm");
    let query = QueryAnalyzer::new(language, query)?;
    let content = query.capture_id("injection.content");
    Ok(Box::new(Analyzer { query, content }))
}

struct Analyzer {
    query: QueryAnalyzer,
    content: Option<u32>,
}

impl LanguageHandler for Analyzer {
    fn capture(&self, tree: &Tree, source: &[u8], options: CaptureOptions) -> Result<CapturedTree> {
        let mut unanalyzed = Vec::new();
        let mut shared = self
            .query
            .capture_with(tree, source, options.tokens, |_, captures, _| {
                for capture in captures
                    .iter()
                    .filter(|item| Some(item.index) == self.content)
                {
                    if changes_runtime_text(capture.node, source) {
                        unanalyzed.push((capture.node.start_byte(), capture.node.end_byte()));
                    }
                }
            });
        let root = tree.root_node();
        let nodes = collect_named_nodes(root);
        syntax::normalize_comprehension_parents(&nodes, &mut shared.parents);
        for injection in &mut shared.injections {
            if unanalyzed.contains(&(injection.range.start, injection.range.end)) {
                injection.guest_ranges.clear();
            }
        }

        let semantic = if options.semantic {
            facts::capture(root, &nodes, source)
        } else {
            super::SemanticStore::default()
        };
        Ok(CapturedTree::from(shared).with_semantics(semantic))
    }
}

fn changes_runtime_text(string: Node<'_>, source: &[u8]) -> bool {
    let Some(start) = named_children(string).find(|child| child.kind() == "string_start") else {
        return true;
    };
    let (raw, bytes) = string_flags(start, source);
    if bytes {
        return true;
    }
    for child in named_children(string) {
        match child.kind() {
            "string_content" if has_runtime_escape(child, raw) => return true,
            "interpolation" if has_format_transform(child) => return true,
            _ => {}
        }
    }
    false
}

fn string_flags(start: Node<'_>, source: &[u8]) -> (bool, bool) {
    let Some(text) = source.get(start.byte_range()) else {
        return (false, false);
    };
    let Some(quote) = text.iter().position(|byte| matches!(byte, b'\'' | b'"')) else {
        return (false, false);
    };
    let prefix = &text[..quote];
    (
        prefix.iter().any(|byte| matches!(byte, b'r' | b'R')),
        prefix.iter().any(|byte| matches!(byte, b'b' | b'B')),
    )
}

fn has_runtime_escape(content: Node<'_>, raw: bool) -> bool {
    let mut pending = vec![content];
    while let Some(node) = pending.pop() {
        if node.kind() == "escape_interpolation" || (!raw && node.kind() == "escape_sequence") {
            return true;
        }
        pending.extend(named_children(node));
    }
    false
}

fn has_format_transform(interpolation: Node<'_>) -> bool {
    named_children(interpolation)
        .any(|child| matches!(child.kind(), "format_specifier" | "type_conversion"))
}
