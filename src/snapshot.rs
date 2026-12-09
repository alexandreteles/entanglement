//! A run-local file view for configuration read during resolution.
//! Clones retain observed bytes/errors; candidate edits overlay only the after view.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, RwLock};

use crate::Result;

type Contents = std::result::Result<Option<Arc<[u8]>>, String>;

#[derive(Default)]
pub(crate) struct Snapshot {
    pub csharp_root: Option<PathBuf>,
    pub csharp: crate::languages::csharp::project::Project,
    pub compile_commands: Option<PathBuf>,
    pub c_project: crate::languages::c_family::project::Project,
    files: RwLock<BTreeMap<PathBuf, Contents>>,
}

impl Clone for Snapshot {
    fn clone(&self) -> Self {
        Self {
            csharp_root: self.csharp_root.clone(),
            csharp: Default::default(),
            compile_commands: self.compile_commands.clone(),
            c_project: Default::default(),
            files: RwLock::new(self.files.read().expect("snapshot lock").clone()),
        }
    }
}

impl Snapshot {
    /// Discover project files in the current physical or virtual source state.
    pub(crate) fn paths_with_extension(
        &self,
        root: &Path,
        extension: &str,
    ) -> Result<std::collections::BTreeSet<PathBuf>> {
        let matches = |path: &Path| has_extension_ignore_ascii_case(path, extension);
        let mut paths = std::collections::BTreeSet::new();
        for entry in crate::input::discover(root)? {
            let entry = entry?;
            if matches(&entry) {
                paths.insert(entry);
            }
        }
        for (path, contents) in self.files.read().expect("snapshot lock").iter() {
            if path.starts_with(root) && matches(path) {
                if contents.as_ref().is_ok_and(Option::is_some) {
                    paths.insert(path.clone());
                } else {
                    paths.remove(path);
                }
            }
        }
        Ok(paths)
    }

    /// Keep the selected compilation database in both sides of a candidate.
    pub(crate) fn new(database: Option<PathBuf>) -> Self {
        let compile_commands = database.map(|path| {
            if path.is_dir() {
                path.join("compile_commands.json")
            } else {
                path
            }
        });
        Self {
            compile_commands,
            ..Self::default()
        }
    }

    /// Observe each physical file once, including missing and unreadable files.
    pub(crate) fn read(&self, path: &Path) -> Contents {
        let key = crate::input::path_identity(path).map_err(|error| error.to_string())?;
        if let Some(cached) = self.files.read().expect("snapshot lock").get(&key) {
            return cached.clone();
        }
        // Perform filesystem I/O without holding the snapshot map lock.
        let loaded = read(&key);
        self.files
            .write()
            .expect("snapshot lock")
            .entry(key)
            .or_insert(loaded)
            .clone()
    }

    /// Read a UTF-8 text file from the current snapshot, returning `None` when absent or invalid.
    pub(crate) fn read_text(&self, path: &Path) -> Option<String> {
        let bytes = self.read(path).ok().flatten()?;
        String::from_utf8(bytes.to_vec()).ok()
    }

    /// Find the nearest ancestor directory containing `file_name` in the current snapshot.
    pub(crate) fn nearest_ancestor(&self, directory: &Path, file_name: &str) -> Option<PathBuf> {
        directory
            .ancestors()
            .map(|ancestor| ancestor.join(file_name))
            .find(|path| self.read(path).ok().flatten().is_some())
    }

    /// Apply and retain every virtual file, including unsupported source languages.
    pub(crate) fn apply_patch(
        &self,
        source: &[u8],
        patch: &crate::input::FilePatch<'_>,
        old: Option<&Path>,
        new: Option<&Path>,
    ) -> Result<crate::input::AppliedPatch> {
        let applied = crate::input::apply_patch(source, patch)?;
        self.stage(old, new, &applied.source)?;
        Ok(applied)
    }

    fn stage(&self, old: Option<&Path>, new: Option<&Path>, source: &[u8]) -> Result<()> {
        if let Some(path) = old {
            self.put(path, None)?;
        }
        if let Some(path) = new {
            self.put(path, Some(Arc::from(source)))?;
        }
        Ok(())
    }

    fn put(&self, path: &Path, contents: Option<Arc<[u8]>>) -> Result<()> {
        let key = crate::input::path_identity(path)?;
        self.files
            .write()
            .expect("snapshot lock")
            .insert(key, Ok(contents));
        Ok(())
    }
}

/// Check whether a path extension matches `expected`, ignoring ASCII case.
pub(crate) fn has_extension_ignore_ascii_case(path: &Path, expected: &str) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .is_some_and(|value| value.eq_ignore_ascii_case(expected))
}

/// Normalize lexical `.` and `..` components without accessing the filesystem.
pub(crate) fn normalize_path(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir if normalized.file_name().is_some() => {
                normalized.pop();
            }
            Component::ParentDir if normalized.has_root() => {}
            other => normalized.push(other.as_os_str()),
        }
    }
    normalized
}

fn read(path: &Path) -> Contents {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes.into())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

#[cfg(test)]
#[path = "../tests/unit/snapshot.rs"]
mod tests;
