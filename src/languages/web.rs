mod angular;
mod astro;
mod exports;
mod facts;
mod imports;
mod module_facts;
mod reexports;
mod svelte;
mod syntax;

use tree_sitter::{Language, Tree};

use super::query::{QueryAnalyzer, handler::syntax_only};
use super::{
    CaptureOptions, CapturedTree, FileModuleLayout, FileModuleRules, LanguageHandler, LanguageSpec,
    ResolutionFamily,
};
use crate::Result;

const WEB_EXTENSIONS: &[&str] = &[
    "ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs", "d.ts", "svelte", "astro",
];
const WEB_REMAPS: &[(&str, &[&str])] = &[
    ("js", &["ts", "tsx"]),
    ("jsx", &["tsx"]),
    ("mjs", &["mts"]),
    ("cjs", &["cts"]),
    ("svelte", &["svelte.ts", "svelte.js"]),
];
const WEB_INDEX_STEMS: &[&str] = &["index"];
const WEB_UNRESOLVED_PREFIXES: &[&str] = &["@/", "~/", "$lib"];
const WEB_MANIFESTS: &[&str] = &["package.json", "tsconfig.json", "jsconfig.json"];
const WEB_MODULE_RULES: FileModuleRules = FileModuleRules {
    extensions: WEB_EXTENSIONS,
    remaps: WEB_REMAPS,
    index_stems: WEB_INDEX_STEMS,
    unresolved_prefixes: WEB_UNRESOLVED_PREFIXES,
    layout: FileModuleLayout::SlashRelative,
    module_bindings_shadow: false,
    wildcard_imports_shadow: false,
};

const fn module_spec(scope: &'static str) -> LanguageSpec {
    LanguageSpec {
        scope,
        resolution_family: ResolutionFamily::FileModules,
        project_manifests: WEB_MANIFESTS,
        file_module_rules: Some(&WEB_MODULE_RULES),
        build,
    }
}

const fn markup_spec(scope: &'static str) -> LanguageSpec {
    LanguageSpec {
        scope,
        resolution_family: ResolutionFamily::None,
        project_manifests: &[],
        file_module_rules: None,
        build,
    }
}

pub(super) const LANGUAGE_SPECS: &[LanguageSpec] = &[
    module_spec("source.js"),
    module_spec("source.ts"),
    module_spec("source.tsx"),
    markup_spec("source.angular"),
    markup_spec("source.html"),
    module_spec("source.svelte"),
    module_spec("source.astro"),
    markup_spec("source.css"),
];

fn build(scope: &str, language: &Language) -> Result<Box<dyn LanguageHandler>> {
    match scope {
        "source.js" => build_web(
            language,
            &format!(
                "{}\n{}",
                include_str!("../queries/web.scm"),
                include_str!("../queries/javascript.scm")
            ),
        ),
        "source.ts" | "source.tsx" => build_web(
            language,
            &format!(
                "{}\n{}",
                include_str!("../queries/web.scm"),
                include_str!("../queries/typescript.scm")
            ),
        ),
        "source.angular" => angular::build(language),
        "source.html" => syntax_only(language, include_str!("../queries/html.scm")),
        "source.svelte" => svelte::build(language),
        "source.astro" => astro::build(language),
        "source.css" => syntax_only(language, include_str!("../queries/css.scm")),
        _ => Err(std::io::Error::other(format!("No web analyzer for scope {scope}")).into()),
    }
}

pub(super) struct Analyzer {
    query: QueryAnalyzer,
    captures: facts::Captures,
}

impl Analyzer {
    fn new(language: &Language, query_source: &str) -> Result<Self> {
        let query = QueryAnalyzer::new(language, query_source)?;
        let captures = facts::Captures::new(&query);
        Ok(Self { query, captures })
    }
}

impl LanguageHandler for Analyzer {
    fn capture(&self, tree: &Tree, source: &[u8], options: CaptureOptions) -> Result<CapturedTree> {
        let mut facts = facts::CaptureFacts::new(tree.root_node().byte_range());
        let query = self
            .query
            .capture_with(tree, source, options.tokens, |_, captures, bytes| {
                facts.record(&self.captures, captures, bytes);
            });
        let semantic = facts.finish(tree.root_node());
        let mut captured = CapturedTree::from(query).with_semantics(semantic);
        angular::inline_templates(tree.root_node(), source, &mut captured);
        Ok(captured)
    }
}

fn build_web(language: &Language, source: &str) -> Result<Box<dyn LanguageHandler>> {
    Ok(Box::new(Analyzer::new(language, source)?))
}
