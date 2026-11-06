//! Differential test (L3): accept/reject must agree with the real engines.
//!
//! `corpus/syntax_accept.tsv` is produced by `oracle/gen_syntax_corpus.py`
//! from Python `re` and Node `RegExp`; nothing in it comes from this parser
//! (RULE-13). Rules:
//! * engine rejects  -> the parser must reject;
//! * engine accepts  -> the parser must accept, or reject with an `RX-U…`
//!   code because the construct is deliberately unsupported (RULE-05).
//!
//! Intentional, documented gaps are listed in `KNOWN_GAPS`.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use rexact_syntax::{Dialect, Flags, Pattern};

/// (dialect, flags, pattern, reason). Engine rejects, parser accepts.
const KNOWN_GAPS: &[(&str, &str, &str, &str)] = &[];

fn decode(hex: &str) -> String {
    hex.split_whitespace()
        .map(|h| char::from_u32(u32::from_str_radix(h, 16).expect("hex")).expect("scalar"))
        .collect()
}

#[test]
#[allow(clippy::expect_used)]
fn parser_agrees_with_real_engines() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../corpus/syntax_accept.tsv"
    );
    let text = std::fs::read_to_string(path).expect("corpus readable");
    let (mut total, mut unsupported) = (0usize, 0usize);
    let mut failures: Vec<String> = Vec::new();
    for line in text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let cols: Vec<&str> = line.split('\t').collect();
        let dialect = Dialect::from_name(cols[0]).expect("dialect");
        let letters = cols[1];
        let engine_accepts = cols[2] == "1";
        let pattern = decode(cols.get(3).copied().unwrap_or(""));
        let flags = Flags::from_letters(dialect, letters).expect("flags").0;
        total += 1;
        let result = Pattern::parse(&pattern, dialect, flags);
        let label = format!("{}/{:?}/{:?}", cols[0], letters, pattern);
        match (engine_accepts, result) {
            (true, Ok(_)) => {}
            (true, Err(e)) if e.code().starts_with("RX-U") => unsupported += 1,
            (true, Err(e)) => failures.push(format!(
                "engine ACCEPTS, parser rejects {label}: {}",
                e.code()
            )),
            (false, Err(_)) => {}
            (false, Ok(_)) => {
                let known = KNOWN_GAPS
                    .iter()
                    .any(|(d, f, p, _)| *d == cols[0] && *f == letters && *p == pattern);
                if !known {
                    failures.push(format!("engine REJECTS, parser accepts {label}"));
                }
            }
        }
    }
    assert!(total > 100_000, "corpus unexpectedly small: {total}");
    if !failures.is_empty() {
        let shown: Vec<_> = failures.iter().take(60).cloned().collect();
        panic!(
            "{} disagreements out of {total} (showing {}):\n{}",
            failures.len(),
            shown.len(),
            shown.join("\n")
        );
    }
    eprintln!("{total} corpus rows agree; {unsupported} deliberately unsupported");
}
