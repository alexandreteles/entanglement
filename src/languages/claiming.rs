//! Indexed byte-span containment and claiming for reference capture.

use std::collections::BTreeMap;
use std::ops::Range;

/// Set of non-dominated byte spans supporting O(log N) containment queries and claiming.
///
/// Entries keep strictly increasing `start` keys and strictly increasing `end` values so
/// overlapping spans are never merged (merging `[0, 10]` and `[5, 15]` would falsely claim
/// to contain `[3, 12]`).
#[derive(Debug, Default, Clone)]
pub(crate) struct SpanSet {
    maximal: BTreeMap<usize, usize>,
}

impl SpanSet {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Return whether any recorded span completely contains `span`.
    pub(crate) fn contains(&self, span: &Range<usize>) -> bool {
        self.maximal
            .range(..=span.start)
            .next_back()
            .is_some_and(|(_, &end)| span.end <= end)
    }

    /// Return whether any recorded span strictly contains `span` (`outer != span`).
    pub(crate) fn strictly_contains(&self, span: &Range<usize>) -> bool {
        self.maximal
            .range(..=span.start)
            .next_back()
            .is_some_and(|(&start, &end)| {
                span.end <= end && (start != span.start || end != span.end)
            })
    }

    /// Claim `span` if no recorded span already contains it, returning whether it was newly claimed.
    pub(crate) fn claim(&mut self, span: Range<usize>) -> bool {
        if self.contains(&span) {
            return false;
        }
        let dominated = self
            .maximal
            .range(span.start..)
            .take_while(|(_, end)| **end <= span.end)
            .map(|(&start, _)| start)
            .collect::<Vec<_>>();
        for start in dominated {
            self.maximal.remove(&start);
        }
        self.maximal.insert(span.start, span.end);
        true
    }
}

impl FromIterator<Range<usize>> for SpanSet {
    fn from_iter<T: IntoIterator<Item = Range<usize>>>(iter: T) -> Self {
        let mut set = Self::new();
        for span in iter {
            set.claim(span);
        }
        set
    }
}

impl Extend<Range<usize>> for SpanSet {
    fn extend<T: IntoIterator<Item = Range<usize>>>(&mut self, iter: T) {
        for span in iter {
            self.claim(span);
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/claiming.rs"]
mod tests;
