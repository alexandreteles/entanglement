//! Stream analysis results as pretty JSON without materializing an intermediate DOM.

use std::io::Write;

use serde::ser::{SerializeMap, SerializeSeq};
use serde::{Serialize, Serializer};

use crate::metrics::halstead::HalsteadMetrics;
use crate::metrics::selection::{Metric, Selection};
use crate::model::{
    AnalysisResult, FileAnalysis, FilePatchAnalysis, FunctionAnalysis, FunctionDelta, PatchAnalysis,
};

/// Stream an analysis result as pretty JSON to `writer`.
pub fn write(
    mut writer: impl Write,
    result: &AnalysisResult,
    selection: Selection,
) -> crate::Result<()> {
    let payload = FilteredResult { result, selection };
    serde_json::to_writer_pretty(&mut writer, &payload)?;
    writer.write_all(b"\n")?;
    writer.flush()?;
    Ok(())
}

struct FilteredSlice<'a, T, F> {
    items: &'a [T],
    wrap: F,
}

impl<'a, T, W, F> Serialize for FilteredSlice<'a, T, F>
where
    W: Serialize,
    F: Fn(&'a T) -> W,
{
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(Some(self.items.len()))?;
        for item in self.items {
            seq.serialize_element(&(self.wrap)(item))?;
        }
        seq.end()
    }
}

struct FilteredResult<'a> {
    result: &'a AnalysisResult,
    selection: Selection,
}

impl Serialize for FilteredResult<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let selection = self.selection;
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry(
            "files",
            &FilteredSlice {
                items: &self.result.files,
                wrap: |file| FilteredFile { file, selection },
            },
        )?;
        if selection.includes(Metric::Mi) {
            map.serialize_entry(
                "maintainability_index_bands",
                &self.result.maintainability_index_bands,
            )?;
        }
        if let Some(patch) = &self.result.patch {
            map.serialize_entry("patch", &FilteredPatch { patch, selection })?;
        }
        if let Some(structure) = &self.result.structure {
            map.serialize_entry("structure", structure)?;
        }
        map.end()
    }
}

struct FilteredFile<'a> {
    file: &'a FileAnalysis,
    selection: Selection,
}

impl Serialize for FilteredFile<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let selection = self.selection;
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("path", &self.file.path)?;
        map.serialize_entry("hash", &self.file.hash)?;
        map.serialize_entry("language", &self.file.language)?;
        if let Some(reason) = self.file.language_selection {
            map.serialize_entry("language_selection", reason)?;
        }
        map.serialize_entry("nloc", &self.file.nloc)?;
        if selection.includes(Metric::Halstead) {
            map.serialize_entry(
                "halstead",
                &FilteredHalstead {
                    metrics: &self.file.halstead,
                    include_tokens: selection.includes_halstead_tokens(),
                },
            )?;
        }
        if selection.includes(Metric::Mi) {
            map.serialize_entry("maintainability_index", &self.file.maintainability_index)?;
        }
        map.serialize_entry(
            "functions",
            &FilteredSlice {
                items: &self.file.functions,
                wrap: |function| FilteredFunction {
                    function,
                    selection,
                },
            },
        )?;
        map.serialize_entry("injections", &self.file.injections)?;
        if selection.needs_resolution() {
            map.serialize_entry("resolution", &self.file.resolution)?;
        }
        map.end()
    }
}

struct FilteredFunction<'a> {
    function: &'a FunctionAnalysis,
    selection: Selection,
}

impl Serialize for FilteredFunction<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let selection = self.selection;
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("name", &self.function.name)?;
        map.serialize_entry("start_byte", &self.function.start_byte)?;
        map.serialize_entry("end_byte", &self.function.end_byte)?;
        map.serialize_entry("nloc", &self.function.nloc)?;
        if selection.includes(Metric::Halstead) {
            map.serialize_entry(
                "halstead",
                &FilteredHalstead {
                    metrics: &self.function.halstead,
                    include_tokens: selection.includes_halstead_tokens(),
                },
            )?;
        }
        if selection.includes(Metric::Mi) {
            map.serialize_entry(
                "maintainability_index",
                &self.function.maintainability_index,
            )?;
        }
        if selection.includes(Metric::Cc) {
            map.serialize_entry(
                "cyclomatic_complexity",
                &self.function.cyclomatic_complexity,
            )?;
        }
        if selection.includes(Metric::Density) {
            map.serialize_entry("cyclomatic_density", &self.function.cyclomatic_density)?;
        }
        if selection.includes(Metric::Cc) {
            map.serialize_entry("contributions", &self.function.contributions)?;
        }
        if selection.includes(Metric::Cogc) {
            map.serialize_entry("cognitive_complexity", &self.function.cognitive_complexity)?;
            map.serialize_entry(
                "cognitive_contributions",
                &self.function.cognitive_contributions,
            )?;
        }
        map.end()
    }
}

struct FilteredPatch<'a> {
    patch: &'a PatchAnalysis,
    selection: Selection,
}

impl Serialize for FilteredPatch<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let selection = self.selection;
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry(
            "files",
            &FilteredSlice {
                items: &self.patch.files,
                wrap: |file| FilteredFilePatch { file, selection },
            },
        )?;
        map.end()
    }
}

struct FilteredFilePatch<'a> {
    file: &'a FilePatchAnalysis,
    selection: Selection,
}

impl Serialize for FilteredFilePatch<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let selection = self.selection;
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("path", &self.file.path)?;
        map.serialize_entry(
            "before",
            &self
                .file
                .before
                .as_ref()
                .map(|file| FilteredFile { file, selection }),
        )?;
        map.serialize_entry(
            "after",
            &self
                .file
                .after
                .as_ref()
                .map(|file| FilteredFile { file, selection }),
        )?;
        if selection.includes(Metric::Halstead) {
            map.serialize_entry("halstead", &self.file.halstead)?;
        }
        if selection.includes(Metric::Mi) {
            map.serialize_entry("maintainability_index", &self.file.maintainability_index)?;
        }
        map.serialize_entry(
            "functions",
            &FilteredSlice {
                items: &self.file.functions,
                wrap: |function| FilteredFunctionDelta {
                    function,
                    selection,
                },
            },
        )?;
        map.end()
    }
}

struct FilteredFunctionDelta<'a> {
    function: &'a FunctionDelta,
    selection: Selection,
}

impl Serialize for FilteredFunctionDelta<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let selection = self.selection;
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("name", &self.function.name)?;
        map.serialize_entry("before_range", &self.function.before_range)?;
        map.serialize_entry("after_range", &self.function.after_range)?;
        map.serialize_entry("nloc", &self.function.nloc)?;
        if selection.includes(Metric::Cc) {
            map.serialize_entry(
                "cyclomatic_complexity",
                &self.function.cyclomatic_complexity,
            )?;
        }
        if selection.includes(Metric::Density) {
            map.serialize_entry("cyclomatic_density", &self.function.cyclomatic_density)?;
        }
        if selection.includes(Metric::Cogc) {
            map.serialize_entry("cognitive_complexity", &self.function.cognitive_complexity)?;
        }
        if selection.includes(Metric::Halstead) {
            map.serialize_entry("halstead", &self.function.halstead)?;
        }
        if selection.includes(Metric::Mi) {
            map.serialize_entry(
                "maintainability_index",
                &self.function.maintainability_index,
            )?;
        }
        if selection.includes(Metric::Cc) {
            map.serialize_entry("added_contributions", &self.function.added_contributions)?;
            map.serialize_entry(
                "removed_contributions",
                &self.function.removed_contributions,
            )?;
        }
        if selection.includes(Metric::Cogc) {
            map.serialize_entry(
                "added_cognitive_contributions",
                &self.function.added_cognitive_contributions,
            )?;
            map.serialize_entry(
                "removed_cognitive_contributions",
                &self.function.removed_cognitive_contributions,
            )?;
        }
        map.end()
    }
}

struct FilteredHalstead<'a> {
    metrics: &'a HalsteadMetrics,
    include_tokens: bool,
}

impl Serialize for FilteredHalstead<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("distinct_operators", &self.metrics.distinct_operators)?;
        map.serialize_entry("distinct_operands", &self.metrics.distinct_operands)?;
        map.serialize_entry("total_operators", &self.metrics.total_operators)?;
        map.serialize_entry("total_operands", &self.metrics.total_operands)?;
        map.serialize_entry("vocabulary", &self.metrics.vocabulary)?;
        map.serialize_entry("length", &self.metrics.length)?;
        map.serialize_entry("estimated_length", &self.metrics.estimated_length)?;
        map.serialize_entry("volume", &self.metrics.volume)?;
        map.serialize_entry("difficulty", &self.metrics.difficulty)?;
        map.serialize_entry("effort", &self.metrics.effort)?;
        map.serialize_entry("time", &self.metrics.time)?;
        map.serialize_entry("program_level", &self.metrics.program_level)?;
        map.serialize_entry("estimated_bugs", &self.metrics.estimated_bugs)?;
        if self.include_tokens {
            map.serialize_entry("operators", &self.metrics.operators)?;
            map.serialize_entry("operands", &self.metrics.operands)?;
        }
        map.end()
    }
}
