use std::ops::Range;

use super::{SyntaxEvent, SyntaxRole};

/// Pre-filtered, sorted terminal code spans for O(log E + K) per-scope NLOC counting.
pub(crate) struct CodeLineIndex {
    spans: Vec<CodeSpan>,
}

#[derive(Clone, Copy)]
struct CodeSpan {
    start_byte: usize,
    end_byte: usize,
    start_row: usize,
    last_row: usize,
}

impl CodeLineIndex {
    /// Filter terminal code events once using sorted two-pointer sweeps over comments and excluded ranges.
    pub(crate) fn new(events: &[SyntaxEvent], excluded: &[Range<usize>]) -> Self {
        let mut comments = events
            .iter()
            .filter(|event| event.role == SyntaxRole::Comment)
            .map(|event| (event.start_byte, event.end_byte))
            .collect::<Vec<_>>();
        let merged_comments = merge_spans(&mut comments);

        let mut excluded_spans = excluded
            .iter()
            .map(|range| (range.start, range.end))
            .collect::<Vec<_>>();
        let merged_excluded = merge_spans(&mut excluded_spans);

        let mut spans = events
            .iter()
            .filter(|event| {
                event.role == SyntaxRole::Node
                    && event.terminal
                    && event.start_byte < event.end_byte
            })
            .map(|event| {
                let last_row = if event.end_column == 0 && event.end_row > event.start_row {
                    event.end_row - 1
                } else {
                    event.end_row
                };
                CodeSpan {
                    start_byte: event.start_byte,
                    end_byte: event.end_byte,
                    start_row: event.start_row,
                    last_row,
                }
            })
            .collect::<Vec<_>>();
        spans.sort_unstable_by_key(|span| (span.start_byte, span.end_byte));

        if !merged_comments.is_empty() || !merged_excluded.is_empty() {
            let mut comment_index = 0usize;
            let mut excluded_index = 0usize;
            spans.retain(|span| {
                while comment_index < merged_comments.len()
                    && merged_comments[comment_index].1 <= span.start_byte
                {
                    comment_index += 1;
                }
                let in_comment = comment_index < merged_comments.len()
                    && merged_comments[comment_index].0 <= span.start_byte
                    && span.end_byte <= merged_comments[comment_index].1;
                if in_comment {
                    return false;
                }
                while excluded_index < merged_excluded.len()
                    && merged_excluded[excluded_index].1 <= span.start_byte
                {
                    excluded_index += 1;
                }
                let overlaps_excluded = excluded_index < merged_excluded.len()
                    && merged_excluded[excluded_index].0 < span.end_byte
                    && span.start_byte < merged_excluded[excluded_index].1;
                !overlaps_excluded
            });
        }

        Self { spans }
    }

    /// Mark all source rows covered inside `scope` into `bitset` (one bit per 0-based row).
    pub(crate) fn mark_rows(&self, scope: Range<usize>, bitset: &mut Vec<u64>) {
        let start = self
            .spans
            .partition_point(|span| span.start_byte < scope.start);
        for span in &self.spans[start..] {
            if span.start_byte >= scope.end {
                break;
            }
            if span.end_byte > scope.end {
                continue;
            }
            let needed_words = (span.last_row >> 6) + 1;
            if bitset.len() < needed_words {
                bitset.resize(needed_words, 0);
            }
            for row in span.start_row..=span.last_row {
                bitset[row >> 6] |= 1u64 << (row & 63);
            }
        }
    }
}

/// Count set rows in a reusable row bitset (uses hardware POPCNT).
pub(crate) fn count_rows(bitset: &[u64]) -> usize {
    bitset.iter().map(|word| word.count_ones() as usize).sum()
}

fn merge_spans(spans: &mut [(usize, usize)]) -> Vec<(usize, usize)> {
    if spans.is_empty() {
        return Vec::new();
    }
    spans.sort_unstable();
    let mut merged = Vec::<(usize, usize)>::with_capacity(spans.len());
    for &(start, end) in spans.iter() {
        if let Some(last) = merged.last_mut()
            && start <= last.1
        {
            last.1 = last.1.max(end);
        } else {
            merged.push((start, end));
        }
    }
    merged
}

pub(super) fn contains(outer: &Range<usize>, inner: &Range<usize>) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}
