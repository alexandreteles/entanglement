use std::fs::File;
use std::io::{BufRead, BufReader, ErrorKind};
use std::path::{Path, PathBuf};

use tree_sitter::Tree;

use super::Registry;
use crate::Result;
use crate::languages::{CapturedTree, LanguageChoice};

impl Registry {
    /// Select a registered language from grammar metadata for a file path.
    pub(crate) fn select_file(&self, path: &Path) -> Result<Option<LanguageChoice>> {
        if let Some(scope) = self.scope_for_file_name(path) {
            return Ok(self.choice_for_scope(scope));
        }
        if path.is_file() && has_python_shebang(path)? {
            return Ok(self.choice_for_scope("source.python"));
        }
        Ok(None)
    }

    /// Select a registered language from injection metadata.
    pub(crate) fn select_injection(&self, name: &str) -> Result<Option<LanguageChoice>> {
        if let Some(&scope) = self.by_injection.get(name) {
            return Ok(self.choice_for_scope(scope));
        }
        // Match upstream tree-sitter-rust's unanchored `rust` injection pattern.
        if name.contains("rust") {
            return Ok(self.choice_for_scope("source.rust"));
        }
        Ok(None)
    }

    /// Run the registered language query and return normalized syntax facts.
    /// Collect Halstead terminal tokens only when `include_tokens` is true.
    pub(crate) fn capture(
        &self,
        id: &str,
        tree: &Tree,
        source: &[u8],
        include_tokens: bool,
    ) -> Result<CapturedTree> {
        self.languages
            .get(id)
            .ok_or_else(|| -> crate::Error {
                std::io::Error::other(format!("No analyzer is registered for language {id}")).into()
            })?
            .handler
            .capture(tree, source, include_tokens)
    }

    /// Return all manifest names declared by registered language descriptors.
    pub(crate) fn project_manifests(&self) -> Vec<&'static str> {
        let mut manifests = self
            .languages
            .values()
            .flat_map(|entry| entry.spec.project_manifests.iter().copied())
            .collect::<Vec<_>>();
        manifests.sort_unstable();
        manifests.dedup();
        manifests
    }

    fn scope_for_file_name(&self, path: &Path) -> Option<&'static str> {
        if let Some(scope) = path
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|file_name| self.by_file_type.get(file_name).copied())
        {
            return Some(scope);
        }
        let mut current = path.to_owned();
        let mut extensions = Vec::with_capacity(2);
        while let Some(extension) = current.extension() {
            extensions.push(extension.to_str()?.to_owned());
            current = PathBuf::from(current.file_stem()?.to_os_string());
        }
        extensions.reverse();
        (0..extensions.len()).find_map(|index| {
            let suffix = extensions[index..].join(".");
            self.by_file_type.get(suffix.as_str()).copied()
        })
    }

    fn choice_for_scope(&self, scope: &'static str) -> Option<LanguageChoice> {
        let entry = self.languages.get(scope)?;
        Some(LanguageChoice {
            id: scope.to_owned(),
            name: entry.name.to_owned(),
            language: entry.language.clone(),
            resolution_family: entry.spec.resolution_family,
            file_module_rules: entry.spec.file_module_rules,
        })
    }
}

/// A first line that is not UTF-8 cannot match a shebang pattern.
fn has_python_shebang(path: &Path) -> Result<bool> {
    let reader = BufReader::new(File::open(path)?);
    let line = match reader.lines().next() {
        Some(Ok(line)) => line,
        Some(Err(error)) if error.kind() == ErrorKind::InvalidData => return Ok(false),
        Some(Err(error)) => return Err(error.into()),
        None => return Ok(false),
    };
    Ok(is_python_shebang(&line))
}

fn is_python_shebang(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("#!") else {
        return false;
    };
    let mut rest = trim_horizontal_space(rest);
    let (first_token, after_first) = split_shebang_token(rest);
    if token_basename(first_token) == "env" && !after_first.is_empty() {
        rest = trim_horizontal_space(after_first);
        let (next_token, after_next) = split_shebang_token(rest);
        if next_token == "-S" && !after_next.is_empty() {
            rest = trim_horizontal_space(after_next);
        }
    }
    let (interpreter, _) = split_shebang_token(rest);
    is_python_interpreter(token_basename(interpreter))
}

fn trim_horizontal_space(text: &str) -> &str {
    text.trim_start_matches([' ', '\t'])
}

fn split_shebang_token(text: &str) -> (&str, &str) {
    match text.find([' ', '\t']) {
        Some(index) => (&text[..index], &text[index..]),
        None => (text, ""),
    }
}

fn token_basename(token: &str) -> &str {
    token.rsplit('/').next().unwrap_or(token)
}

fn is_python_interpreter(name: &str) -> bool {
    let Some(suffix) = name.strip_prefix("python") else {
        return false;
    };
    if suffix.is_empty() || suffix == "3" {
        return true;
    }
    let Some(version) = suffix.strip_prefix("3.") else {
        return false;
    };
    !version.is_empty()
        && version
            .split('.')
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
}
