use serde::{Deserialize, Serialize};

/// A written type expression. Children retain order and repeated occurrences.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypeExpression {
    pub text: String,
    pub form: String,
    pub children: Vec<TypeExpression>,
}

impl TypeExpression {
    /// Retain the grammar structure and every repeated type occurrence.
    pub(crate) fn from_node(node: tree_sitter::Node<'_>, source: &[u8]) -> Self {
        let mut cursor = node.walk();
        Self {
            text: String::from_utf8_lossy(&source[node.start_byte()..node.end_byte()]).into_owned(),
            form: node.kind().to_owned(),
            children: node
                .children(&mut cursor)
                .filter(|child| !child.kind().contains("comment"))
                .map(|child| Self::from_node(child, source))
                .collect(),
        }
    }

    /// Return a comparison key without source spacing or comments.
    pub(crate) fn semantic_key(&self) -> SemanticKey<'_> {
        SemanticKey(self)
    }
}

/// Zero-allocation comparison view over a [`TypeExpression`] that ignores spacing and comments.
#[derive(Debug)]
pub(crate) struct SemanticKey<'a>(&'a TypeExpression);

impl PartialEq for SemanticKey<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.0.form == other.0.form
            && self.0.children.len() == other.0.children.len()
            && if self.0.children.is_empty() {
                self.0.text == other.0.text
            } else {
                self.0
                    .children
                    .iter()
                    .zip(&other.0.children)
                    .all(|(left, right)| left.semantic_key() == right.semantic_key())
            }
    }
}

impl Eq for SemanticKey<'_> {}

/// A public type with its written and justified alias-expanded form.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypeStructure {
    pub written: TypeExpression,
    pub expanded: Option<TypeExpression>,
    pub origin: String,
}
