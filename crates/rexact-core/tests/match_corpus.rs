//! M2 exit check: matching agrees with the real engines on the enumeration
//! corpus (layers L2 + L3).
//!
//! `corpus/match_corpus.tsv` comes from `oracle/gen_match_corpus.py`: Node
//! `RegExp` and Python `re` decided membership of every string up to a short
//! length over two small alphabets. Nothing in it comes from this code
//! (RULE-13). Rows our lowering rejects with `RX-U007` (not yet modelled) are
//! counted and skipped, never silently passed.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use rexact_core::{Alphabet, Language, Limits, Mode};
use rexact_syntax::{Dialect, Flags, Pattern};
use std::collections::HashMap;

/// (symbols, max length) per enumeration set; must match the generator.
fn set(name: &str) -> (Vec<&'static str>, usize) {
    match name {
        "gen" => (
            vec!["a", "b", "c", "\u{e9}", "\n", "1", " ", "\u{1F600}"],
            4,
        ),
        "edge" => (
            vec![
                "0", "9", "/", ":", "_", "A", "@", "[", "z", "`", "\u{a0}", "\r", "\u{2028}",
                "\u{2029}", "\u{85}", "\u{feff}",
            ],
            3,
        ),
        other => panic!("unknown set {other}"),
    }
}

fn strings(symbols: &[&str], maxlen: usize) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut layer = vec![String::new()];
    for _ in 0..maxlen {
        let mut next = Vec::new();
        for s in &layer {
            for sym in symbols {
                next.push(format!("{s}{sym}"));
            }
        }
        out.extend(next.iter().cloned());
        layer = next;
    }
    out
}

fn decode(hex: &str) -> String {
    hex.split_whitespace()
        .map(|h| char::from_u32(u32::from_str_radix(h, 16).unwrap()).unwrap())
        .collect()
}

fn bit(bytes: &[u8], i: usize) -> bool {
    bytes[i / 8] >> (i % 8) & 1 == 1
}

fn unhex(h: &str) -> Vec<u8> {
    (0..h.len() / 2)
        .map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

#[test]
fn matching_agrees_with_node_and_python_on_every_short_string() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../corpus/match_corpus.tsv");
    let text = std::fs::read_to_string(path).expect("corpus readable");
    let mut all: HashMap<&str, Vec<String>> = HashMap::new();
    for name in ["gen", "edge"] {
        let (syms, n) = set(name);
        all.insert(name, strings(&syms, n));
    }
    assert_eq!((all["gen"].len(), all["edge"].len()), (4681, 4369));
    let limits = Limits::default();
    let (mut compared, mut skipped_u, mut skipped_engine, mut checks) = (0, 0, 0, 0u64);
    let mut failures = Vec::new();

    for line in text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let c: Vec<&str> = line.split('\t').collect();
        let strs = &all[c[0]];
        let dialect = Dialect::from_name(c[1]).unwrap();
        let flags = Flags::from_letters(dialect, c[2]).unwrap().0;
        let pattern = decode(c[3]);
        if c[4] == "-" {
            skipped_engine += 1;
            continue;
        }
        let bits = unhex(c[4]);
        let label = format!("{}/{}/{}/{:?}", c[0], c[1], c[2], pattern);

        let parsed = match Pattern::parse(&pattern, dialect, flags) {
            Ok(p) => p,
            Err(e) => {
                failures.push(format!(
                    "{label}: engine accepts, parser rejects: {}",
                    e.code()
                ));
                continue;
            }
        };
        let mut lang = match Language::compile(&parsed, None, Mode::Full, &limits) {
            Ok(l) => l,
            Err(e) if e.code() == "RX-U007" || e.code() == "RX-U005" => {
                skipped_u += 1;
                continue;
            }
            Err(e) => {
                failures.push(format!("{label}: compile failed: {e}"));
                continue;
            }
        };
        let min = lang.minimal().expect("minimise");
        let alphabet: Alphabet = lang.alphabet();
        compared += 1;
        for (i, s) in strs.iter().enumerate() {
            let expected = bit(&bits, i);
            let got = lang.matches(s).expect("match");
            let got_min = min.accepts(&alphabet.encode(s));
            checks += 2;
            if got != expected || got_min != expected {
                failures.push(format!(
                    "{label}: input {s:?}: engine={expected} lazy-dfa={got} minimal-dfa={got_min}"
                ));
                break; // one report per pattern is enough
            }
        }
    }
    eprintln!(
        "compared {compared} rows, {checks} membership checks; skipped {skipped_u} unmodelled (RX-U007), {skipped_engine} rejected by the engine"
    );
    assert!(
        failures.is_empty(),
        "{} disagreements:\n{}",
        failures.len(),
        failures
            .iter()
            .take(40)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
    assert!(compared > 600, "too few rows compared: {compared}");
}
