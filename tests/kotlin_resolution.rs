mod support;
use support::{
    assert_exact_target, file, function, recursive, reference_at as ref_at, report, write,
};

use std::path::Path;
use std::process::Output;

use serde_json::Value;

fn run(root: &Path, mode: &str, diff: Option<&Path>) -> Output {
    support::run(mode, root, diff, Some("cogc"))
}

fn exact_target(reference: &Value, suffix: &str, name: &str) {
    assert_exact_target(&reference["resolution"], suffix, name);
}

#[path = "kotlin_resolution/advanced.rs"]
mod advanced;
#[path = "kotlin_resolution/build_edges.rs"]
mod build_edges;
#[path = "kotlin_resolution/recursion.rs"]
mod recursion;
#[path = "kotlin_resolution/scopes.rs"]
mod scopes;
#[path = "kotlin_resolution/source_sets.rs"]
mod source_sets;
