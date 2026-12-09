use super::*;

pub(super) fn method_signatures(
    facts: &[FileFacts],
    packages: &BTreeMap<(usize, usize), String>,
) -> BTreeMap<String, String> {
    let declared_types: BTreeSet<&str> = extract::iter_records(facts)
        .filter(|(_, _, _, record)| record.is_type)
        .map(|(_, _, _, record)| record.name.as_str())
        .collect();
    extract::iter_records(facts)
        .filter_map(|(file, fact, store, record)| {
            let package = packages.get(&(file, store.semantic.context_id))?;
            let signature = record.signature.as_ref()?;
            if signature.generic {
                return None;
            }
            let parameters = signature
                .parameters
                .iter()
                .map(|expression| {
                    type_key(
                        expression,
                        fact,
                        record,
                        facts,
                        &declared_types,
                        &mut BTreeSet::new(),
                    )
                })
                .collect::<Option<Vec<_>>>()?;
            let results = signature
                .results
                .iter()
                .map(|expression| {
                    type_key(
                        expression,
                        fact,
                        record,
                        facts,
                        &declared_types,
                        &mut BTreeSet::new(),
                    )
                })
                .collect::<Option<Vec<_>>>()?;
            Some((
                super::super::member_id(fact, store, record),
                format!(
                    "{:?}",
                    (
                        parameters,
                        results,
                        signature.variadic,
                        (!record.name.chars().next().is_some_and(char::is_uppercase))
                            .then_some(package)
                    )
                ),
            ))
        })
        .collect()
}

fn type_key(
    expression: &TypeExpression,
    fact: &FileFacts,
    record: &extract::SyntaxDeclaration,
    facts: &[FileFacts],
    declared_types: &BTreeSet<&str>,
    seen: &mut BTreeSet<String>,
) -> Option<String> {
    let resolved = fact.analysis.resolution.iter().find(|reference| {
        record.start <= reference.start_byte
            && reference.end_byte <= record.body_start.unwrap_or(record.end)
            && reference.path.join(".") == expression.text
    });
    if let Some(reference) =
        resolved.filter(|reference| !matches!(reference.resolution, Resolution::Unresolved))
    {
        return match &reference.resolution {
            Resolution::Exact(symbol) => named_type_key(symbol, facts, declared_types, seen),
            Resolution::External => {
                builtin(&expression.text).map(|builtin| format!("builtin:{builtin}"))
            }
            _ => None,
        };
    }
    if let Some(builtin) = builtin(&expression.text) {
        return (!declared_types.contains(expression.text.as_str()))
            .then(|| format!("builtin:{builtin}"));
    }
    if matches!(
        expression.form.as_str(),
        "type_identifier"
            | "qualified_type"
            | "struct_type"
            | "interface_type"
            | "generic_type"
            | "type_instantiation_expression"
    ) {
        return None;
    }
    if expression.children.is_empty() {
        return Some(format!("{}:{}", expression.form, expression.text));
    }
    let children = expression
        .children
        .iter()
        .map(|child| {
            type_key(
                child,
                fact,
                record,
                facts,
                declared_types,
                &mut seen.clone(),
            )
        })
        .collect::<Option<Vec<_>>>()?;
    Some(format!("{}:{children:?}", expression.form))
}

fn named_type_key(
    symbol: &crate::model::SymbolId,
    facts: &[FileFacts],
    declared_types: &BTreeSet<&str>,
    seen: &mut BTreeSet<String>,
) -> Option<String> {
    let identity = format!("{}:{:?}:{}", symbol.file, symbol.module, symbol.name);
    let Some((target, _, alias)) =
        extract::find_symbol_record(facts, symbol, |record| record.alias.is_some())
    else {
        return Some(identity);
    };
    if !seen.insert(identity) {
        return None;
    }
    type_key(
        alias.alias.as_ref()?,
        target,
        alias,
        facts,
        declared_types,
        seen,
    )
}

fn builtin(name: &str) -> Option<&str> {
    match name {
        "byte" => Some("uint8"),
        "rune" => Some("int32"),
        "any" => Some("interface{}"),
        "bool" | "string" | "int" | "int8" | "int16" | "int32" | "int64" | "uint" | "uint8"
        | "uint16" | "uint32" | "uint64" | "uintptr" | "float32" | "float64" | "complex64"
        | "complex128" | "error" => Some(name),
        _ => None,
    }
}
