//! Equivalence verdicts against real engines (layers L2 + L3).
//!
//! `corpus/equiv_pairs.tsv` (from `oracle/gen_equiv_corpus.py`) records, for
//! 600 pattern pairs, the shortlex-first string up to length 6 over {a,b,c,d}
//! on which Python `re` / Node `RegExp` disagree. Rules checked here:
//! * a difference exists in the corpus  => NOT EQUIVALENT with a counterexample
//!   no later than that string in shortlex order;
//! * no difference in the corpus        => EQUIVALENT, or NOT EQUIVALENT with a
//!   counterexample outside the enumerated domain;
//! * every counterexample is re-confirmed by the real engines through
//!   `oracle/verify_cex.py` (skipped, and reported, if an engine is missing).

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use rexact_analysis::{equiv, EquivOutcome, Options, Side};
use rexact_syntax::{Dialect, Flags, Pattern};
use std::io::Write;
use std::process::Command;

fn decode(hex: &str) -> Vec<u32> {
    if hex == "E" {
        return Vec::new();
    }
    hex.split_whitespace()
        .map(|h| u32::from_str_radix(h, 16).unwrap())
        .collect()
}
fn to_string(cps: &[u32]) -> String {
    cps.iter().map(|&c| char::from_u32(c).unwrap()).collect()
}

fn check_file(name: &str) {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let text = std::fs::read_to_string(format!("{root}/corpus/{name}")).expect("corpus");
    let (mut eq, mut ne_in, mut ne_out) = (0, 0, 0);
    let mut cex_lines: Vec<String> = Vec::new();
    let mut failures: Vec<String> = Vec::new();

    for line in text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let c: Vec<&str> = line.split('\t').collect();
        let dialect = Dialect::from_name(c[0]).unwrap();
        let (pa, pb) = (to_string(&decode(c[1])), to_string(&decode(c[2])));
        let label = format!("{} {:?} vs {:?}", c[0], pa, pb);
        let a = Pattern::parse(&pa, dialect, Flags::none()).unwrap();
        let b = Pattern::parse(&pb, dialect, Flags::none()).unwrap();
        let r = match equiv(&a, &b, &Options::default()) {
            Ok(r) => r,
            Err(e) if e.code() == "RX-U005" => {
                // Deliberately unsupported (lookbehind containing anchors): rejected, never approximated.
                continue;
            }
            Err(e) => {
                failures.push(format!("{label}: {e}"));
                continue;
            }
        };
        let first_diff = (c[3] != "-").then(|| decode(c[3]));
        match (r.outcome, first_diff) {
            (EquivOutcome::Equivalent(_), None) => eq += 1,
            (EquivOutcome::Equivalent(_), Some(w)) => failures.push(format!(
                "{label}: reported EQUIVALENT but engines differ on {w:?}"
            )),
            (
                EquivOutcome::NotEquivalent {
                    witness,
                    accepted_by,
                },
                d,
            ) => {
                match &d {
                    Some(w) if (witness.symbols.len(), &witness.symbols) > (w.len(), w) => failures
                        .push(format!(
                            "{label}: counterexample {:?} is later than the engine-found {w:?}",
                            witness.symbols
                        )),
                    Some(_) => ne_in += 1,
                    None => {
                        let inside = witness.len() <= 6
                            && witness.symbols.iter().all(|c| (97..=100).contains(c));
                        if inside {
                            failures.push(format!("{label}: engines saw no difference but cex {:?} is inside the domain", witness.symbols));
                        }
                        ne_out += 1;
                    }
                }
                let hex = if witness.is_empty() {
                    "E".to_string()
                } else {
                    witness
                        .symbols
                        .iter()
                        .map(|c| format!("{c:X}"))
                        .collect::<Vec<_>>()
                        .join(" ")
                };
                cex_lines.push(format!(
                    "{}\t{}\t{}\t{}\t{}",
                    c[0],
                    c[1],
                    c[2],
                    hex,
                    if accepted_by == Side::A { "A" } else { "B" }
                ));
            }
            (EquivOutcome::Unknown(code), _) => failures.push(format!("{label}: UNKNOWN {code:?}")),
        }
    }
    eprintln!("equal: {eq}; differ inside domain: {ne_in}; differ outside domain: {ne_out}");
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures
            .iter()
            .take(25)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
    assert!(eq > 200 && ne_in > 150, "weak coverage");

    // Re-confirm every counterexample in the real engines.
    let path = std::env::temp_dir().join("rexact_cex_cases.tsv");
    std::fs::File::create(&path)
        .unwrap()
        .write_all(cex_lines.join("\n").as_bytes())
        .unwrap();
    match Command::new("python").arg(format!("{root}/oracle/verify_cex.py")).arg(&path).output() {
        Ok(out) if out.status.success() => {
            let report = String::from_utf8_lossy(&out.stdout).to_string();
            eprintln!("engine confirmation:\n{report}");
            assert!(!report.contains("FAIL"), "engines reject a counterexample:\n{report}");
            assert!(report.contains("OK python") && report.contains("OK node"), "an engine did not run:\n{report}");
        }
        Ok(out) => panic!("verify_cex.py failed: {}", String::from_utf8_lossy(&out.stderr)),
        Err(e) => eprintln!("SKIPPED python (not installed: {e}); counterexamples were checked by the independent checker only"),
    }
}

#[test]
fn verdicts_agree_with_enumeration_by_real_engines() {
    check_file("equiv_pairs.tsv");
}

#[test]
fn anchored_and_lookaround_verdicts_agree_with_enumeration_by_real_engines() {
    check_file("equiv_pairs_anchor.tsv");
}
