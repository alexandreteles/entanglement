mod events;
pub(super) mod handler;
mod injections;
pub(crate) mod ranges;
mod roles;
mod tokens;

use std::cell::RefCell;
use std::collections::HashMap;

use tree_sitter::{Language, Query, QueryCapture, QueryCursor, StreamingIterator, Tree};

use crate::Result;
use crate::metrics::{SyntaxEvent, SyntaxRole, cyclomatic::FunctionScope, halstead::HalsteadToken};

use super::InjectionRequest;

pub(crate) use tokens::TokenRules;

/// A compiled analysis query with the common capture conventions indexed once.
pub(crate) struct QueryAnalyzer {
    query: Query,
    roles: Vec<Option<SyntaxRole>>,
    syntax_node: Option<u32>,
    function: Option<u32>,
    function_name: Option<u32>,
    injection_content: Option<u32>,
    injection_language: Option<u32>,
    injection_host: Option<u32>,
    injection_patterns: HashMap<usize, InjectionProperties>,
    token_rules: TokenRules,
}

#[derive(Clone)]
struct InjectionProperties {
    language: Option<String>,
    language_capture: Option<u32>,
    include_children: bool,
    priority: i32,
    inherit_scope: bool,
    inherit_metrics: bool,
    inherit_context: bool,
    share_bindings: bool,
    publish_exports: bool,
    registered_only: bool,
}

impl Default for InjectionProperties {
    fn default() -> Self {
        Self {
            language: None,
            language_capture: None,
            include_children: false,
            priority: 0,
            inherit_scope: false,
            inherit_metrics: false,
            inherit_context: false,
            share_bindings: false,
            publish_exports: true,
            registered_only: false,
        }
    }
}

impl InjectionProperties {
    fn from_query_pattern(query: &Query, pattern_index: usize) -> Option<Self> {
        let mut properties = Self::default();
        let mut found = false;
        for property in query.property_settings(pattern_index) {
            match property.key.as_ref() {
                "injection.language" => {
                    found = true;
                    if let Some(capture_id) = property.capture_id {
                        properties.language_capture = Some(capture_id as u32);
                    } else {
                        properties.language = property.value.as_deref().map(str::to_owned);
                    }
                }
                "injection.include-children" => {
                    found = true;
                    properties.include_children = property.value.as_deref() != Some("false");
                }
                "injection.priority" => {
                    found = true;
                    properties.priority = property
                        .value
                        .as_deref()
                        .and_then(|value| value.parse().ok())
                        .unwrap_or_default();
                }
                "injection.inherit-scope" => {
                    properties.inherit_scope = property.value.as_deref() == Some("true");
                }
                "injection.inherit-metrics" => {
                    properties.inherit_metrics = property.value.as_deref() == Some("true");
                }
                "injection.inherit-context" => {
                    properties.inherit_context = property.value.as_deref() == Some("true");
                }
                "injection.share-bindings" => {
                    properties.share_bindings = property.value.as_deref() == Some("true");
                }
                "injection.publish-exports" => {
                    properties.publish_exports = property.value.as_deref() != Some("false");
                }
                "injection.registered-only" => {
                    found = true;
                    properties.registered_only = property.value.as_deref() == Some("true");
                }
                _ => {}
            }
        }
        found.then_some(properties)
    }
}

/// Common facts emitted by language queries before syntax-specific adapters run.
#[derive(Default)]
pub(crate) struct QueryFacts {
    pub events: Vec<SyntaxEvent>,
    pub parents: HashMap<usize, Option<usize>>,
    pub functions: Vec<FunctionScope>,
    pub tokens: Vec<HalsteadToken>,
    pub injections: Vec<InjectionRequest>,
}

impl QueryAnalyzer {
    /// Compile one query and index standard capture names and injection settings.
    pub(crate) fn new(language: &Language, source: &str) -> Result<Self> {
        let query = Query::new(language, source)?;
        let roles = query
            .capture_names()
            .iter()
            .map(|name| roles::capture_role(name))
            .collect();
        let capture = |name| query.capture_index_for_name(name);
        let injection_content = capture("injection.content");
        let injection_language = capture("injection.language");
        let injection_host = capture("injection.host");
        let injection_patterns = (0..query.pattern_count())
            .filter_map(|index| {
                InjectionProperties::from_query_pattern(&query, index)
                    .map(|properties| (index, properties))
            })
            .collect();
        Ok(Self {
            syntax_node: capture("syntax.node"),
            function: capture("metric.function"),
            function_name: capture("metric.function.name"),
            injection_content,
            injection_language,
            injection_host,
            injection_patterns,
            roles,
            query,
            token_rules: TokenRules::default(),
        })
    }

    pub(crate) fn with_token_rules(mut self, rules: TokenRules) -> Self {
        self.token_rules = rules;
        self
    }

    /// Find a capture ID for a language adapter without exposing the compiled query.
    pub(crate) fn capture_id(&self, name: &str) -> Option<u32> {
        self.query.capture_index_for_name(name)
    }

    /// Capture shared syntax facts and let one language adapter consume each match.
    pub(crate) fn capture_with<'tree>(
        &self,
        tree: &'tree Tree,
        source: &'tree [u8],
        include_tokens: bool,
        on_match: impl FnMut(usize, &[QueryCapture<'tree>], &[u8]),
    ) -> QueryFacts {
        self.capture_node(
            tree.root_node(),
            source,
            include_tokens,
            &ranges::included(tree),
            on_match,
        )
    }

    /// Capture one grammatical fragment with its original source coordinates.
    pub(crate) fn capture_node<'tree>(
        &self,
        root: tree_sitter::Node<'tree>,
        source: &'tree [u8],
        include_tokens: bool,
        included: &[tree_sitter::Range],
        mut on_match: impl FnMut(usize, &[QueryCapture<'tree>], &[u8]),
    ) -> QueryFacts {
        let mut facts = QueryFacts::default();
        let has_errors = root.has_error();
        let mut run = |cursor: &mut QueryCursor| {
            let mut matches = cursor.matches(&self.query, root, source);
            while let Some(query_match) = matches.next() {
                let captures = query_match.captures();
                let retained;
                let captures = if has_errors {
                    retained = captures
                        .iter()
                        .copied()
                        .filter(|capture| {
                            Some(capture.index) == self.syntax_node
                                || !tokens::recovered_jsx_prose(capture.node, source)
                        })
                        .collect::<Vec<_>>();
                    retained.as_slice()
                } else {
                    captures
                };
                facts.record_syntax(self, captures, included, source);
                facts.record_injections(self, query_match.pattern_index, captures, source);
                on_match(query_match.pattern_index, captures, source);
            }
        };
        QUERY_CURSOR.with(|cell| {
            if let Ok(mut cursor) = cell.try_borrow_mut() {
                run(&mut cursor);
            } else {
                let mut fallback = QueryCursor::new();
                run(&mut fallback);
            }
        });
        facts.finish(root, source, include_tokens, included, self.token_rules);
        facts
    }

    /// Capture common syntax facts when no language-specific adapter is needed.
    pub(crate) fn capture(&self, tree: &Tree, source: &[u8], include_tokens: bool) -> QueryFacts {
        self.capture_with(tree, source, include_tokens, |_, _, _| {})
    }
}

thread_local! {
    static QUERY_CURSOR: RefCell<QueryCursor> = RefCell::new(QueryCursor::new());
}

impl QueryFacts {
    fn finish(
        &mut self,
        root: tree_sitter::Node<'_>,
        source: &[u8],
        include_tokens: bool,
        included: &[tree_sitter::Range],
        token_rules: TokenRules,
    ) {
        self.deduplicate();
        injections::merge(&mut self.injections);
        if include_tokens {
            self.tokens = tokens::capture(root, source, included, token_rules);
            let mut comments = self
                .events
                .iter()
                .filter(|event| event.role == SyntaxRole::Comment)
                .map(|event| (event.start_byte, event.end_byte))
                .collect::<Vec<_>>();
            if !comments.is_empty() {
                comments.sort_unstable();
                let mut merged = Vec::<(usize, usize)>::with_capacity(comments.len());
                for (start, end) in comments {
                    if let Some(last) = merged.last_mut()
                        && start <= last.1
                    {
                        last.1 = last.1.max(end);
                    } else {
                        merged.push((start, end));
                    }
                }
                let mut comment_index = 0usize;
                self.tokens.retain(|token| {
                    while comment_index < merged.len()
                        && merged[comment_index].1 <= token.start_byte
                    {
                        comment_index += 1;
                    }
                    !(comment_index < merged.len()
                        && merged[comment_index].0 <= token.start_byte
                        && token.end_byte <= merged[comment_index].1)
                });
            }
        }
    }
}
