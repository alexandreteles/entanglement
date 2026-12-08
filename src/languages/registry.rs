mod grammars;
mod selection;

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use tree_sitter::Language;

use super::{LanguageHandler, LanguageSpec, c_family, csharp, go, kotlin, php, python, rust, web};
use crate::Result;

pub(super) struct RegisteredLanguage {
    pub(super) name: &'static str,
    pub(super) language: Language,
    pub(super) handler: Box<dyn LanguageHandler>,
    pub(super) spec: &'static LanguageSpec,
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
            let language = (entry.language)();
            let handler = (spec.build)(entry.scope, &language)?;
            if languages
                .insert(
                    entry.scope,
                    RegisteredLanguage {
                        name: entry.name,
                        language,
                        handler,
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
