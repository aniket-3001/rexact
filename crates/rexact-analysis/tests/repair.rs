//! Repair validity: every offered repair is proven equivalent, strictly
//! better, and also checked on short strings by the real engines.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use rexact_analysis::redos::{analyze, Class};
use rexact_analysis::repair::repair;
use rexact_analysis::{equiv, EquivOutcome, Options};
use rexact_core::Mode;
use rexact_syntax::{Dialect, Flags, Pattern};
use std::io::Write;
use std::process::Command;

fn es(p: &str) -> Pattern {
    Pattern::parse(p, Dialect::Ecma, Flags::none()).unwrap()
}
fn opts(mode: Mode) -> Options {
    Options {
        mode,
        ..Options::default()
    }
}

#[test]
fn nested_quantifier_is_repaired_and_proven() {
    // AC-25 in full mode: (a+)+$ -> a+$ is LINEAR.
    let r = repair(&es("(a+)+$"), &opts(Mode::Full)).unwrap();
    assert_eq!(r.original, Class::Exponential);
    let best = &r.repairs[0];
    // In full mode the $ is redundant, so the shorter + is also proven equivalent.
    assert!(best.text == "a+" || best.text == "a+$", "{}", best.text);
    assert_eq!(best.class, Class::Linear);
    let rule = r
        .repairs
        .iter()
        .find(|x| x.text == "a+$")
        .expect("rule-based repair present");
    assert!(rule.changes_captures && rule.origin.contains("nested"));
    // In search mode the same repair is the best equivalent one, and it is honestly POLYNOMIAL(2).
    let r = repair(&es("(a+)+$"), &opts(Mode::Search)).unwrap();
    assert_eq!(r.repairs[0].text, "a+$");
    assert_eq!(r.repairs[0].class, Class::Polynomial(2));
}

#[test]
fn every_repair_is_proven_strictly_better_and_engine_checked() {
    let cases = [
        "(a+)+$",
        "(a|a)*$",
        "(a*)*b",
        "^(a|aa)+$",
        "(x+x+)+y",
        "(\\w+\\s?)*$",
        "a*a*b",
        "(a|b|ab)*c",
        "^(?:a|a)+$",
        "(ab|ac)*d",
    ];
    let mut lines = Vec::new();
    let mut with_repair = 0;
    for p in cases {
        for mode in [Mode::Full, Mode::Search] {
            let o = opts(mode);
            let orig = es(p);
            let r = repair(&orig, &o).unwrap();
            for rep in &r.repairs {
                let cand = es(&rep.text);
                // Proven equivalent in the analysed mode ...
                let e = equiv(&orig, &cand, &o).unwrap();
                assert!(
                    matches!(e.outcome, EquivOutcome::Equivalent(_)),
                    "{p} -> {} ({mode:?})",
                    rep.text
                );
                // ... and strictly better by an independent run of the analysis.
                let c = analyze(&cand, &o).unwrap().class;
                assert!(
                    c.rank() < r.original.rank(),
                    "{p} -> {}: {c:?} vs {:?}",
                    rep.text,
                    r.original
                );
                assert_eq!(c, rep.class);
                if mode == Mode::Full {
                    let hex = |t: &str| {
                        t.chars()
                            .map(|c| format!("{:X}", c as u32))
                            .collect::<Vec<_>>()
                            .join(" ")
                    };
                    lines.push(format!("ecma\t{}\t{}", hex(p), hex(&rep.text)));
                }
            }
            if !r.repairs.is_empty() {
                with_repair += 1;
            }
        }
    }
    assert!(
        with_repair >= 8,
        "only {with_repair} (pattern, mode) pairs got a repair"
    );
    let path = std::env::temp_dir().join("rexact_repair_pairs.tsv");
    std::fs::File::create(&path)
        .unwrap()
        .write_all(lines.join("\n").as_bytes())
        .unwrap();
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let out = Command::new("python")
        .arg(format!("{root}/oracle/verify_pairs.py"))
        .arg(&path)
        .output()
        .expect("python");
    let report = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        !report.contains("FAIL") && report.contains("OK node"),
        "engines disagree with a repair:\n{report}"
    );
}

#[test]
fn no_repair_is_invented_for_linear_or_unfixable_patterns() {
    let r = repair(&es("^[a-z]+@[a-z]+\\.com$"), &opts(Mode::Full)).unwrap();
    assert_eq!(r.original, Class::Linear);
    assert!(r.repairs.is_empty() && r.notes.iter().any(|n| n.contains("already linear")));
    // A polynomial pattern whose every equivalent form is still polynomial in search mode.
    let r = repair(&es("a+b"), &opts(Mode::Search)).unwrap();
    assert!(r.repairs.is_empty(), "{:?}", r.repairs);
    assert!(r.wrapper.as_deref().unwrap().contains("timeout"));
}
