use crate::languages::syntax::{named_children as children, str_text as text};
mod inline;

pub(super) use inline::inline_templates;

use tree_sitter::{Language, Tree};

use crate::Result;
use crate::languages::{CaptureOptions, CapturedTree, LanguageHandler};
use crate::metrics::cyclomatic::FunctionScope;

use super::super::query::{QueryAnalyzer, TokenRules};

const ANGULAR_TOKEN_RULES: TokenRules = TokenRules {
    skip_kinds: &["text", "tag_name", "attribute_name", "raw_text"],
    operator_kinds: &[
        "control_keyword",
        "special_keyword",
        "conditional_operator",
        "coalescing_operator",
        "unary_operator",
        "ternary_operator",
        "pipe_operator",
    ],
};

pub(super) fn build(language: &Language) -> Result<Box<dyn LanguageHandler>> {
    let query = QueryAnalyzer::new(
        language,
        &format!(
            "{}\n{}",
            include_str!("../../queries/html.scm"),
            include_str!("../../queries/angular.scm")
        ),
    )?
    .with_token_rules(ANGULAR_TOKEN_RULES);
    Ok(Box::new(Analyzer { query }))
}

struct Analyzer {
    query: QueryAnalyzer,
}

impl LanguageHandler for Analyzer {
    fn capture(&self, tree: &Tree, source: &[u8], options: CaptureOptions) -> Result<CapturedTree> {
        let mut captured: CapturedTree = self.query.capture(tree, source, options.tokens).into();
        link_branches(tree.root_node(), &mut captured);
        captured.functions.push(FunctionScope {
            name: "<template>".into(),
            range: tree.root_node().byte_range(),
            line: tree.root_node().start_position().row + 1,
        });
        Ok(captured)
    }
}

fn link_branches(root: tree_sitter::Node<'_>, captured: &mut CapturedTree) {
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        let mut paired_if = None;
        for child in children(node) {
            match child.kind() {
                "if_statement" => paired_if = Some(child.id()),
                "else_if_statement" | "else_statement" => {
                    if let Some(parent) = paired_if {
                        captured.parents.insert(child.id(), Some(parent));
                    }
                }
                "comment" => {}
                _ => paired_if = None,
            }
            pending.push(child);
        }
    }
}
