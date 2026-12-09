use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tree_sitter::{InputEdit, Parser, Range as TsRange, Tree};

use crate::Result;
use crate::input;
use crate::languages::{LanguageChoice, Registry};
use crate::metrics::selection::Selection;
use crate::model::{FileFacts, ModulePath};

use super::{
    facts,
    injections::{self, ParsedInjection},
};

/// Keep parser state for one file task and reuse it for later files.
pub(crate) struct Worker {
    pub(super) registry: Arc<Registry>,
    pub(super) selection: Selection,
    parsers: HashMap<String, Parser>,
}

/// Keep a parsed file so a later patch can reuse its syntax trees.
pub(crate) struct ParsedFile {
    pub language: String,
    pub(super) recovered: bool,
    pub tree: Tree,
    pub(super) injections: Vec<ParsedInjection>,
    pub facts: FileFacts,
}

impl Worker {
    /// Create a worker with the registered grammars and empty parser state.
    pub fn new(selection: Selection) -> Result<Self> {
        Ok(Self {
            registry: Registry::shared()?,
            selection,
            parsers: HashMap::new(),
        })
    }

    /// Select a registered grammar from Tree-sitter metadata.
    pub(crate) fn select_file(&self, path: &Path) -> Result<Option<LanguageChoice>> {
        self.registry.select_file(path)
    }

    /// Parse with a language choice already selected from grammar metadata.
    pub(crate) fn analyze_selected_source(
        &mut self,
        path: &Path,
        source: Vec<u8>,
        previous: Option<&ParsedFile>,
        edits: &[InputEdit],
        choice: LanguageChoice,
    ) -> Result<ParsedFile> {
        let target = input::path_identity(path)?;
        self.analyze_selected_target(path, target, None, source, previous, edits, choice)
    }

    #[allow(clippy::too_many_arguments)]
    fn analyze_selected_target(
        &mut self,
        path: &Path,
        target: PathBuf,
        explicit_aliases: Option<Vec<PathBuf>>,
        source: Vec<u8>,
        previous: Option<&ParsedFile>,
        edits: &[InputEdit],
        choice: LanguageChoice,
    ) -> Result<ParsedFile> {
        let aliases = explicit_aliases.unwrap_or_else(|| {
            previous
                .filter(|file| file.facts.target == target)
                .map_or_else(
                    || vec![path.to_path_buf()],
                    |file| file.facts.aliases.clone(),
                )
        });
        let reusable = previous.filter(|file| {
            file.language == choice.id
                && (!edits.is_empty() || file.facts.source.as_ref() == source)
        });
        let mut old_trees = BTreeMap::new();
        if let Some(previous) = reusable {
            injections::collect_old_trees(&previous.injections, edits, &mut old_trees);
        }
        let old_root = reusable.map(|file| injections::edit_tree(file.tree.clone(), edits));
        let mut tree = self.parse_tree(&choice, &source, &[], old_root.as_ref())?;
        if choice.id == "source.cs" && crate::languages::csharp::project::extension(path, "csx") {
            let directives =
                crate::languages::csharp::conditional::lines(tree.root_node(), &source);
            if let Some(bytes) = crate::languages::csharp::script::projected(&directives, &source) {
                tree = self.parse_tree(&choice, &bytes, &[], None)?;
            }
        }
        let mut state = injections::TraversalState {
            active: HashSet::from([(choice.id.clone(), 0, source.len())]),
            next_node_id: 0,
            next_context_id: 0,
            old_trees,
        };
        let (injections, summaries) = self.analyze_layer(
            injections::LayerInput {
                choice: &choice,
                tree: &tree,
                source: &source,
                owner_range: 0..source.len(),
                inherited_module: &ModulePath::default(),
                inherited_scope: None,
                inherited_context: None,
                metric_id: choice.id.clone(),
                fragment: None,
                depth: 0,
            },
            &mut state,
        )?;
        let mut facts = facts::build_facts(
            path,
            source.into(),
            &choice,
            summaries,
            &injections,
            self.selection,
        );
        facts.target = target;
        facts.aliases = aliases;
        Ok(ParsedFile {
            language: choice.id,
            recovered: false,
            tree,
            injections,
            facts,
        })
    }

    pub(super) fn parse_tree(
        &mut self,
        choice: &LanguageChoice,
        source: &[u8],
        included_ranges: &[TsRange],
        old_tree: Option<&Tree>,
    ) -> Result<Tree> {
        let parser = match self.parsers.get_mut(&choice.id) {
            Some(parser) => parser,
            None => {
                let mut parser = Parser::new();
                parser.set_language(&choice.language)?;
                self.parsers.entry(choice.id.clone()).or_insert(parser)
            }
        };
        parser.set_included_ranges(included_ranges)?;
        parser
            .parse(source, old_tree)
            .ok_or_else(|| format!("Tree-sitter canceled parsing {}", choice.name).into())
    }
}

impl Worker {
    pub(crate) fn analyze_path(&mut self, path: &Path) -> Result<Option<ParsedFile>> {
        let Some(choice) = self.select_file(path)? else {
            return Ok(None);
        };
        let target = input::path_identity(path)?;
        let source = fs::read(&target)?;
        self.analyze_selected_source(path, source, None, &[], choice)
            .map(Some)
    }

    pub(super) fn analyze_target(
        &mut self,
        target: PathBuf,
        aliases: Vec<PathBuf>,
    ) -> Result<Option<ParsedFile>> {
        let selected = aliases
            .iter()
            .find_map(|path| {
                self.select_file(path)
                    .transpose()
                    .map(|choice| choice.map(|choice| (path, choice)))
            })
            .transpose()?;
        let Some((path, choice)) = selected else {
            return Ok(None);
        };
        let source = fs::read(&target)?;
        let path = path.to_path_buf();
        let parsed =
            self.analyze_selected_target(&path, target, Some(aliases), source, None, &[], choice)?;
        Ok(Some(parsed))
    }
}
