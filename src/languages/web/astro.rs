use tree_sitter::{Language, Tree};

use crate::Result;
use crate::languages::{CaptureOptions, CapturedTree, LanguageHandler};

use super::super::query::{QueryAnalyzer, TokenRules};
use super::facts::{CaptureFacts, Captures};
use super::module_facts::add_component_surface;

mod injections;
mod semantics;

const ASTRO_TOKEN_RULES: TokenRules = TokenRules {
    skip_kinds: &["cdata", "raw_text"],
    operator_kinds: &[],
};

pub(super) fn build(language: &Language) -> Result<Box<dyn LanguageHandler>> {
    let source = format!(
        "{}\n{}\n{}\n{}",
        include_str!("../../queries/web.scm"),
        include_str!("../../queries/typescript.scm"),
        include_str!("../../queries/astro.scm"),
        include_str!("../../queries/astro-injections.scm"),
    );
    let query = QueryAnalyzer::new(language, &source)?.with_token_rules(ASTRO_TOKEN_RULES);
    Ok(Box::new(Analyzer {
        component_reference: query.capture_id("astro.component.reference"),
        frontmatter: query.capture_id("astro.frontmatter"),
        captures: Captures::new(&query),
        query,
    }))
}

struct Analyzer {
    query: QueryAnalyzer,
    captures: Captures,
    component_reference: Option<u32>,
    frontmatter: Option<u32>,
}

impl LanguageHandler for Analyzer {
    fn capture(&self, tree: &Tree, source: &[u8], options: CaptureOptions) -> Result<CapturedTree> {
        let root = tree.root_node();
        let root_range = root.byte_range();
        let mut facts = CaptureFacts::new(root_range.clone());
        let mut extras = semantics::Extras::default();
        let query = self
            .query
            .capture_with(tree, source, options.tokens, |_, captures, bytes| {
                facts.record(&self.captures, captures, bytes);
                extras.record(self, captures, bytes, &root_range);
            });
        let cutoff = extras.frontmatter_start.unwrap_or(root_range.start);
        let semantic = facts.finish(root);
        let mut captured = CapturedTree::from(query).with_semantics(semantic);

        semantics::finish(&mut extras, cutoff, &mut captured);
        injections::configure(root, source, cutoff, &mut captured.injections);
        captured.tokens.retain(|token| token.start_byte >= cutoff);
        add_component_surface(root, &mut captured);
        captured
            .functions
            .sort_by_key(|function| (function.range.start, function.range.end));
        Ok(captured)
    }
}
