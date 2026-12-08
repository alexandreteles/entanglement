use std::fs;
use std::path::Path;

use tempfile::TempDir;

use super::Registry;

#[test]
fn selects_registered_file_extensions_and_longest_suffix() {
    let registry = Registry::shared().unwrap();
    for (file_name, expected_scope, expected_name) in [
        ("main.rs", "source.rust", "rust"),
        ("App.kt", "source.kotlin", "kotlin"),
        ("build.gradle.kts", "source.kotlin", "kotlin"),
        ("app.component.html", "source.angular", "angular"),
        ("index.html", "source.html", "html"),
        ("header.h", "source.c", "c"),
        ("header.H", "source.cpp", "cpp"),
        ("snippet.inc", "source.c", "c"),
        ("source.c", "source.c", "c"),
        ("source.C", "source.cpp", "cpp"),
        ("Program.cs", "source.cs", "c-sharp"),
        ("script.csx", "source.cs", "c-sharp"),
        ("Page.razor", "source.razor", "razor"),
        ("View.cshtml", "source.razor", "razor"),
        ("index.php", "source.php", "php"),
        ("template.phtml", "source.php", "php"),
        ("main.py", "source.python", "python"),
        ("stub.pyi", "source.python", "python"),
        ("main.go", "source.go", "go"),
        ("mod.ts", "source.ts", "typescript"),
        ("view.tsx", "source.tsx", "tsx"),
        ("app.jsx", "source.js", "javascript"),
        ("page.astro", "source.astro", "astro"),
        ("card.svelte", "source.svelte", "svelte"),
        ("site.css", "source.css", "css"),
    ] {
        let selected = registry
            .select_file(Path::new(file_name))
            .unwrap()
            .unwrap_or_else(|| panic!("expected match for {file_name}"));
        assert_eq!(selected.id, expected_scope, "scope for {file_name}");
        assert_eq!(selected.name, expected_name, "name for {file_name}");
    }
    assert!(
        registry
            .select_file(Path::new("README.md"))
            .unwrap()
            .is_none()
    );
}

#[test]
fn selects_injection_names_matching_grammar_rules() {
    let registry = Registry::shared().unwrap();
    for (label, expected_scope) in [
        ("rust", "source.rust"),
        ("rust,no_run", "source.rust"),
        ("c#", "source.cs"),
        ("csharp", "source.cs"),
        ("c++", "source.cpp"),
        ("cpp", "source.cpp"),
        ("c", "source.c"),
        ("h", "source.c"),
        ("kt", "source.kotlin"),
        ("kotlin", "source.kotlin"),
        ("ts", "source.ts"),
        ("typescript", "source.ts"),
        ("tsx", "source.tsx"),
        ("js", "source.js"),
        ("javascript", "source.js"),
        ("python", "source.python"),
        ("php", "source.php"),
        ("go", "source.go"),
        ("razor", "source.razor"),
        ("html", "source.html"),
        ("css", "source.css"),
        ("astro", "source.astro"),
        ("svelte", "source.svelte"),
        ("angular", "source.angular"),
    ] {
        let selected = registry
            .select_injection(label)
            .unwrap()
            .unwrap_or_else(|| panic!("expected injection match for {label}"));
        assert_eq!(selected.id, expected_scope, "injection for {label}");
    }
    assert!(registry.select_injection("unknown").unwrap().is_none());
    assert!(registry.select_injection("python3").unwrap().is_none());
}

#[test]
fn selects_python_files_from_shebang_lines_and_ignores_invalid_utf8() {
    let registry = Registry::shared().unwrap();
    let directory = TempDir::new().unwrap();

    for (index, line) in [
        "#!/usr/bin/python",
        "#!/usr/bin/python3",
        "#!/usr/bin/python3.14",
        "#!/usr/bin/env python3",
        "#!/usr/bin/env -S python3.14 -u",
        "#! /usr/bin/env\tpython",
    ]
    .into_iter()
    .enumerate()
    {
        let path = directory.path().join(format!("script_{index}"));
        fs::write(&path, format!("{line}\nprint(1)\n")).unwrap();
        let selected = registry.select_file(&path).unwrap();
        assert_eq!(
            selected.as_ref().map(|choice| choice.id.as_str()),
            Some("source.python"),
            "shebang: {line}"
        );
    }

    for (index, content) in [
        b"#!/usr/bin/python2\n".as_slice(),
        b"#!/usr/bin/python3.\n".as_slice(),
        b"#!/bin/sh\n".as_slice(),
        b"\xff\xfe\x00\x01".as_slice(),
    ]
    .into_iter()
    .enumerate()
    {
        let path = directory.path().join(format!("other_{index}"));
        fs::write(&path, content).unwrap();
        assert!(
            registry.select_file(&path).unwrap().is_none(),
            "unexpected match for other_{index}"
        );
    }
}
