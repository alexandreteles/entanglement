//! Render analysis results as JSON.

use crate::metrics::selection::{Metric, Selection};
use crate::model::AnalysisResult;
use serde::Serialize;
use serde_json::Value;

/// Serialize an analysis result as pretty JSON.
///
/// The output contains the same file and patch data as the analysis result.
/// It returns a serialization error if the result cannot be encoded.
pub fn render(result: &AnalysisResult, selection: Selection) -> crate::Result<String> {
    if selection.includes(Metric::All) {
        return Ok(serde_json::to_string_pretty(result)?);
    }
    let mut value = serde_json::to_value(MetricReport {
        files: &result.files,
        maintainability_index_bands: &result.maintainability_index_bands,
        patch: result.patch.as_ref(),
    })?;
    project(&mut value, selection);
    Ok(serde_json::to_string_pretty(&SelectedReport {
        metrics: value,
        structure: result.structure.as_ref(),
    })?)
}

/// Remove unselected fields only from report objects, leaving metric payloads intact.
fn project(result: &mut Value, selection: Selection) {
    match result {
        Value::Array(items) => items.iter_mut().for_each(|item| project(item, selection)),
        Value::Object(object) => {
            object.retain(|field, _| {
                let metric = match field.as_str() {
                    "halstead" => Metric::Halstead,
                    "maintainability_index" | "maintainability_index_bands" => Metric::Mi,
                    "cyclomatic_density" => Metric::Density,
                    "cyclomatic_complexity"
                    | "contributions"
                    | "added_contributions"
                    | "removed_contributions" => Metric::Cc,
                    "cognitive_complexity"
                    | "cognitive_contributions"
                    | "added_cognitive_contributions"
                    | "removed_cognitive_contributions" => Metric::Cogc,
                    _ => return true,
                };
                selection.includes(metric)
            });
            for field in ["files", "functions", "before", "after", "patch"] {
                if let Some(value) = object.get_mut(field) {
                    project(value, selection);
                }
            }
        }
        _ => {}
    }
}

#[derive(Serialize)]
struct MetricReport<'a> {
    files: &'a [crate::model::FileAnalysis],
    maintainability_index_bands: &'a [crate::metrics::maintainability::MaintainabilityBand; 3],
    #[serde(skip_serializing_if = "Option::is_none")]
    patch: Option<&'a crate::model::PatchAnalysis>,
}

#[derive(Serialize)]
struct SelectedReport<'a> {
    #[serde(flatten)]
    metrics: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    structure: Option<&'a crate::structure::StructuralReport>,
}
