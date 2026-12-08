pub mod cognitive;
pub mod cyclomatic;
pub mod halstead;
pub mod maintainability;
pub mod nloc;
pub(crate) mod recursion;
pub mod selection;

use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SyntaxRole {
    /// A syntax node used to find concrete source rows.
    Node,
    /// A function boundary.
    Function,
    /// A control-flow decision.
    Condition,
    /// A short-circuit Boolean decision.
    LogicalCondition,
    /// A structural `if` decision for cognitive complexity.
    CognitiveIf,
    /// An expression scanned before its owning conditional increases nesting.
    CognitiveConditionBoundary,
    /// An `else` branch for cognitive complexity.
    CognitiveElse,
    /// An `else if` chain boundary, which suppresses the enclosing `if` depth.
    CognitiveElseIf,
    /// A loop for cognitive complexity.
    CognitiveLoop,
    /// A Rust `let ... else` conditional.
    CognitiveLetElse,
    /// A `match` expression for cognitive complexity.
    CognitiveMultiway,
    /// A catch clause for cognitive complexity.
    CognitiveCatch,
    /// A binary expression joining logical operators.
    CognitiveLogicalExpression,
    /// A logical AND operator.
    CognitiveLogicalAnd,
    /// A logical OR operator.
    CognitiveLogicalOr,
    /// Parentheses, which are transparent when flattening logical groups.
    CognitiveParentheses,
    /// A closure boundary that increases nesting for its contents.
    CognitiveClosure,
    /// A labeled `break` or `continue` jump.
    CognitiveLabeledJump,
    /// A decision with multiple cases.
    Multiway,
    /// One case in a multiway decision.
    Case,
    /// A comment range.
    Comment,
    /// A name definition.
    Definition,
    /// A name reference.
    Reference,
    /// An import declaration.
    Import,
    /// The content range for an injected language.
    InjectionContent,
    /// A language label for an injected range.
    InjectionLanguage,
}

/// One syntax fact with a role and source position.
#[derive(Debug, Clone, Copy)]
pub struct SyntaxEvent {
    /// The role that the language query gives this node.
    pub role: SyntaxRole,
    /// The node's start byte in the source.
    pub start_byte: usize,
    /// The node's exclusive end byte in the source.
    pub end_byte: usize,
    /// The zero-based row for the node start.
    pub start_row: usize,
    /// The zero-based row for the node end.
    pub end_row: usize,
    /// The byte column for the node end.
    pub end_column: usize,
    /// The node identity used by this syntax tree.
    pub node_id: usize,
    /// The parent node identity, when the node has a parent.
    pub parent_id: Option<usize>,
    /// True when the node has no children.
    pub terminal: bool,
}

impl SyntaxEvent {
    /// Return the half-open source byte range for this fact.
    pub fn range(self) -> Range<usize> {
        self.start_byte..self.end_byte
    }
}

/// Assign each item to its smallest containing function; first wins equal ranges.
/// Items outside every function are omitted. Input order is retained per function.
pub(crate) fn assign_to_functions<'a, T: 'a>(
    functions: &[cyclomatic::FunctionScope],
    items: impl Iterator<Item = &'a T>,
    range: impl Fn(&T) -> Range<usize>,
) -> Vec<Vec<&'a T>> {
    let mut assigned = vec![Vec::new(); functions.len()];
    if functions.is_empty() {
        return assigned;
    }
    let mut function_order = (0..functions.len()).collect::<Vec<_>>();
    function_order.sort_by_key(|&index| {
        (
            functions[index].range.start,
            std::cmp::Reverse(functions[index].range.end),
            std::cmp::Reverse(index),
        )
    });
    let mut ordered_items = items
        .enumerate()
        .map(|(order, item)| (range(item), order, item))
        .collect::<Vec<_>>();
    ordered_items.sort_by_key(|(item_range, order, _)| (item_range.start, item_range.end, *order));

    let mut active = Vec::<usize>::new();
    let mut next_function = 0;
    let mut bucketed = vec![Vec::<(usize, &'a T)>::new(); functions.len()];
    for (item_range, order, item) in ordered_items {
        while next_function < function_order.len()
            && functions[function_order[next_function]].range.start <= item_range.start
        {
            let index = function_order[next_function];
            while active.last().is_some_and(|active_index| {
                functions[*active_index].range.end <= functions[index].range.start
            }) {
                active.pop();
            }
            active.push(index);
            next_function += 1;
        }
        active.retain(|index| functions[*index].range.end > item_range.start);
        if let Some(index) = active
            .iter()
            .rev()
            .copied()
            .filter(|&index| nloc::contains(&functions[index].range, &item_range))
            .min_by_key(|&index| (functions[index].range.len(), index))
        {
            bucketed[index].push((order, item));
        }
    }
    for (slot, mut entries) in assigned.iter_mut().zip(bucketed) {
        entries.sort_by_key(|(order, _)| *order);
        slot.extend(entries.into_iter().map(|(_, item)| item));
    }
    assigned
}
