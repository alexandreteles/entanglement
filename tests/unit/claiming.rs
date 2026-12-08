use super::SpanSet;

#[test]
fn overlapping_spans_do_not_falsely_merge() {
    let spans: SpanSet = [0..10, 5..15].into_iter().collect();

    assert!(spans.contains(&(0..10)));
    assert!(spans.contains(&(2..8)));
    assert!(spans.contains(&(5..15)));
    assert!(spans.contains(&(7..14)));
    assert!(!spans.contains(&(3..12)));
    assert!(!spans.contains(&(0..15)));
}

#[test]
fn claim_replaces_dominated_spans_and_rejects_covered_spans() {
    let mut spans = SpanSet::new();

    assert!(spans.claim(4..8));
    assert!(spans.claim(10..14));
    assert!(!spans.claim(5..7));
    assert!(!spans.claim(4..8));
    assert!(spans.claim(2..16));
    assert!(!spans.claim(4..8));
    assert!(!spans.claim(10..14));
    assert!(!spans.claim(2..16));
    assert!(spans.claim(15..20));
    assert!(!spans.contains(&(3..18)));
}

#[test]
fn strictly_contains_excludes_exact_match_and_matches_proper_outer_span() {
    let spans: SpanSet = [0..10, 2..8, 12..12].into_iter().collect();

    assert!(!spans.strictly_contains(&(0..10)));
    assert!(spans.strictly_contains(&(2..8)));
    assert!(spans.strictly_contains(&(0..9)));
    assert!(spans.strictly_contains(&(1..10)));
    assert!(spans.strictly_contains(&(5..5)));
    assert!(!spans.strictly_contains(&(12..12)));
    assert!(!spans.strictly_contains(&(9..11)));
}

#[test]
fn span_set_matches_linear_containment_across_all_small_ranges() {
    let inputs = [0..4, 2..6, 2..6, 3..5, 6..6, 6..9, 1..7, 8..10];
    let mut set = SpanSet::new();
    let mut linear = Vec::new();

    for span in inputs {
        let linear_contains = linear.iter().any(|outer: &std::ops::Range<usize>| {
            outer.start <= span.start && span.end <= outer.end
        });
        assert_eq!(set.claim(span.clone()), !linear_contains);
        if !linear_contains {
            linear.push(span);
        }

        for start in 0..=11 {
            for end in start..=11 {
                let query = start..end;
                let expected_contains = linear
                    .iter()
                    .any(|outer| outer.start <= query.start && query.end <= outer.end);
                let expected_strict = linear.iter().any(|outer| {
                    *outer != query && outer.start <= query.start && query.end <= outer.end
                });
                assert_eq!(
                    set.contains(&query),
                    expected_contains,
                    "contains({query:?})"
                );
                assert_eq!(
                    set.strictly_contains(&query),
                    expected_strict,
                    "strictly_contains({query:?})"
                );
            }
        }
    }
}
