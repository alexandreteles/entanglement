use clap::Parser;

use crate::cli::{Cli, Command};
use crate::metrics::selection::{Metric, Selection};

#[test]
fn cli_accepts_repeated_and_comma_delimited_metrics() {
    let args = Cli::try_parse_from([
        "entanglement",
        "--metrics",
        "cc,density",
        "--metrics",
        "cognitive,maintainability",
        "file",
        "src/main.rs",
    ])
    .unwrap();

    assert_eq!(
        args.metrics,
        [Metric::Cc, Metric::Density, Metric::Cogc, Metric::Mi]
    );
    assert!(matches!(args.command, Command::File { .. }));

    for (alias, expected) in [
        ("cyclomatic", Metric::Cc),
        ("cyclomatic-complexity", Metric::Cc),
        ("cyclomatic-density", Metric::Density),
        ("cognitive", Metric::Cogc),
        ("cognitive-complexity", Metric::Cogc),
        ("maintainability", Metric::Mi),
        ("maintainability-index", Metric::Mi),
    ] {
        let args = Cli::try_parse_from(["entanglement", "--metrics", alias, "file", "src/main.rs"])
            .unwrap();
        assert_eq!(args.metrics, [expected], "alias {alias}");
    }
}

#[test]
fn cli_defaults_to_all_and_rejects_empty_or_unknown_values() {
    let args = Cli::try_parse_from(["entanglement", "file", "src/main.rs"]).unwrap();
    assert_eq!(args.metrics, [Metric::All]);

    assert!(Cli::try_parse_from(["entanglement", "--metrics", "", "file", "src/main.rs"]).is_err());
    assert!(
        Cli::try_parse_from([
            "entanglement",
            "--metrics",
            "nloc,unknown",
            "file",
            "src/main.rs"
        ])
        .is_err()
    );
}

#[test]
fn selection_tracks_direct_metrics_and_dependencies() {
    let nloc = Selection::new(&[Metric::Nloc]);
    assert!(nloc.includes(Metric::Nloc));
    assert!(!nloc.includes(Metric::Cc));
    assert!(!nloc.needs_cc());
    assert!(!nloc.needs_halstead());
    assert!(!nloc.needs_resolution());

    let derived = Selection::new(&[Metric::Density, Metric::Mi]);
    assert!(derived.needs_cc());
    assert!(derived.needs_halstead());
    assert!(derived.needs_density());
    assert!(derived.needs_mi());
    assert!(!derived.needs_resolution());
    assert!(!derived.includes(Metric::Cc));
    assert!(!derived.includes(Metric::Halstead));

    assert!(Selection::new(&[Metric::Cogc]).needs_resolution());
    assert!(Selection::new(&[Metric::Structure]).needs_resolution());
    assert!(!Selection::new(&[Metric::Cc, Metric::Halstead]).needs_resolution());

    let all = Selection::new(&[Metric::All]);
    assert!(all.includes(Metric::All));
    assert!(all.needs_cognitive());
    assert!(all.needs_resolution());
    assert!(!all.includes_halstead_tokens());
    assert!(all.with_halstead_tokens(true).includes_halstead_tokens());
    assert!(!nloc.with_halstead_tokens(true).includes_halstead_tokens());
    assert_eq!(Selection::default(), all);
}

#[test]
fn cli_gates_halstead_tokens_behind_opt_in_flag() {
    let default_args = Cli::try_parse_from(["entanglement", "file", "src/main.rs"]).unwrap();
    assert!(!default_args.halstead_tokens);

    let before =
        Cli::try_parse_from(["entanglement", "--halstead-tokens", "file", "src/main.rs"]).unwrap();
    assert!(before.halstead_tokens);

    let after = Cli::try_parse_from([
        "entanglement",
        "repo",
        ".",
        "--halstead-tokens",
        "--format",
        "json",
    ])
    .unwrap();
    assert!(after.halstead_tokens);
}
