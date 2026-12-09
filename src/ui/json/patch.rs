use serde::ser::SerializeMap;
use serde::{Serialize, Serializer};

use crate::metrics::selection::{Metric, Selection};
use crate::model::{FilePatchAnalysis, FunctionDelta, PatchAnalysis};

use super::{FilteredFile, FilteredSlice};

pub(super) struct FilteredPatch<'a> {
    pub(super) patch: &'a PatchAnalysis,
    pub(super) selection: Selection,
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
