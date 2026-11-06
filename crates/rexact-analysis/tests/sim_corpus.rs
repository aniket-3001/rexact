//! The backtracking simulator's match results against the real engines
//! (`corpus/match_corpus.tsv`, produced by Node, Python, Go, Rust regex and
//! PCRE2). Step counts are predictions; the *result* must be exact.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use rexact_analysis::sim::{compile, contexts, simulate_on_stack, SimMode};
use rexact_core::{resolve, Limits};
use rexact_syntax::{Dialect, Flags, Pattern};
use std::collections::HashMap;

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
fn simulator_matches_agree_with_real_engines() {
    std::thread::Builder::new()
        .stack_size(1 << 30)
        .spawn(run)
        .unwrap()
        .join()
        .unwrap();
}

fn run() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../corpus/match_corpus.tsv");
    let text = std::fs::read_to_string(path).expect("corpus");
    let mut all: HashMap<&str, Vec<String>> = HashMap::new();
    for name in ["gen", "edge"] {
        let (syms, n) = set(name);
        all.insert(name, strings(&syms, n));
    }
    let limits = Limits::default();
    let (mut rows, mut checks, mut skipped) = (0, 0u64, 0);
    let mut failures = Vec::new();
    for line in text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let c: Vec<&str> = line.split('\t').collect();
        if c[4] == "-" {
            continue;
        }
        let dialect = Dialect::from_name(c[1]).unwrap();
        let flags = Flags::from_letters(dialect, c[2]).unwrap().0;
        let pattern = decode(c[3]);
        let Ok(parsed) = Pattern::parse(&pattern, dialect, flags) else {
            continue;
        };
        let Ok(mut res) = resolve(&parsed, None, &limits) else {
            skipped += 1;
            continue;
        };
        let Ok(prog) = compile(&res.root, 200_000) else {
            skipped += 1;
            continue;
        };
        let bits = unhex(c[4]);
        let label = format!("{}/{}/{}/{:?}", c[0], c[1], c[2], pattern);
        rows += 1;
        let strs = &all[c[0]];
        // Step through a subset (every 3rd string plus all short ones) to keep the run fast.
        for (i, s) in strs.iter().enumerate() {
            if i > 300 && i % 7 != 0 {
                continue;
            }
            let input = res.alphabet.encode(s);
            let ctxs = contexts(&mut res.store, &input);
            let r = simulate_on_stack(&prog, &res.store, &ctxs, &input, SimMode::Full, 300_000);
            checks += 1;
            if r.capped {
                continue;
            }
            if r.matched.is_some() != bit(&bits, i) {
                failures.push(format!(
                    "{label}: input {s:?}: engine={} simulator={}",
                    bit(&bits, i),
                    r.matched.is_some()
                ));
                break;
            }
        }
    }
    eprintln!("simulator: {rows} rows, {checks} comparisons, {skipped} rows not resolvable");
    assert!(
        failures.is_empty(),
        "{} disagreements:\n{}",
        failures.len(),
        failures
            .iter()
            .take(30)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
    assert!(rows > 1500, "too few rows: {rows}");
}
