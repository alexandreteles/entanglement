//! Leaf syntax-level structural declarations and shape fingerprinting.

use tree_sitter::Node;

use super::model::RelationshipKind;
use super::types::TypeExpression;

/// A Go method signature without parameter names or its receiver.
#[derive(Clone, Debug)]
pub(crate) struct MethodSignature {
    pub parameters: Vec<TypeExpression>,
    pub results: Vec<TypeExpression>,
    pub variadic: bool,
    pub generic: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct SyntaxRelation {
    pub start: usize,
    pub end: usize,
    pub kind: RelationshipKind,
    pub ordered: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct SyntaxDeclaration {
    pub start: usize,
    pub end: usize,
    pub body_start: Option<usize>,
    pub name: String,
    pub fingerprint: Option<String>,
    pub owner: Vec<String>,
    pub kind: String,
    pub is_type: bool,
    pub public: bool,
    pub required: bool,
    pub optional: bool,
    pub receiver: Option<String>,
    pub impl_trait: Option<String>,
    pub signature: Option<MethodSignature>,
    pub member_kind: Option<String>,
    pub types: Vec<TypeExpression>,
    pub type_ranges: Vec<(usize, usize)>,
    pub relations: Vec<SyntaxRelation>,
    pub alias: Option<TypeExpression>,
}

/// Hash the complete syntax shape and qualified owner for uncertain matching.
///
/// Comments, source positions, and formatting are absent. Only the declared
/// name in the shared matcher's header range is masked. Body names and literal
/// text remain evidence; one moved member cannot identify its container.
pub(crate) fn fingerprint(
    root: Node<'_>,
    name: Option<Node<'_>>,
    source: &[u8],
    owners: &[String],
) -> String {
    let mut hasher = blake3::Hasher::new();
    for owner in owners {
        append(&mut hasher, owner.as_bytes());
    }
    let header_end = root.start_byte()
        + crate::report_delta::header_end(&source[root.start_byte()..root.end_byte()]);
    let name = name
        .filter(|name| name.start_byte() < header_end)
        .map(|name| name.id());
    let mut pending = vec![(root, false)];
    while let Some((node, expanded)) = pending.pop() {
        if node.kind().contains("comment") {
            continue;
        }
        if expanded {
            hasher.update(&[255]);
            continue;
        }
        append(&mut hasher, node.kind().as_bytes());
        if node.child_count() == 0 {
            append(
                &mut hasher,
                if Some(node.id()) == name {
                    b"@declaration"
                } else {
                    &source[node.start_byte()..node.end_byte()]
                },
            );
        }
        pending.push((node, true));
        let mut cursor = node.walk();
        pending.extend(
            node.children(&mut cursor)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .map(|child| (child, false)),
        );
    }
    hasher.finalize().to_hex().to_string()
}

fn append(hasher: &mut blake3::Hasher, bytes: &[u8]) {
    hasher.update(&(bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
}
