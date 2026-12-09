use super::{HalsteadMetrics, HalsteadToken, HalsteadTokenKind};

#[test]
fn summary_and_retained_token_refs_agree_and_merge_in_order() {
    let tokens = [
        HalsteadToken {
            kind: HalsteadTokenKind::Operator,
            token: "fn".into(),
            start_byte: 0,
            end_byte: 2,
            line: 1,
        },
        HalsteadToken {
            kind: HalsteadTokenKind::Operand,
            token: "sum".into(),
            start_byte: 3,
            end_byte: 6,
            line: 1,
        },
        HalsteadToken {
            kind: HalsteadTokenKind::Operator,
            token: "+".into(),
            start_byte: 10,
            end_byte: 11,
            line: 1,
        },
        HalsteadToken {
            kind: HalsteadTokenKind::Operand,
            token: "sum".into(),
            start_byte: 12,
            end_byte: 15,
            line: 1,
        },
    ];
    let summary = HalsteadMetrics::from_token_refs(tokens.iter(), false);
    let retained = HalsteadMetrics::from_token_refs(tokens.iter(), true);

    assert!(summary.operators.is_empty());
    assert!(summary.operands.is_empty());
    assert_eq!(summary.distinct_operators, retained.distinct_operators);
    assert_eq!(summary.distinct_operands, retained.distinct_operands);
    assert_eq!(summary.total_operators, retained.total_operators);
    assert_eq!(summary.total_operands, retained.total_operands);
    assert!((summary.volume - retained.volume).abs() < 1e-12);

    let merged: Vec<_> = retained
        .tokens()
        .into_iter()
        .map(|token| token.start_byte)
        .collect();
    assert_eq!(merged, vec![0, 3, 10, 12]);
}

#[test]
fn calculates_standard_metrics_from_counts() {
    // n1=2, n2=3, N1=4, N2=5 is the formula fixture.
    let metrics = HalsteadMetrics::calculate(2, 3, 4, 5);
    assert_eq!(metrics.vocabulary, 5);
    assert_eq!(metrics.length, 9);
    assert!((metrics.estimated_length - (2.0 + 3.0 * 3.0_f64.log2())).abs() < 1e-12);
    assert!((metrics.volume - 9.0 * 5.0_f64.log2()).abs() < 1e-12);
    assert!((metrics.difficulty - (2.0 / 2.0) * (5.0 / 3.0)).abs() < 1e-12);
    assert!((metrics.effort - metrics.difficulty * metrics.volume).abs() < 1e-12);
    assert!((metrics.time - metrics.effort / 18.0).abs() < 1e-12);
    assert!((metrics.program_level - 1.0 / metrics.difficulty).abs() < 1e-12);
    assert!((metrics.estimated_bugs - metrics.volume / 3000.0).abs() < 1e-12);
}

#[test]
fn zero_counts_produce_finite_values() {
    let empty = HalsteadMetrics::calculate(0, 0, 0, 0);
    assert_eq!(empty.vocabulary, 0);
    assert_eq!(empty.length, 0);
    assert_eq!(empty.estimated_length, 0.0);
    assert_eq!(empty.volume, 0.0);
    assert_eq!(empty.difficulty, 0.0);
    assert_eq!(empty.effort, 0.0);
    assert_eq!(empty.time, 0.0);
    assert_eq!(empty.program_level, 0.0);
    assert_eq!(empty.estimated_bugs, 0.0);
}
