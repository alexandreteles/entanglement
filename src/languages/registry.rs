mod grammars;
mod selection;

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use tree_sitter::Language;

use super::{LanguageHandler, LanguageSpec, c_family, csharp, go, kotlin, php, python, rust, web};
use crate::Result;

pub(super) struct RegisteredLanguage {
    pub(super) scope: &'static str,
    pub(super) name: &'static str,
    language_fn: fn() -> Language,
    language: OnceLock<Language>,
    handler: OnceLock<std::result::Result<Box<dyn LanguageHandler>, String>>,
    pub(super) spec: &'static LanguageSpec,
}

impl RegisteredLanguage {
    pub(super) fn language(&self) -> &Language {
        self.language.get_or_init(|| (self.language_fn)())
    }

    pub(super) fn handler(&self) -> Result<&dyn LanguageHandler> {
        self.handler
            .get_or_init(|| {
                (self.spec.build)(self.scope, self.language()).map_err(|error| error.to_string())
            })
            .as_deref()
            .map_err(|error| std::io::Error::other(error.clone()).into())
    }
}

pub(crate) struct Registry {
    pub(super) languages: HashMap<&'static str, RegisteredLanguage>,
    pub(super) by_file_type: HashMap<&'static str, &'static str>,
    pub(super) by_injection: HashMap<&'static str, &'static str>,
}

static REGISTRY: OnceLock<std::result::Result<Arc<Registry>, String>> = OnceLock::new();

impl Registry {
    /// Share immutable grammar definitions and language handlers per process.
    pub(crate) fn shared() -> Result<Arc<Self>> {
        REGISTRY
            .get_or_init(|| Self::new().map(Arc::new).map_err(|error| error.to_string()))
            .as_ref()
            .map(Arc::clone)
            .map_err(|error| std::io::Error::other(error.clone()).into())
    }

    fn new() -> Result<Self> {
        let specs = registered_specs()?;
        let mut languages = HashMap::with_capacity(grammars::GRAMMARS.len());
        let mut by_file_type = HashMap::new();
        let mut by_injection = HashMap::new();
        for entry in grammars::GRAMMARS {
            let Some(spec) = specs.get(entry.scope).copied() else {
                continue;
            };
            if languages
                .insert(
                    entry.scope,
                    RegisteredLanguage {
                        scope: entry.scope,
                        name: entry.name,
                        language_fn: entry.language,
                        language: OnceLock::new(),
                        handler: OnceLock::new(),
                        spec,
                    },
                )
                .is_some()
            {
                return Err(std::io::Error::other(format!(
                    "Multiple grammar configurations use registered scope {}",
                    entry.scope
                ))
                .into());
            }
            for file_type in entry.file_types {
                by_file_type.entry(*file_type).or_insert(entry.scope);
            }
            for injection_name in entry.injection_names {
                by_injection.entry(*injection_name).or_insert(entry.scope);
            }
        }
        ensure_all_specs_loaded(&specs, &languages)?;
        Ok(Self {
            languages,
            by_file_type,
            by_injection,
        })
    }
}

fn registered_specs() -> Result<HashMap<&'static str, &'static LanguageSpec>> {
    let mut specs = HashMap::new();
    let single_specs = [
        &rust::LANGUAGE_SPEC,
        &csharp::LANGUAGE_SPEC,
        &csharp::razor::LANGUAGE_SPEC,
        &python::LANGUAGE_SPEC,
        &php::LANGUAGE_SPEC,
        &go::LANGUAGE_SPEC,
        &kotlin::LANGUAGE_SPEC,
    ];
    for spec in single_specs
        .into_iter()
        .chain(c_family::SPECS.iter())
        .chain(web::LANGUAGE_SPECS.iter())
    {
        if specs.insert(spec.scope, spec).is_some() {
            return Err(std::io::Error::other(format!(
                "Duplicate language descriptor for scope {}",
                spec.scope
            ))
            .into());
        }
    }
    Ok(specs)
}

fn ensure_all_specs_loaded(
    specs: &HashMap<&'static str, &'static LanguageSpec>,
    languages: &HashMap<&'static str, RegisteredLanguage>,
) -> Result<()> {
    if let Some(missing) = specs.keys().find(|scope| !languages.contains_key(**scope)) {
        return Err(std::io::Error::other(format!(
            "No grammar configuration was loaded for registered scope {missing}"
        ))
        .into());
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../tests/unit/registry.rs"]
mod tests;
