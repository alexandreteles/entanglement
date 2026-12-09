use std::fs::File;
use std::io::{ErrorKind, Read};
use std::path::Path;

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
        if has_python_shebang(path)? {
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
    pub(crate) fn capture(
        &self,
        id: &str,
        tree: &Tree,
        source: &[u8],
        options: crate::languages::CaptureOptions,
    ) -> Result<CapturedTree> {
        self.languages
            .get(id)
            .ok_or_else(|| -> crate::Error {
                std::io::Error::other(format!("No analyzer is registered for language {id}")).into()
            })?
            .handler()?
            .capture(tree, source, options)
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
        let file_name = path.file_name()?.to_str()?;
        if let Some(&scope) = self.by_file_type.get(file_name) {
            return Some(scope);
        }
        // Match the longest dot-separated suffix without allocating intermediate PathBufs.
        let mut offset = 0;
        while let Some(dot) = file_name[offset..].find('.') {
            let dot_index = offset + dot;
            let suffix = &file_name[dot_index + 1..];
            if dot_index > 0
                && !suffix.is_empty()
                && let Some(&scope) = self.by_file_type.get(suffix)
            {
                return Some(scope);
            }
            offset = dot_index + 1;
        }
        None
    }

    fn choice_for_scope(&self, scope: &'static str) -> Option<LanguageChoice> {
        let entry = self.languages.get(scope)?;
        Some(LanguageChoice {
            id: scope.to_owned(),
            name: entry.name.to_owned(),
            language: entry.language().clone(),
            resolution_family: entry.spec.resolution_family,
            file_module_rules: entry.spec.file_module_rules,
        })
    }
}

/// A first line that is not UTF-8 cannot match a shebang pattern.
fn has_python_shebang(path: &Path) -> Result<bool> {
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(error)
            if matches!(
                error.kind(),
                ErrorKind::NotFound | ErrorKind::IsADirectory | ErrorKind::PermissionDenied
            ) =>
        {
            return Ok(false);
        }
        Err(error) => return Err(error.into()),
    };
    let mut buffer = [0u8; 256];
    let read = match file.read(&mut buffer) {
        Ok(read) => read,
        Err(error) if error.kind() == ErrorKind::IsADirectory => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    let head = &buffer[..read];
    if !head.starts_with(b"#!") {
        return Ok(false);
    }
    let line_end = memchr::memchr(b'\n', head).unwrap_or(read);
    let line_bytes = head[..line_end]
        .strip_suffix(b"\r")
        .unwrap_or(&head[..line_end]);
    let Ok(line) = std::str::from_utf8(line_bytes) else {
        return Ok(false);
    };
    Ok(is_python_shebang(line))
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
