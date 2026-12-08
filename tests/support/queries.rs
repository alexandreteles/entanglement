use serde_json::Value;

/// Return the effective structural declaration whose unit ends with `:name`.
pub fn declaration<'a>(report: &'a Value, name: &str) -> &'a Value {
    let suffix = format!(":{name}");
    report["structure"]["effective"]
        .as_array()
        .expect("effective declarations")
        .iter()
        .find(|item| {
            item["unit"]
                .as_str()
                .is_some_and(|unit| unit.ends_with(&suffix))
        })
        .unwrap_or_else(|| panic!("missing effective declaration {name}"))
}

/// Return the first function with the specified name across all file reports.
pub fn report_function<'a>(report: &'a Value, name: &str) -> &'a Value {
    report["files"]
        .as_array()
        .expect("file reports")
        .iter()
        .flat_map(|file| file["functions"].as_array().into_iter().flatten())
        .find(|function| function["name"] == name)
        .unwrap_or_else(|| panic!("missing function {name}"))
}

/// Return the patch file report whose path ends with the specified suffix.
pub fn patch_file<'a>(report: &'a Value, suffix: &str) -> &'a Value {
    report["patch"]["files"]
        .as_array()
        .expect("patch file reports")
        .iter()
        .find(|entry| {
            entry["path"]
                .as_str()
                .is_some_and(|path| path.ends_with(suffix))
        })
        .unwrap_or_else(|| panic!("missing patch report for {suffix}"))
}

/// Count injection entries matching the language label and analysis state.
pub fn injection_count(file: &Value, language: &str, analyzed: bool) -> usize {
    file["injections"]
        .as_array()
        .expect("injection reports")
        .iter()
        .filter(|item| item["language"] == language && item["analyzed"] == analyzed)
        .count()
}

/// Return true if any Halstead operand contains the specified substring.
pub fn has_operand_containing(halstead: &Value, spelling: &str) -> bool {
    halstead["operands"].as_array().is_some_and(|items| {
        items.iter().any(|item| {
            item["text"]
                .as_str()
                .is_some_and(|text| text.contains(spelling))
        })
    })
}

/// Return the reference starting at the nth occurrence of `needle` in `source`.
pub fn reference_at<'a>(
    file: &'a Value,
    source: &str,
    needle: &str,
    occurrence: usize,
) -> &'a Value {
    let start = source
        .match_indices(needle)
        .nth(occurrence)
        .unwrap_or_else(|| panic!("missing {occurrence} occurrence of {needle:?}"))
        .0;
    file["resolution"]
        .as_array()
        .expect("reference analysis")
        .iter()
        .find(|item| item["start_byte"] == start)
        .unwrap_or_else(|| panic!("missing reference at {start} for {needle:?}"))
}

/// Assert that a resolution object targets one exact symbol by file suffix and name.
pub fn assert_exact_target(resolution: &Value, suffix: &str, name: &str) {
    assert_eq!(resolution["status"], "exact", "{resolution:#}");
    assert_eq!(resolution["symbols"]["name"], name, "{resolution:#}");
    assert!(
        resolution["symbols"]["file"]
            .as_str()
            .is_some_and(|path| path.ends_with(suffix)),
        "{resolution:#}"
    );
}
