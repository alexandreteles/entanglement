use super::*;
use crate::structure::types::TypeExpression;

pub(super) fn same_semantic_signature(
    previous: &EffectiveDeclaration,
    current: &EffectiveDeclaration,
) -> bool {
    previous.members.len() == current.members.len()
        && previous
            .members
            .iter()
            .zip(&current.members)
            .all(|(left, right)| {
                left.name == right.name
                    && left.required == right.required
                    && left.optional == right.optional
                    && left.origin == right.origin
                    && left.body == right.body
                    && left.selection == right.selection
                    && left.receiver == right.receiver
                    && left.member_kind == right.member_kind
                    && left.contracts == right.contracts
                    && left.visibility == right.visibility
            })
        && previous.types.len() == current.types.len()
        && previous
            .types
            .iter()
            .zip(&current.types)
            .all(|(left, right)| {
                left.origin == right.origin
                    && left.written.semantic_key() == right.written.semantic_key()
                    && left.expanded.as_ref().map(TypeExpression::semantic_key)
                        == right.expanded.as_ref().map(TypeExpression::semantic_key)
            })
        && previous.satisfies.len() == current.satisfies.len()
        && previous
            .satisfies
            .iter()
            .zip(&current.satisfies)
            .all(|(left, right)| {
                left.receiver == right.receiver
                    && left.contract == right.contract
                    && left.status == right.status
                    && left.members == right.members
            })
        && previous.obligations == current.obligations
        && previous.conflicts == current.conflicts
}

pub(super) fn effective_values(declaration: &EffectiveDeclaration) -> Vec<String> {
    declaration
        .members
        .iter()
        .map(|member| {
            format!(
                "{}:{}:{}:{}:{}:{}",
                member.name,
                if member.optional {
                    "optional"
                } else if member.required {
                    "req"
                } else {
                    "provided"
                },
                member.member_kind.as_deref().unwrap_or("member"),
                member.visibility,
                member.selection.as_deref().unwrap_or("known"),
                member.body.as_deref().unwrap_or("?")
            )
        })
        .chain(declaration.types.iter().map(|structure| {
            format!(
                "type:{}=>{}",
                structure.written.text,
                structure
                    .expanded
                    .as_ref()
                    .map_or("?", |expanded| expanded.text.as_str())
            )
        }))
        .chain(shared_tail(declaration))
        .collect()
}

fn shared_tail(declaration: &EffectiveDeclaration) -> impl Iterator<Item = String> + '_ {
    declaration
        .satisfies
        .iter()
        .map(|proof| {
            format!(
                "satisfies:{}:{}:{:?}:{}",
                proof.receiver,
                proof.contract,
                proof.status,
                proof.members.join(",")
            )
        })
        .chain(declaration.obligations.iter().cloned())
        .chain(declaration.conflicts.iter().cloned())
}
