use std::fmt::Write;

use crate::metrics::selection::{Metric, Selection};
use crate::model::{AnalysisResult, FileAnalysis, FunctionDelta};

use super::{
    metric_value, write_contributions, write_halstead, write_halstead_delta, write_maintainability,
    write_maintainability_bands, write_maintainability_delta, write_unsupported_injections,
};

/// Stream file metrics or patch changes as readable terminal text to `writer`.
pub fn write(
    writer: &mut impl std::io::Write,
    result: &AnalysisResult,
    selection: Selection,
) -> std::io::Result<()> {
    let mut buffer = String::new();
    let mut wrote_any = false;
    if let Some(patch) = &result.patch {
        if selection.includes(Metric::Mi) {
            write_maintainability_bands(&mut buffer, &result.maintainability_index_bands);
            flush_buffer(writer, &mut buffer, &mut wrote_any)?;
        }
        for file in &patch.files {
            if wrote_any {
                buffer.push('\n');
            }
            write_patch_file(&mut buffer, file, selection);
            flush_buffer(writer, &mut buffer, &mut wrote_any)?;
        }
    } else {
        if !result.files.is_empty() && selection.includes(Metric::Mi) {
            write_maintainability_bands(&mut buffer, &result.maintainability_index_bands);
            flush_buffer(writer, &mut buffer, &mut wrote_any)?;
        }
        for file in &result.files {
            if wrote_any {
                buffer.push('\n');
            }
            write_file(&mut buffer, file, selection);
            flush_buffer(writer, &mut buffer, &mut wrote_any)?;
        }
    }
    if let Some(structure) = &result.structure {
        crate::ui::structural::write(&mut buffer, structure);
        writer.write_all(buffer.as_bytes())?;
        buffer.clear();
    }
    writer.write_all(b"\n")?;
    writer.flush()
}

fn flush_buffer(
    writer: &mut impl std::io::Write,
    buffer: &mut String,
    wrote_any: &mut bool,
) -> std::io::Result<()> {
    if !buffer.is_empty() {
        writer.write_all(buffer.as_bytes())?;
        buffer.clear();
        *wrote_any = true;
    }
    Ok(())
}

fn write_patch_file(
    output: &mut String,
    file: &crate::model::FilePatchAnalysis,
    selection: Selection,
) {
    let _ = writeln!(output, "{}", file.path);

    if file.before.is_none() && file.after.is_none() {
        let _ = writeln!(output, "No registered grammar for this file.");
        return;
    }
    let _ = writeln!(
        output,
        "File NLOC: {} → {}",
        metric_value(file.before.as_ref().map(|before| before.nloc)),
        metric_value(file.after.as_ref().map(|after| after.nloc))
    );
    if selection.includes(Metric::Mi) {
        write_maintainability_delta(
            output,
            "File maintainability index",
            &file.maintainability_index,
        );
    }
    if selection.includes(Metric::Halstead) {
        write_halstead_delta(output, "File Halstead", &file.halstead);
    }
    for function in &file.functions {
        write_patch_function(output, function, selection);
    }
}

fn write_file(output: &mut String, file: &FileAnalysis, selection: Selection) {
    let name_width = file
        .functions
        .iter()
        .map(|function| function.name.len())
        .max()
        .unwrap_or(8)
        .max(8);
    let _ = writeln!(output, "{}", file.path);
    if let Some(reason) = file.language_selection {
        let language = if file.language == "cpp" { "C++" } else { "C" };
        let _ = writeln!(output, "{language} header ({})", reason.replace('_', " "));
    }
    let _ = write!(output, "{:<name_width$}  {:>5}", "Function", "NLOC");
    if selection.includes(Metric::Cc) {
        let _ = write!(output, "  {:>4}", "CC");
    }
    if selection.includes(Metric::Cogc) {
        let _ = write!(output, "  {:>4}", "CogC");
    }
    if selection.includes(Metric::Density) {
        let _ = write!(output, "  {:>11}", "CC density");
    }
    output.push('\n');

    for function in &file.functions {
        let _ = write!(
            output,
            "{:<name_width$}  {:>5}",
            function.name, function.nloc
        );
        if selection.includes(Metric::Cc) {
            let _ = write!(output, "  {:>4}", function.cyclomatic_complexity);
        }
        if selection.includes(Metric::Cogc) {
            let _ = write!(output, "  {:>4}", function.cognitive_complexity);
        }
        if selection.includes(Metric::Density) {
            let _ = write!(output, "  {:>11.3}", function.cyclomatic_density);
        }
        output.push('\n');
    }
    let _ = writeln!(output, "File NLOC: {}", file.nloc);
    if selection.includes(Metric::Mi) {
        write_maintainability(
            output,
            "File maintainability index",
            file.maintainability_index.as_ref(),
        );
    }
    if selection.includes(Metric::Halstead) {
        write_halstead(output, "File Halstead", &file.halstead);
    }
    for function in &file.functions {
        if selection.includes(Metric::Mi) {
            write_maintainability(
                output,
                &format!("Maintainability index for {}", function.name),
                function.maintainability_index.as_ref(),
            );
        }
        if selection.includes(Metric::Halstead) {
            write_halstead(
                output,
                &format!("Halstead for {}", function.name),
                &function.halstead,
            );
        }
    }
    write_unsupported_injections(output, file);
}

fn write_patch_function(output: &mut String, function: &FunctionDelta, selection: Selection) {
    let _ = write!(
        output,
        "\n{}\n  NLOC    {} → {} ({:+})",
        function.name, function.nloc.before, function.nloc.after, function.nloc.delta
    );
    if selection.includes(Metric::Cc) {
        let delta = &function.cyclomatic_complexity;
        let _ = write!(
            output,
            "\n  CC      {} → {} ({:+})",
            delta.before, delta.after, delta.delta
        );
    }
    if selection.includes(Metric::Density) {
        let delta = &function.cyclomatic_density;
        let _ = write!(
            output,
            "\n  density {:.3} → {:.3} ({:+.3})",
            delta.before, delta.after, delta.delta
        );
    }
    output.push('\n');
    if selection.includes(Metric::Cc) {
        write_contributions(
            output,
            "Complexity changes",
            &function.added_contributions,
            &function.removed_contributions,
        );
    }
    if selection.includes(Metric::Cogc) {
        let _ = writeln!(
            output,
            "  Cognitive complexity {} → {} ({:+})",
            function.cognitive_complexity.before,
            function.cognitive_complexity.after,
            function.cognitive_complexity.delta,
        );
        write_contributions(
            output,
            "Cognitive complexity changes",
            &function.added_cognitive_contributions,
            &function.removed_cognitive_contributions,
        );
    }
    if selection.includes(Metric::Mi) {
        write_maintainability_delta(
            output,
            "Maintainability index",
            &function.maintainability_index,
        );
    }
    if selection.includes(Metric::Halstead) {
        write_halstead_delta(output, "Halstead", &function.halstead);
    }
}
