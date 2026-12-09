use super::*;

pub(super) fn member_types(
    origin: &str,
    by_origin: &HashMap<String, Vec<&super::super::types::TypeExpression>>,
) -> Vec<TypeStructure> {
    by_origin
        .get(origin)
        .into_iter()
        .flatten()
        .map(|written| TypeStructure {
            written: (*written).clone(),
            expanded: None,
            origin: origin.to_owned(),
        })
        .collect()
}

pub(super) fn expand_alias(
    written: &super::super::types::TypeExpression,
    unit: &str,
    declarations: &BTreeMap<String, Declaration<'_>>,
    relationships_by_source: &HashMap<&str, Vec<&Relationship>>,
    seen: &mut BTreeSet<String>,
) -> Option<super::super::types::TypeExpression> {
    let target = relationships_by_source
        .get(unit)
        .into_iter()
        .flatten()
        .filter(|edge| {
            edge.kind == RelationshipKind::Type && edge.resolution == ResolutionStatus::Resolved
        })
        .filter_map(|edge| {
            declarations
                .get(&edge.target)
                .map(|declaration| (&edge.target, declaration))
        })
        .find(|(_, declaration)| {
            declaration.record.name == written.text && declaration.record.alias.is_some()
        });
    if let Some((target, declaration)) = target {
        if !seen.insert(target.clone()) {
            return None;
        }
        let alias = declaration.record.alias.as_ref()?;
        return Some(
            expand_alias(alias, target, declarations, relationships_by_source, seen)
                .unwrap_or_else(|| alias.clone()),
        );
    }
    if written.children.is_empty() {
        return None;
    }
    let mut expanded = written.clone();
    let mut changed = false;
    for (original, child) in written.children.iter().zip(&mut expanded.children) {
        if let Some(replacement) = expand_alias(
            original,
            unit,
            declarations,
            relationships_by_source,
            &mut seen.clone(),
        ) {
            expanded.text = expanded.text.replacen(&original.text, &replacement.text, 1);
            *child = replacement;
            changed = true;
        }
    }
    changed.then_some(expanded)
}
