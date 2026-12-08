use tree_sitter::Language;

pub(super) struct GrammarEntry {
    pub(super) scope: &'static str,
    pub(super) name: &'static str,
    pub(super) file_types: &'static [&'static str],
    pub(super) injection_names: &'static [&'static str],
    pub(super) language: fn() -> Language,
}

const fn grammar(
    scope: &'static str,
    name: &'static str,
    file_types: &'static [&'static str],
    injection_names: &'static [&'static str],
    language: fn() -> Language,
) -> GrammarEntry {
    GrammarEntry {
        scope,
        name,
        file_types,
        injection_names,
        language,
    }
}

const CPP_FILE_TYPES: &[&str] = &[
    "cc", "cpp", "cxx", "c++", "C", "hh", "hpp", "hxx", "h++", "H", "ipp", "tpp", "tcc", "inl",
    "cppm", "ccm", "cxxm", "c++m", "ixx",
];

pub(super) const GRAMMARS: &[GrammarEntry] = &[
    grammar(
        "source.angular",
        "angular",
        &["component.html"],
        &["angular"],
        tree_sitter_angular::language,
    ),
    grammar("source.astro", "astro", &["astro"], &["astro"], || {
        tree_sitter_astro::LANGUAGE.into()
    }),
    grammar("source.c", "c", &["c", "h", "inc"], &["c", "h"], || {
        tree_sitter_c::LANGUAGE.into()
    }),
    grammar(
        "source.cs",
        "c-sharp",
        &["cs", "csx"],
        &["cs", "csharp", "c-sharp", "c#"],
        || tree_sitter_c_sharp::LANGUAGE.into(),
    ),
    grammar(
        "source.cpp",
        "cpp",
        CPP_FILE_TYPES,
        &["cc", "cpp", "c++"],
        || tree_sitter_cpp::LANGUAGE.into(),
    ),
    grammar("source.css", "css", &["css"], &["css"], || {
        tree_sitter_css::LANGUAGE.into()
    }),
    grammar("source.go", "go", &["go"], &["go"], || {
        tree_sitter_go::LANGUAGE.into()
    }),
    grammar("source.html", "html", &["html"], &["html"], || {
        tree_sitter_html::LANGUAGE.into()
    }),
    grammar("source.svelte", "svelte", &["svelte"], &["svelte"], || {
        tree_sitter_htmlx_svelte::LANGUAGE.into()
    }),
    grammar(
        "source.js",
        "javascript",
        &["js", "mjs", "cjs", "jsx"],
        &["js", "javascript"],
        || tree_sitter_javascript::LANGUAGE.into(),
    ),
    grammar(
        "source.kotlin",
        "kotlin",
        &["kt", "kts"],
        &["kotlin", "kt"],
        || tree_sitter_kotlin::LANGUAGE.into(),
    ),
    grammar("source.php", "php", &["php", "phtml"], &["php"], || {
        tree_sitter_php::LANGUAGE_PHP.into()
    }),
    grammar(
        "source.python",
        "python",
        &["py", "pyi"],
        &["python"],
        || tree_sitter_python::LANGUAGE.into(),
    ),
    grammar(
        "source.razor",
        "razor",
        &["cshtml", "razor"],
        &["razor"],
        || tree_sitter_razor_modern::LANGUAGE.into(),
    ),
    grammar("source.rust", "rust", &["rs"], &["rust"], || {
        tree_sitter_rust::LANGUAGE.into()
    }),
    grammar(
        "source.ts",
        "typescript",
        &["ts", "mts", "cts"],
        &["ts", "typescript"],
        || tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
    ),
    grammar("source.tsx", "tsx", &["tsx"], &["tsx"], || {
        tree_sitter_typescript::LANGUAGE_TSX.into()
    }),
];
