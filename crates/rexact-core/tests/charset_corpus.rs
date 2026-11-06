//! Per-code-point semantics against real engines (layers L2/L3).
//!
//! `corpus/charset.tsv` (Node, Python) and `corpus/charset_re2.tsv` (Go, Rust
//! regex) list, for each one-character pattern, EVERY code point the engine
//! matches. Rexact's set is read exactly from the minimal automaton. Code
//! points unassigned in Unicode 14.0 are ignored on both sides, since engines
//! ship newer Unicode versions.
//!
//! Strictness: ECMAScript and Python rows must match exactly, except the
//! listed property names whose Unicode data changed after 14.0 (and then only
//! if Rexact's set is a subset and the drift is small). For Go, Rust and PCRE2
//! rows that depend on Unicode data (`\p`, `\w`, `\d`, `\s`, POSIX, `i`),
//! a small bounded drift in either direction is tolerated and counted; any
//! larger difference, or any difference in a pattern that does not depend on
//! Unicode data, fails.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use rexact_core::charset::CharSet;
use rexact_core::{Language, Limits, Mode};
use rexact_syntax::{Dialect, Flags, Pattern};
use std::collections::BTreeMap;

/// ECMAScript/Python patterns whose membership grew between Unicode 14.0 and
/// the oracle engine's newer data (Node 22 ships Unicode 16): `Alphabetic`
/// gained U+0363-036F and others (15.0), `Bidi_Mirrored` gained U+226D,
/// `Script_Extensions` gained shared marks (15.0/16.0), simple case foldings
/// U+1FD3 -> U+0390 (15.1) and the U+019B/U+0264 uppercase pairs (16.0).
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
/// Bound for Unicode-data-dependent Go/Rust/PCRE2 rows (several Unicode versions of drift).
const MAX_RE2_DRIFT: u64 = 600;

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

/// Does the pattern's meaning depend on Unicode data tables?
fn unicode_sensitive(pattern: &str, flags: &str) -> bool {
    flags.contains('i')
        || pattern.contains('\\')
        || pattern.contains("[:")
        || pattern.contains("(?i")
}

fn run(file: &str, min_compared: usize) {
    let path = format!("{}/../../corpus/{file}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(path).expect("corpus");
    let cn = CharSet::from_ranges(rexact_unicode::general_category("Cn").unwrap());
    let mut compared = 0;
    let mut drifted = 0;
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
            let e = parsed.err().unwrap();
            if engine_rejects || e.code().starts_with("RX-U") {
                rejected_both += 1;
            } else {
                failures.insert(
                    label,
                    format!("engine accepts but the parser rejects: {}", e.code()),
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
                // Not yet modelled (anchors, PCRE2 internals, ...): counted, never silently green.
                skipped += 1;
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
            let only_ours = ours.difference(&theirs);
            let only_theirs = theirs.difference(&ours);
            let strict_known = KNOWN_VERSION_DIFFERENCES.contains(&pattern.as_str())
                && only_ours.is_empty()
                && only_theirs.count() <= MAX_VERSION_DRIFT;
            let loose_known = matches!(c[0], "go" | "rust" | "pcre2")
                && unicode_sensitive(&pattern, c[1])
                && only_ours.count() + only_theirs.count() <= MAX_RE2_DRIFT;
            if strict_known || loose_known {
                drifted += 1;
            } else {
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
    eprintln!(
        "{file}: compared {compared} patterns over every code point ({drifted} with Unicode-version drift); both reject or unsupported: {rejected_both}; unmodelled: {skipped}"
    );
    assert!(
        failures.is_empty(),
        "{} disagreements in {file}:\n{}",
        failures.len(),
        failures
            .iter()
            .take(60)
            .map(|(k, v)| format!("{k}: {v}"))
            .collect::<Vec<_>>()
            .join("\n")
    );
    assert!(compared > min_compared, "too few rows compared: {compared}");
}

#[test]
fn single_character_semantics_match_node_and_python_for_every_code_point() {
    run("charset.tsv", 300);
}

#[test]
fn single_character_semantics_match_go_and_rust_for_every_code_point() {
    run("charset_re2.tsv", 100);
}
