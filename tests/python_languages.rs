mod support;
use support::{
    file, function, has_operand_containing as named_operand, injection_count, recursive, report,
    run_with_tokens as run, write,
};

use serde_json::Value;

fn operand_count(halstead: &Value, spelling: &str) -> usize {
    halstead["operands"].as_array().map_or(0, |items| {
        items.iter().filter(|item| item["text"] == spelling).count()
    })
}

#[path = "python_languages/commands.rs"]
mod commands;
#[path = "python_languages/embedded.rs"]
mod embedded;
#[path = "python_languages/native.rs"]
mod native;
