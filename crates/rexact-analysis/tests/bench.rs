//! Benchmarks (run with `cargo test -p rexact-analysis --release --test bench -- --ignored --nocapture`).
//! Each prints a wall time; the non-ignored test asserts generous ceilings so a gross regression fails the gate.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use rexact_analysis::redos::analyze;
use rexact_analysis::{equiv, EquivOutcome, Options};
use rexact_core::Mode;
use rexact_syntax::{Dialect, Flags, Pattern};
use std::time::Instant;

fn p(s: &str) -> Pattern {
    Pattern::parse(s, Dialect::Ecma, Flags::none()).unwrap()
}

fn timed<R>(label: &str, f: impl FnOnce() -> R) -> (R, f64) {
    let t = Instant::now();
    let r = f();
    let s = t.elapsed().as_secs_f64();
    println!("{label}: {:.1} ms", s * 1000.0);
    (r, s)
}

fn run_all(scale: f64) {
    let o = Options::default();
    let (r, s) = timed("equiv (a|b)* vs (a*b*)*", || {
        equiv(&p("(a|b)*"), &p("(a*b*)*"), &o).unwrap()
    });
    assert!(matches!(r.outcome, EquivOutcome::Equivalent(_)));
    assert!(s < 2.0 * scale);
    let (_, s) = timed("equiv a{200} vs a{200}|a{200}", || {
        equiv(&p("a{200}"), &p("a{200}|a{200}"), &o).unwrap()
    });
    assert!(s < 5.0 * scale);
    let (_, s) = timed("equiv unicode letters+digits vs word", || {
        let u = |t: &str| {
            Pattern::parse(
                t,
                Dialect::Ecma,
                Flags::from_letters(Dialect::Ecma, "u").unwrap().0,
            )
            .unwrap()
        };
        equiv(&u(r"[\p{L}\p{N}_]+"), &u(r"\w+"), &o).unwrap()
    });
    assert!(s < 10.0 * scale);
    let so = Options {
        mode: Mode::Search,
        ..Options::default()
    };
    let (_, s) = timed("redos (a+)+$", || analyze(&p("(a+)+$"), &so).unwrap());
    assert!(s < 5.0 * scale);
    let (_, s) = timed("redos a*a*a*a*b", || analyze(&p("a*a*a*a*b"), &so).unwrap());
    assert!(s < 10.0 * scale);
}

/// Loose ceilings for debug builds in the gate.
#[test]
fn nothing_is_grossly_slow() {
    run_all(20.0);
}

#[test]
#[ignore]
fn report() {
    run_all(1.0);
}
