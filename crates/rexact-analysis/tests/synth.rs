//! Printer, diff, simplify, explain, trace, export, dialects, lint (M7).
//! Synthesised patterns are checked by the prover AND by the real engines.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use rexact_analysis::dialects::{dialects, Basis};
use rexact_analysis::explain::{explain, export, trace, Export};
use rexact_analysis::synth::{diff, simplify};
use rexact_analysis::{prepare, Options};
use rexact_core::{Language, Mode};
use rexact_syntax::{Dialect, Flags, Pattern};
use std::io::Write;
use std::process::Command;

fn pat(d: Dialect, p: &str) -> Pattern {
    Pattern::parse(p, d, Flags::none()).unwrap()
}
fn es(p: &str) -> Pattern {
    pat(Dialect::Ecma, p)
}

const CASES: &[&str] = &[
    "a",
    "a*",
    "a+",
    "(a|b)*",
    "(a*b*)*",
    "(a|b)*abb",
    "[ab]{2,3}",
    "a{3}b?",
    "(ab|a)(c|bc)",
    "[^a]",
    "\\d+",
    "a|b|c",
    "(a+)+",
    "(?:ab)*",
    "a.c",
    "[a-c]{2}x",
    "x*y*z*",
    "(|a)b",
    "a?b?c?",
    "(a|ab)(c|bc)",
    "[]",
    "()",
    "b*(ab*a)*b*",
    "\\w+\\s?",
    "(a{2}){2}",
    "é+",
    "\\n",
    "a\\.b",
    "[\\-\\]]",
    "^a$",
    "\\ba",
    "(?=a)a",
    "a(?!b).?",
    "(?<=a)b",
];

#[test]
fn synthesised_patterns_are_proven_and_confirmed_by_real_engines() {
    let mut lines = Vec::new();
    let mut shown = 0;
    for &p in CASES {
        // diff against the empty language: A - {} = A, so the region pattern is a synthesis of A.
        let d = diff(
            &es(p),
            &es("[]"),
            Dialect::Ecma,
            Flags::none(),
            3,
            &Options::default(),
        )
        .unwrap();
        let s = d
            .a_minus_b
            .pattern
            .clone()
            .unwrap_or_else(|c| panic!("{p}: no proven pattern ({c:?})"));
        if d.a_minus_b.empty {
            continue;
        }
        shown += 1;
        let hex = |t: &str| {
            if t.is_empty() {
                "E".to_string()
            } else {
                t.chars()
                    .map(|c| format!("{:X}", c as u32))
                    .collect::<Vec<_>>()
                    .join(" ")
            }
        };
        // The original, read as a full-match language, is only comparable in the engines when it has no anchors/lookaround.
        if !p.contains('^') && !p.contains('$') && !p.contains("\\b") && !p.contains("(?") {
            lines.push(format!("ecma\t{}\t{}", hex(p), hex(&s)));
            // The same text means something different in Python for these constructs.
            let dialect_sensitive = ["\\w", "\\d", "\\s", "a.c"].iter().any(|k| p.contains(k));
            if !dialect_sensitive {
                lines.push(format!("python\t{}\t{}", hex(p), hex(&s)));
            }
        }
        // Asking for another dialect gives a pattern that dialect accepts and that is proven equal.
        for dialect in [Dialect::Python, Dialect::Go, Dialect::Rust] {
            let other = diff(
                &es(p),
                &es("[]"),
                dialect,
                Flags::none(),
                1,
                &Options::default(),
            )
            .unwrap();
            other
                .a_minus_b
                .pattern
                .unwrap_or_else(|c| panic!("{dialect:?} {p}: no proven pattern ({c:?})"));
        }
    }
    assert!(shown > 25);
    let path = std::env::temp_dir().join("rexact_pairs.tsv");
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
        !report.contains("FAIL"),
        "engines disagree with the synthesised pattern:\n{report}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        report.contains("OK python") && report.contains("OK node"),
        "{report}"
    );
}

#[test]
fn ac_diff_examples_and_patterns() {
    let d = diff(
        &es("a*"),
        &es("a+"),
        Dialect::Ecma,
        Flags::none(),
        3,
        &Options::default(),
    )
    .unwrap();
    assert!(d.b_minus_a.empty);
    assert_eq!(d.a_minus_b.examples.len(), 1);
    assert_eq!(d.a_minus_b.examples[0].symbols, Vec::<u32>::new());
    assert_eq!(d.a_minus_b.pattern.as_deref(), Ok(""));
    let d = diff(
        &es("[ab]+"),
        &es("[bc]+"),
        Dialect::Ecma,
        Flags::none(),
        4,
        &Options::default(),
    )
    .unwrap();
    assert_eq!(d.a_minus_b.pattern.as_deref(), Ok("b*a[ab]*"));
    assert!(d
        .a_minus_b
        .examples
        .iter()
        .all(|w| w.symbols.contains(&('a' as u32))));
}

#[test]
fn simplify_proves_or_declines() {
    let o = Options::default();
    let r = simplify(&es("(a|b)(a|b)*"), Dialect::Ecma, Flags::none(), &o).unwrap();
    assert_eq!(r.simplified.as_deref(), Some("[ab]+"));
    let r = simplify(&es("a"), Dialect::Ecma, Flags::none(), &o).unwrap();
    assert!(r.simplified.is_none() && r.reason.contains("not fewer"));
    let r = simplify(&es("(a+)+"), Dialect::Ecma, Flags::none(), &o).unwrap();
    assert_eq!(r.simplified.as_deref(), Some("a+"));
    // Every offered pattern is itself equivalent (belt and braces on top of the internal proof).
    for p in ["(a|b)*abb|(a|b)*abb", "x*xx*", "(ab|ab)*", "(a|aa)+"] {
        let r = simplify(&es(p), Dialect::Ecma, Flags::none(), &o).unwrap();
        if let Some(s) = r.simplified {
            let e = rexact_analysis::equiv(&es(p), &es(&s), &o).unwrap();
            assert!(
                matches!(e.outcome, rexact_analysis::EquivOutcome::Equivalent(_)),
                "{p} -> {s}"
            );
        }
    }
}

#[test]
fn explain_names_every_part_and_reports_automaton_size() {
    let e = explain(&es("^[A-Z][a-z]+(?: [A-Z][a-z]+)*$"), &Options::default()).unwrap();
    assert!(e.summary.contains("start of the input") && e.summary.contains("end of the input"));
    let texts: Vec<&str> = e.tokens.iter().map(|t| t.text.as_str()).collect();
    assert!(
        texts.contains(&"[A-Z]")
            && texts.contains(&"[a-z]+")
            && texts.contains(&"^")
            && texts.contains(&"$")
    );
    assert_eq!((e.min_states, e.classes), (4, 4));
}

#[test]
fn trace_reports_failure_position_and_acceptance() {
    let src = es("ab*c");
    let t = trace(&src, "abbd", &Options::default()).unwrap();
    assert!(!t.accepted);
    assert_eq!((t.failed_at, t.steps.len()), (Some(3), 4));
    assert!(t.steps[3].dead && !t.steps[2].dead);
    let t = trace(&src, "abbc", &Options::default()).unwrap();
    assert!(t.accepted && t.failed_at.is_none());
    let t = trace(&src, "ab", &Options::default()).unwrap();
    assert!(!t.accepted && t.failed_at.is_none()); // ends too early
                                                   // Anchored patterns trace with context.
    let t = trace(&es("^a$"), "a", &Options::default()).unwrap();
    assert!(t.accepted);
}

#[test]
fn export_formats_and_truncation() {
    let p = es("(a|b)*abb");
    let mut prep = prepare(&[&p], &Options::default()).unwrap();
    let root = prep.roots[0];
    let m = rexact_core::minimal_of_term(
        &mut prep.store,
        root,
        prep.alphabet,
        &Options::default().limits,
    )
    .unwrap();
    let (dot, note) = export(&m, Export::Dot, 60);
    assert!(
        note.is_none()
            && dot.starts_with("digraph")
            && dot.contains("doublecircle")
            && dot.contains("->")
    );
    let (mm, _) = export(&m, Export::Mermaid, 60);
    assert!(mm.starts_with("stateDiagram-v2"));
    let (svg, _) = export(&m, Export::Svg, 60);
    assert!(
        svg.starts_with("<svg") && svg.trim_end().ends_with("</svg>") && svg.contains("<circle")
    );
    let (js, _) = export(&m, Export::Json, 60);
    assert!(
        js.contains("\"total_states\":4") || js.contains("\"total_states\":5"),
        "{js}"
    );
    let (_, note) = export(&m, Export::Dot, 2);
    assert!(note.unwrap().contains("showing 2 of"));
}

#[test]
fn dialects_report_the_documented_divergences() {
    let o = Options {
        mode: Mode::Search,
        ..Options::default()
    };
    // AC-16: \w is ASCII in ECMAScript, Unicode in Python and Rust.
    let r = dialects("^\\w+$", "", &o);
    assert!(r
        .divergences
        .iter()
        .any(|d| d.a.contains(&"ecma+u".to_string())
            && d.b.contains(&"python".to_string())
            && d.cause.contains("\\w")));
    // AC-18: `$` before a trailing newline.
    let r = dialects("foo$", "", &o);
    let d = r
        .divergences
        .iter()
        .find(|d| d.input == "foo\n")
        .expect("foo\\n divergence");
    assert!(d.cause.contains("trailing newline"));
    // AC-17: the dot and the dot-all flag.
    assert!(!dialects("a.b", "", &o).divergences.is_empty());
    let all = dialects("a.b", "s", &o);
    assert!(
        all.divergences.iter().all(|d| !d.input.contains('\n')),
        "{:?}",
        all.divergences.iter().map(|d| &d.input).collect::<Vec<_>>()
    );
    // AC-19: UTF-16 versus Unicode.
    let r = dialects("^.$", "", &o);
    assert!(r
        .divergences
        .iter()
        .any(|d| d.input == "\u{1F600}" && d.basis == Basis::Search));
    // Equal everywhere: no divergence among comparable readings.
    let r = dialects("abc", "", &o);
    assert!(r.divergences.is_empty());
    // Unsupported readings are listed, not silently dropped.
    let r = dialects("(a)\\1", "", &o);
    assert!(!r.rejected.is_empty() && r.groups.is_empty());
}

#[test]
fn lang_still_matches_after_synthesis() {
    // Sanity: the language of the synthesised pattern matches what the original matches.
    let d = diff(
        &es("(ab|a)(c|bc)"),
        &es("[]"),
        Dialect::Ecma,
        Flags::none(),
        3,
        &Options::default(),
    )
    .unwrap();
    let s = d.a_minus_b.pattern.unwrap();
    let mut l = Language::compile(&es(&s), None, Mode::Full, &Options::default().limits).unwrap();
    assert!(l.matches("abbc").unwrap() && l.matches("ac").unwrap() && !l.matches("abc ").unwrap());
}
