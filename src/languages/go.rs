mod captures;
mod facts;
pub(crate) mod literals;
mod scopes;
mod syntax;

use tree_sitter::{Language, Tree};

use super::query::QueryAnalyzer;
use super::{CaptureOptions, CapturedTree, LanguageHandler, LanguageSpec, ResolutionFamily};
use crate::Result;

pub(super) const LANGUAGE_SPEC: LanguageSpec = LanguageSpec {
    scope: "source.go",
    resolution_family: ResolutionFamily::GoPackages,
    project_manifests: &["go.mod"],
    file_module_rules: None,
    build,
};

pub(super) fn build(_: &str, language: &Language) -> Result<Box<dyn LanguageHandler>> {
    let query = QueryAnalyzer::new(language, include_str!("../queries/go.scm"))?;
    let captures = captures::Captures::new(&query);
    Ok(Box::new(Analyzer { query, captures }))
}

struct Analyzer {
    query: QueryAnalyzer,
    captures: captures::Captures,
}

impl LanguageHandler for Analyzer {
    fn capture(&self, tree: &Tree, source: &[u8], options: CaptureOptions) -> Result<CapturedTree> {
        if !options.semantic {
            return Ok(CapturedTree::from(self.query.capture(
                tree,
                source,
                options.tokens,
            )));
        }
        let mut semantic = facts::CaptureFacts::new(tree.root_node().byte_range());
        let shared =
            self.query
                .capture_with(tree, source, options.tokens, |_, captures, source| {
                    semantic.record(&self.captures, captures, source);
                });
        Ok(CapturedTree::from(shared).with_semantics(semantic.finish()))
    }
}
