#![doc = include_str!("../README.md")]
//!
//! # Code organization
//!
//! - [`cli`] defines commands, arguments, and options.
//! - [`commands`] runs the selected command.
//! - [`input`] finds source files and applies patches in memory.
//! - [`analysis`] parses source files and calculates metrics.
//! - [`languages`] supplies language rules and syntax analysis.
//! - [`metrics`] calculates code size, complexity, and maintainability.
//! - [`graph`] builds program graphs from source facts.
//! - [`resolver`] resolves source references.
//! - [`snapshot`] stores file contents for one analysis run.
//! - [`structure`] analyzes source dependencies and declaration changes.
//! - [`model`] defines report data types.
//! - [`report_delta`] compares metrics before and after a change.
//! - [`ui`] formats reports as text or JSON.

mod analysis;
mod cli;
mod commands;
mod graph;
mod input;
mod languages;
mod metrics;
mod model;
mod report_delta;
mod resolver;
mod snapshot;
mod structure;
mod ui;

use metrics::selection::Selection;

type Error = Box<dyn std::error::Error + Send + Sync>;
type Result<T> = std::result::Result<T, Error>;

/// Run the selected command and write its report to standard output.
///
/// Report input, parse, and output errors on standard error with a failed exit.
fn main() -> std::process::ExitCode {
    use clap::Parser;
    use std::io::BufWriter;
    let arguments = cli::Cli::parse();
    let selection = Selection::new(&arguments.metrics).with_halstead_tokens(
        arguments.halstead_tokens && arguments.format == cli::OutputFormat::Json,
    );
    let outcome = commands::run(arguments.command, selection, arguments.compile_commands).and_then(
        |result| {
            let mut writer = BufWriter::with_capacity(64 * 1024, std::io::stdout().lock());
            match arguments.format {
                cli::OutputFormat::Human => {
                    ui::human::write(&mut writer, &result, selection)?;
                    Ok(())
                }
                cli::OutputFormat::Json => ui::json::write(&mut writer, &result, selection),
            }
        },
    );
    match outcome {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) if is_broken_pipe(error.as_ref()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Error: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn is_broken_pipe(error: &(dyn std::error::Error + 'static)) -> bool {
    if let Some(io_error) = error.downcast_ref::<std::io::Error>() {
        return io_error.kind() == std::io::ErrorKind::BrokenPipe;
    }
    if let Some(json_error) = error.downcast_ref::<serde_json::Error>() {
        return json_error.io_error_kind() == Some(std::io::ErrorKind::BrokenPipe);
    }
    false
}
