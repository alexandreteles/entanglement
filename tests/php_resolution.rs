mod support;
use support::{assert_exact_target, file, function, recursive, write};

use serde_json::Value;

fn reference<'a>(file: &'a Value, source: &str, needle: &str) -> &'a Value {
    let start = source
        .rfind(needle)
        .unwrap_or_else(|| panic!("Missing source {needle}"));
    &file["resolution"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["start_byte"] == start)
        .unwrap_or_else(|| {
            panic!(
                "Missing reference {needle} at {start}: {}",
                file["resolution"]
            )
        })["resolution"]
}

fn exact(file: &Value, source: &str, needle: &str, suffix: &str, name: &str) {
    assert_exact_target(reference(file, source, needle), suffix, name);
}

#[path = "php_resolution/autoload.rs"]
mod autoload;
#[path = "php_resolution/dispatch.rs"]
mod dispatch;
#[path = "php_resolution/imports.rs"]
mod imports;
