use super::*;

#[derive(Clone, Debug, Default)]
pub(crate) struct SourceContext {
    pub(crate) path: PathBuf,
    pub(crate) project_root: PathBuf,
    pub(crate) module_root: PathBuf,
    /// Project-unique identity used to prevent unrelated roots colliding.
    pub(crate) module: String,
    /// Gradle's module coordinate relative to project_root (for example `:lib`).
    pub(crate) gradle_module: String,
    pub(crate) source_set: Option<String>,
    pub(crate) isolated_source: bool,
}

/// Project evidence belongs to one resolution snapshot, never to a global cache.
#[derive(Default)]
pub(crate) struct ProjectCache {
    modules: HashMap<PathBuf, Vec<(String, PathBuf)>>,
    scripts: HashMap<PathBuf, build::BuildFacts>,
    settings_roots: HashMap<PathBuf, Option<PathBuf>>,
    build_roots: HashMap<PathBuf, Option<PathBuf>>,
}

impl ProjectCache {
    pub(super) fn modules(&mut self, root: &Path, snapshot: &Snapshot) -> &[(String, PathBuf)] {
        self.modules.entry(root.to_path_buf()).or_insert_with(|| {
            let (source, kind) = ["settings.gradle.kts", "settings.gradle"]
                .iter()
                .find_map(|name| {
                    snapshot
                        .read_text(&root.join(name))
                        .map(|source| (source, build::ScriptKind::for_path(Path::new(name))))
                })
                .unwrap_or_else(|| (String::new(), build::ScriptKind::Kotlin));
            let settings = build::parse(&source, kind).0;
            settings
                .modules
                .into_iter()
                .map(|module| {
                    let directory =
                        settings
                            .directories
                            .get(&module)
                            .cloned()
                            .unwrap_or_else(|| {
                                PathBuf::from(module.trim_start_matches(':').replace(':', "/"))
                            });
                    (
                        module,
                        crate::snapshot::normalize_path(&root.join(directory)),
                    )
                })
                .collect()
        })
    }

    fn manifest_root(
        &mut self,
        path: &Path,
        snapshot: &Snapshot,
        settings: bool,
    ) -> Option<PathBuf> {
        let names: &[&str] = if settings {
            &["settings.gradle.kts", "settings.gradle"]
        } else {
            &["build.gradle.kts", "build.gradle"]
        };
        let map = if settings {
            &mut self.settings_roots
        } else {
            &mut self.build_roots
        };
        let start = path.parent().unwrap_or(path);
        let mut visited = Vec::new();
        let mut found = None;
        for directory in start.ancestors() {
            if let Some(cached) = map.get(directory) {
                found = cached.clone();
                break;
            }
            if names.iter().any(|name| {
                snapshot
                    .read(&directory.join(name))
                    .ok()
                    .flatten()
                    .is_some()
            }) {
                let matched = Some(directory.to_path_buf());
                map.insert(directory.to_path_buf(), matched.clone());
                found = matched;
                break;
            }
            visited.push(directory.to_path_buf());
        }
        for directory in visited {
            map.insert(directory, found.clone());
        }
        found
    }

    pub(super) fn script(&mut self, path: PathBuf, snapshot: &Snapshot) -> &build::BuildFacts {
        self.scripts.entry(path.clone()).or_insert_with(|| {
            snapshot
                .read_text(&path)
                .map_or_else(build::BuildFacts::default, |source| {
                    build::parse(&source, build::ScriptKind::for_path(&path)).1
                })
        })
    }
}

pub(crate) fn source_context(
    path: &Path,
    snapshot: &Snapshot,
    cache: &mut ProjectCache,
) -> SourceContext {
    let absolute = path.to_path_buf();
    let settings_root = cache.manifest_root(path, snapshot, true);
    let source_parts = path
        .components()
        .filter_map(|component| match component {
            Component::Normal(part) => part.to_str().map(str::to_owned),
            _ => None,
        })
        .collect::<Vec<_>>();
    let source_index = source_parts.iter().rposition(|part| part == "src");
    let source_set = source_index
        .filter(|index| *index + 2 < source_parts.len())
        .filter(|index| matches!(source_parts[*index + 2].as_str(), "kotlin" | "java"))
        .map(|index| source_parts[index + 1].clone());
    let inferred_module_root = source_index
        .and_then(|index| {
            path.ancestors()
                .nth(path.components().count().saturating_sub(index + 1))
        })
        .map(Path::to_path_buf);
    let build_root = cache.manifest_root(path, snapshot, false);
    let settings_root = settings_root.or_else(|| build_root.clone());
    let project_root = settings_root
        .clone()
        .or_else(|| inferred_module_root.clone())
        .unwrap_or_else(|| absolute.parent().unwrap_or(&absolute).to_path_buf());
    let module_root = build_root
        .or(inferred_module_root)
        .unwrap_or_else(|| project_root.clone());
    let gradle_module = module_name(
        &project_root,
        &module_root,
        cache.modules(&project_root, snapshot),
    );
    let module = format!("{}{}", project_root.display(), gradle_module);
    SourceContext {
        path: absolute.clone(),
        project_root,
        module_root,
        module,
        gradle_module,
        source_set,
        isolated_source: path.extension().and_then(|extension| extension.to_str()) != Some("kt"),
    }
}

fn module_name(project_root: &Path, module_root: &Path, modules: &[(String, PathBuf)]) -> String {
    let normalized_root = crate::snapshot::normalize_path(module_root);
    if let Some((module, _)) = modules.iter().find(|(_, path)| path == &normalized_root) {
        return module.clone();
    }
    if crate::snapshot::normalize_path(project_root) == normalized_root {
        return ":".to_owned();
    }
    module_root
        .strip_prefix(project_root)
        .ok()
        .map(|relative| {
            relative
                .components()
                .filter_map(|part| part.as_os_str().to_str())
                .collect::<Vec<_>>()
        })
        .filter(|parts| !parts.is_empty())
        .map(|parts| format!(":{}", parts.join(":")))
        .unwrap_or_else(|| ":".to_owned())
}
