use std::collections::HashSet;

use serde::Serialize;

/// The two lexical classes used by Halstead's source metrics.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "snake_case")]
pub enum HalsteadTokenKind {
    /// A language keyword, punctuation token, or operator symbol.
    Operator,
    /// An identifier, literal, or lifetime/label token.
    Operand,
}

/// One source occurrence of a Halstead operator or operand.
#[derive(Debug, Clone, Serialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HalsteadToken {
    /// The lexical class of this occurrence.
    pub kind: HalsteadTokenKind,
    /// The exact source spelling, serialized as `text` in reports.
    #[serde(rename = "text")]
    pub token: String,
    /// The inclusive source byte offset.
    pub start_byte: usize,
    /// The exclusive source byte offset.
    pub end_byte: usize,
    /// The one-based source line.
    pub line: usize,
}

/// Halstead's standard metrics for a token set.
///
/// Operators are counted by exact spelling, as are operands. Rust's language
/// adapter defines which syntax tokens belong to each class. The calculations
/// themselves only use the four standard counts, so this type can also be
/// created directly from counts without parsing source.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct HalsteadMetrics {
    /// Number of distinct operators (n1).
    pub distinct_operators: usize,
    /// Number of distinct operands (n2).
    pub distinct_operands: usize,
    /// Total operator occurrences (N1).
    pub total_operators: usize,
    /// Total operand occurrences (N2).
    pub total_operands: usize,
    /// Program vocabulary, n1 + n2.
    pub vocabulary: usize,
    /// Program length, N1 + N2.
    pub length: usize,
    /// Estimated length, n1 log2(n1) + n2 log2(n2).
    pub estimated_length: f64,
    /// Program volume, N log2(n).
    pub volume: f64,
    /// Program difficulty, (n1 / 2) * (N2 / n2).
    pub difficulty: f64,
    /// Program effort, D * V.
    pub effort: f64,
    /// Estimated time in seconds, E / 18.
    pub time: f64,
    /// Program level, 1 / D.
    pub program_level: f64,
    /// Estimated delivered bugs, V / 3000.
    pub estimated_bugs: f64,
    /// Operator occurrences in source order.
    pub operators: Vec<HalsteadToken>,
    /// Operand occurrences in source order.
    pub operands: Vec<HalsteadToken>,
}

impl HalsteadMetrics {
    /// Calculate Halstead metrics from the four standard token counts.
    ///
    /// Empty vocabularies have zero estimated length, volume, difficulty,
    /// effort, time, program level, and estimated bugs. This keeps all reports
    /// finite; callers can distinguish empty input from nonempty input by the
    /// counts and token lists.
    pub fn calculate(
        distinct_operators: usize,
        distinct_operands: usize,
        total_operators: usize,
        total_operands: usize,
    ) -> Self {
        let vocabulary = distinct_operators.saturating_add(distinct_operands);
        let length = total_operators.saturating_add(total_operands);
        let estimated_length = log_term(distinct_operators) + log_term(distinct_operands);
        let volume = if vocabulary == 0 || length == 0 {
            0.0
        } else {
            length as f64 * (vocabulary as f64).log2()
        };
        let difficulty = if distinct_operands == 0 {
            0.0
        } else {
            (distinct_operators as f64 / 2.0) * (total_operands as f64 / distinct_operands as f64)
        };
        let effort = difficulty * volume;

        Self {
            distinct_operators,
            distinct_operands,
            total_operators,
            total_operands,
            vocabulary,
            length,
            estimated_length,
            volume,
            difficulty,
            effort,
            time: effort / 18.0,
            program_level: if difficulty == 0.0 {
                0.0
            } else {
                1.0 / difficulty
            },
            estimated_bugs: volume / 3000.0,
            operators: Vec::new(),
            operands: Vec::new(),
        }
    }

    /// Calculate metrics from borrowed token occurrences, optionally retaining token lists.
    pub fn from_token_refs<'a>(
        tokens: impl IntoIterator<Item = &'a HalsteadToken>,
        retain_tokens: bool,
    ) -> Self {
        let mut distinct_operators = HashSet::<&'a str>::new();
        let mut distinct_operands = HashSet::<&'a str>::new();
        let mut total_operators = 0usize;
        let mut total_operands = 0usize;
        let mut operators = Vec::new();
        let mut operands = Vec::new();

        for token in tokens {
            match token.kind {
                HalsteadTokenKind::Operator => {
                    total_operators += 1;
                    distinct_operators.insert(token.token.as_str());
                    if retain_tokens {
                        operators.push(token.clone());
                    }
                }
                HalsteadTokenKind::Operand => {
                    total_operands += 1;
                    distinct_operands.insert(token.token.as_str());
                    if retain_tokens {
                        operands.push(token.clone());
                    }
                }
            }
        }

        let mut result = Self::calculate(
            distinct_operators.len(),
            distinct_operands.len(),
            total_operators,
            total_operands,
        );
        if retain_tokens {
            sort_if_needed(&mut operators);
            sort_if_needed(&mut operands);
            result.operators = operators;
            result.operands = operands;
        }
        result
    }

    /// Return all occurrences in deterministic source order.
    pub fn tokens(&self) -> Vec<&HalsteadToken> {
        let mut merged = Vec::with_capacity(self.operators.len() + self.operands.len());
        let (mut left, mut right) = (0, 0);
        while left < self.operators.len() && right < self.operands.len() {
            let operator = &self.operators[left];
            let operand = &self.operands[right];
            if (operator.start_byte, operator.end_byte) <= (operand.start_byte, operand.end_byte) {
                merged.push(operator);
                left += 1;
            } else {
                merged.push(operand);
                right += 1;
            }
        }
        merged.extend(&self.operators[left..]);
        merged.extend(&self.operands[right..]);
        merged
    }
}

fn sort_if_needed(tokens: &mut [HalsteadToken]) {
    let ordered = tokens.windows(2).all(|pair| {
        (pair[0].start_byte, pair[0].end_byte) <= (pair[1].start_byte, pair[1].end_byte)
    });
    if !ordered {
        tokens.sort_by_key(|token| (token.start_byte, token.end_byte));
    }
}

fn log_term(value: usize) -> f64 {
    if value == 0 {
        0.0
    } else {
        value as f64 * (value as f64).log2()
    }
}

#[cfg(test)]
#[path = "../../tests/unit/halstead.rs"]
mod tests;
