//! ReDoS classification (layer: classification corpus + false-positive control).
//! Expected classes are derived by hand from the structure of each pattern
//! (nested unbounded quantifiers over overlapping alternatives, chained
//! overlapping loops) and cross-checked against measured engine behaviour by
//! `oracle/verify_redos.py`.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use rexact_analysis::redos::{analyze, Class};
use rexact_analysis::Options;
use rexact_core::Mode;
use rexact_syntax::{Dialect, Flags, Pattern};

fn class(p: &str, mode: Mode) -> (Class, Option<String>) {
    let pat = Pattern::parse(p, Dialect::Ecma, Flags::none()).unwrap();
    let r = analyze(
        &pat,
        &Options {
            mode,
            ..Options::default()
        },
    )
    .unwrap();
    let hl = r
        .span
        .map(|(a, b)| p.chars().skip(a).take(b - a).collect::<String>());
    (r.class, hl)
}

#[test]
fn classification_corpus() {
    use Class::*;
    // (pattern, mode, expected class, expected highlighted text)
    let cases: &[(&str, Mode, Class, Option<&str>)] = &[
        ("(a+)+$", Mode::Search, Exponential, Some("(a+)+")),
        ("(a+)+$", Mode::Full, Exponential, Some("(a+)+")),
        ("(a|a)*$", Mode::Full, Exponential, Some("(a|a)*")),
        ("(a*)*b", Mode::Full, Exponential, Some("(a*)*")),
        (
            "(\\w+\\s?)*$",
            Mode::Search,
            Exponential,
            Some("(\\w+\\s?)*"),
        ),
        ("(x+x+)+y", Mode::Search, Exponential, Some("(x+x+)+")),
        ("^(a|aa)+$", Mode::Search, Exponential, Some("(a|aa)+")),
        ("^(a|b|ab)*$", Mode::Full, Exponential, Some("(a|b|ab)*")),
        ("a*a*b", Mode::Full, Polynomial(2), None),
        ("a*a*b", Mode::Search, Polynomial(3), None),
        ("a*a*a*b", Mode::Full, Polynomial(3), None),
        ("^a*a*a*a*b", Mode::Search, Polynomial(4), None),
        ("a+b", Mode::Search, Polynomial(2), None),
        ("\\s+$", Mode::Search, Polynomial(2), None),
    ];
    for (p, mode, want, hl) in cases {
        let (got, span) = class(p, *mode);
        assert_eq!(&got, want, "{p} {mode:?}");
        if let Some(h) = hl {
            assert_eq!(span.as_deref(), Some(*h), "{p} highlight");
        }
    }
}

#[test]
fn safe_patterns_are_linear_no_false_positives() {
    for (p, mode) in [
        ("^[a-z]+@[a-z]+\\.com$", Mode::Search),
        ("^[a-z]+@[a-z]+\\.com$", Mode::Full),
        ("(ab)*c", Mode::Full),
        ("^(?:ab|cd)*$", Mode::Search),
        ("^\\d{3}-\\d{4}$", Mode::Full),
        ("^(a|b)*c$", Mode::Full),
        ("^[^,]*,[^,]*$", Mode::Full),
        ("(a+)+", Mode::Search), // matches immediately: no input makes it fail
        ("^(\\d+)(\\.\\d+)?$", Mode::Full),
        ("^a?a?a?$", Mode::Full),
        ("x{2,5}y", Mode::Full),
    ] {
        let (got, _) = class(p, mode);
        assert_eq!(got, Class::Linear, "{p} {mode:?}");
    }
}

#[test]
fn attack_inputs_make_the_simulator_grow_as_predicted() {
    let pat = Pattern::parse("(a+)+$", Dialect::Ecma, Flags::none()).unwrap();
    let r = analyze(
        &pat,
        &Options {
            mode: Mode::Search,
            ..Options::default()
        },
    )
    .unwrap();
    let attack = r.attack.expect("attack");
    assert!(
        !attack.pump.is_empty() && attack.pump.iter().all(|&c| c == 97),
        "{:?}",
        attack
    );
    assert_eq!(attack.suffix.len(), 1);
    // Each extra repetition roughly doubles the work: exponential, not polynomial.
    let steps = |n| {
        rexact_analysis::redos::predict(
            &pat,
            &attack,
            n,
            &Options {
                mode: Mode::Search,
                ..Options::default()
            },
            100_000_000,
        )
        .unwrap()
        .0
    };
    let (s2, s3, s4) = (steps(10), steps(14), steps(18));
    assert!(
        s3 as f64 / s2 as f64 > 8.0 && s4 as f64 / s3 as f64 > 8.0,
        "{s2} {s3} {s4}"
    );
}
