//! Per-code-point semantics against real engines (layers L2/L3).
//!
//! `corpus/charset.tsv` (from `oracle/gen_charset_corpus.py`) lists, for each
//! one-character pattern, EVERY code point the engine matches (Node RegExp,
//! Python re). Rexact's set is read exactly from the minimal automaton. Code
//! points unassigned in Unicode 14.0 are ignored on both sides, since engines
//! ship different Unicode versions; every other difference fails the test
//! unless it is listed in `KNOWN_VERSION_DIFFERENCES` with its reason.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use rexact_core::charset::CharSet;
use rexact_core::{Language, Limits, Mode};
use rexact_syntax::{Dialect, Flags, Pattern};
use std::collections::BTreeMap;

/// Patterns whose membership grew between Unicode 14.0 (pinned here) and the
/// newer data in the oracle engine (Node 22 ships Unicode 16). The rule is
/// strict: Rexact's set must be a SUBSET of the engine's and the engine may
/// add at most `MAX_VERSION_DRIFT` code points; anything else still fails.
/// Reasons: `Alphabetic` gained U+0363-036F and others (15.0), `Bidi_Mirrored`
/// gained U+226D, `Script_Extensions` gained shared marks (15.0/16.0), simple
/// case foldings U+1FD3 -> U+0390 (15.1) and U+019B/U+0264 uppercase pairs (16.0).
const KNOWN_VERSION_DIFFERENCES: &[&str] = &[
    "\\p{Alphabetic}",
    "\\p{Alpha}",
    "\\p{Bidi_Mirrored}",
    "\\p{Script_Extensions=Latin}",
    "\\p{scx=Greek}",
    "\\p{Lu}",
    "\\p{gc=Lu}",
    "\\p{Uppercase}",
    "[\\p{Lu}\\p{Nd}]",
    "\u{390}",
];
const MAX_VERSION_DRIFT: u64 = 64;

fn decode(hex: &str) -> String {
    hex.split_whitespace()
        .map(|h| char::from_u32(u32::from_str_radix(h, 16).unwrap()).unwrap())
        .collect()
}

fn parse_ranges(s: &str) -> CharSet {
    if s == "-" || s.is_empty() {
        return CharSet::empty();
    }
    CharSet::from_ranges(s.split_whitespace().map(|r| match r.split_once('-') {
        Some((a, b)) => (
            u32::from_str_radix(a, 16).unwrap(),
            u32::from_str_radix(b, 16).unwrap(),
        ),
        None => {
            let c = u32::from_str_radix(r, 16).unwrap();
            (c, c)
        }
    }))
}

fn show(s: &CharSet, limit: usize) -> String {
    let mut out: Vec<String> = Vec::new();
    for &(a, b) in s.ranges().iter().take(limit) {
        out.push(if a == b {
            format!("{a:X}")
        } else {
            format!("{a:X}-{b:X}")
        });
    }
    if s.ranges().len() > limit {
        out.push(format!("... ({} ranges)", s.ranges().len()));
    }
    out.join(" ")
}

#[test]
fn single_character_semantics_match_node_and_python_for_every_code_point() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../corpus/charset.tsv");
    let text = std::fs::read_to_string(path).expect("corpus");
    let cn = CharSet::from_ranges(rexact_unicode::general_category("Cn").unwrap());
    let mut compared = 0;
    let mut failures: BTreeMap<String, String> = BTreeMap::new();
    let (mut rejected_both, mut skipped) = (0, 0);

    for line in text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let c: Vec<&str> = line.split('\t').collect();
        let dialect = Dialect::from_name(c[0]).unwrap();
        let flags = Flags::from_letters(dialect, c[1]).unwrap().0;
        let pattern = decode(c[2]);
        let label = format!("{}/{}/{}", c[0], c[1], pattern.escape_default());
        let engine_rejects = c[3] == "-";
        let parsed = Pattern::parse(&pattern, dialect, flags);
        let Ok(parsed) = parsed else {
            if engine_rejects {
                rejected_both += 1;
            } else {
                failures.insert(
                    label,
                    format!(
                        "engine accepts but the parser rejects: {}",
                        parsed.err().unwrap().code()
                    ),
                );
            }
            continue;
        };
        if engine_rejects {
            failures.insert(label, "engine rejects but the parser accepts".into());
            continue;
        }
        let lang = Language::compile(&parsed, None, Mode::Full, &Limits::default());
        let mut lang = match lang {
            Ok(l) => l,
            Err(e) if e.code() == "RX-U007" => {
                skipped += 1;
                failures.insert(label, format!("unexpectedly unmodelled: {e}"));
                continue;
            }
            Err(e) => {
                failures.insert(label, format!("compile error: {e}"));
                continue;
            }
        };
        let m = lang.minimal().unwrap();
        // The set of single characters accepted: classes whose one-step state accepts.
        let mut ours = CharSet::empty();
        for (i, class) in m.classes().iter().enumerate() {
            if m.is_accepting(m.next(0, i)) {
                ours = ours.union(class);
            }
        }
        let ours = ours.difference(&cn);
        let theirs = parse_ranges(c[3]).difference(&cn);
        compared += 1;
        if ours != theirs {
            let known = KNOWN_VERSION_DIFFERENCES.contains(&pattern.as_str())
                && ours.difference(&theirs).is_empty()
                && theirs.difference(&ours).count() <= MAX_VERSION_DRIFT;
            if !known {
                let only_ours = ours.difference(&theirs);
                let only_theirs = theirs.difference(&ours);
                failures.insert(
                    label,
                    format!(
                        "only Rexact ({}): {} | only engine ({}): {}",
                        only_ours.count(),
                        show(&only_ours, 6),
                        only_theirs.count(),
                        show(&only_theirs, 6)
                    ),
                );
            }
        }
    }
    eprintln!("compared {compared} patterns over every code point; both reject: {rejected_both}; skipped: {skipped}");
    assert!(
        failures.is_empty(),
        "{} disagreements:\n{}",
        failures.len(),
        failures
            .iter()
            .take(60)
            .map(|(k, v)| format!("{k}: {v}"))
            .collect::<Vec<_>>()
            .join("\n")
    );
    assert!(compared > 300, "too few rows compared: {compared}");
}
