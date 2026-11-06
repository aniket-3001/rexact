//! Certificate and witness verification.
//!
//! A certificate claims that terms `a` and `b` denote the same language. It
//! carries the alphabet universe, a partition of it into symbol classes, the
//! two start terms and a set of derivative pairs. It is valid when:
//!
//! 1. the classes partition the universe and every symbol set mentioned by
//!    any term is a union of classes (so one representative per class
//!    stands for the whole class);
//! 2. the start pair is identical or listed;
//! 3. in every listed pair both terms agree on accepting the empty string;
//! 4. for every listed pair and every class, the pair of derivatives is
//!    identical or listed.
//!
//! Identical pairs are trivially equivalent (a bisimulation up to equality),
//! so they need not be listed. Conditions 2-4 make the listed set a
//! bisimulation, hence `a` and `b` accept the same strings.

use crate::json::{self, J};
use crate::term::{self, deriv, leaf_sets, norm_ranges, parse_spec, ranges_intersect, Ranges, T};
use crate::{malformed, on_big_stack, rejected, CheckError};
use std::collections::HashSet;

/// Summary of a verified certificate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CertInfo {
    /// Number of listed (non-identical) pairs.
    pub pairs: usize,
    /// Number of symbol classes.
    pub classes: usize,
    /// Alphabet mode named by the certificate.
    pub alphabet: String,
}

fn ranges_of(j: &J) -> Result<Ranges, CheckError> {
    let arr = j
        .as_arr()
        .ok_or_else(|| malformed("ranges must be an array"))?;
    let mut out = Vec::with_capacity(arr.len());
    for r in arr {
        let p = r
            .as_arr()
            .ok_or_else(|| malformed("range must be [lo, hi]"))?;
        match (
            p.first().and_then(J::as_num),
            p.get(1).and_then(J::as_num),
            p.len(),
        ) {
            (Some(lo), Some(hi), 2) if lo <= hi && hi <= 0x10FFFF => {
                out.push((lo as u32, hi as u32))
            }
            _ => return Err(malformed("range must be [lo, hi] with lo <= hi <= 10FFFF")),
        }
    }
    Ok(out)
}

fn field<'a>(j: &'a J, name: &str) -> Result<&'a J, CheckError> {
    j.get(name)
        .ok_or_else(|| malformed(format!("missing field '{name}'")))
}

/// Verify a certificate document. Returns a summary or the first problem.
pub fn check_certificate(json_text: &str) -> Result<CertInfo, CheckError> {
    let text = json_text.to_string();
    on_big_stack(move || check_certificate_inner(&text))
}

fn check_certificate_inner(text: &str) -> Result<CertInfo, CheckError> {
    let doc = json::parse(text)?;
    if field(&doc, "format")?.as_str() != Some("rexact-cert")
        || field(&doc, "version")?.as_num() != Some(1)
    {
        return Err(malformed("not a rexact-cert version 1 document"));
    }
    let alphabet = field(&doc, "alphabet")?
        .as_str()
        .ok_or_else(|| malformed("alphabet must be a string"))?
        .to_string();
    let universe = norm_ranges(ranges_of(field(&doc, "universe")?)?);
    let mut classes: Vec<Ranges> = Vec::new();
    for c in field(&doc, "classes")?
        .as_arr()
        .ok_or_else(|| malformed("classes must be an array"))?
    {
        let r = ranges_of(c)?;
        if norm_ranges(r.clone()) != r || r.is_empty() {
            return Err(malformed("class ranges must be normalised and non-empty"));
        }
        classes.push(r);
    }

    // (1a) classes are disjoint and cover the universe exactly.
    let mut covered: Ranges = Vec::new();
    for (i, c) in classes.iter().enumerate() {
        for d in &classes[i + 1..] {
            if !ranges_intersect(c, d).is_empty() {
                return Err(rejected("symbol classes overlap"));
            }
        }
        covered.extend(c.iter().copied());
    }
    if norm_ranges(covered) != universe {
        return Err(rejected("symbol classes do not cover the universe exactly"));
    }

    let a = parse_spec(
        field(&doc, "a")?
            .as_str()
            .ok_or_else(|| malformed("'a' must be a string"))?,
    )?;
    let b = parse_spec(
        field(&doc, "b")?
            .as_str()
            .ok_or_else(|| malformed("'b' must be a string"))?,
    )?;
    let mut pairs: Vec<(T, T)> = Vec::new();
    for p in field(&doc, "pairs")?
        .as_arr()
        .ok_or_else(|| malformed("pairs must be an array"))?
    {
        let e = p.as_arr().ok_or_else(|| malformed("pair must be [a, b]"))?;
        match (
            e.first().and_then(J::as_str),
            e.get(1).and_then(J::as_str),
            e.len(),
        ) {
            (Some(x), Some(y), 2) => pairs.push((parse_spec(x)?, parse_spec(y)?)),
            _ => return Err(malformed("pair must be [a, b] of strings")),
        }
    }

    // (1b) every symbol set anywhere is a union of classes within the universe.
    let mut sets: Vec<Ranges> = Vec::new();
    leaf_sets(&a, &mut sets);
    leaf_sets(&b, &mut sets);
    for (x, y) in &pairs {
        leaf_sets(x, &mut sets);
        leaf_sets(y, &mut sets);
    }
    for s in &sets {
        if ranges_intersect(s, &universe) != *s {
            return Err(rejected("a term mentions symbols outside the universe"));
        }
        for c in &classes {
            let inter = ranges_intersect(s, c);
            if !inter.is_empty() && inter != *c {
                return Err(rejected(
                    "a symbol set splits a class; the partition is too coarse",
                ));
            }
        }
    }

    let listed: HashSet<(String, String)> = pairs
        .iter()
        .map(|(x, y)| (x.key.clone(), y.key.clone()))
        .collect();
    let ok = |x: &T, y: &T| x.key == y.key || listed.contains(&(x.key.clone(), y.key.clone()));

    // (2) the start pair.
    if !ok(&a, &b) {
        return Err(rejected(format!(
            "start pair ({}, {}) is not covered",
            a.key, b.key
        )));
    }
    // (3) acceptance and (4) closure under every class.
    for (x, y) in &pairs {
        if x.nullable != y.nullable {
            return Err(rejected(format!(
                "pair ({}, {}) disagrees on the empty string",
                x.key, y.key
            )));
        }
        for c in &classes {
            let rep = c[0].0; // smallest member of the class
            let (dx, dy) = (deriv(x, rep), deriv(y, rep));
            if !ok(&dx, &dy) {
                return Err(rejected(format!(
                    "pair ({}, {}) has derivative pair ({}, {}) on class starting U+{:04X}, which is not listed",
                    x.key, y.key, dx.key, dy.key, rep
                )));
            }
        }
    }
    Ok(CertInfo {
        pairs: pairs.len(),
        classes: classes.len(),
        alphabet,
    })
}

/// Does `spec` accept `input`? Simple derivative simulation.
pub fn check_witness(spec: &str, input: &[u32]) -> Result<bool, CheckError> {
    let (spec, input) = (spec.to_string(), input.to_vec());
    on_big_stack(move || {
        let mut t = parse_spec(&spec)?;
        for &c in &input {
            t = deriv(&t, c);
            if term::is_empty(&t) {
                return Ok(false);
            }
        }
        Ok(t.nullable)
    })
}

/// Acceptance of `input` by each of two specs: `(by_a, by_b)`.
pub fn check_counterexample(a: &str, b: &str, input: &[u32]) -> Result<(bool, bool), CheckError> {
    Ok((check_witness(a, input)?, check_witness(b, input)?))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    fn cert(a: &str, b: &str, classes: &str, pairs: &str) -> String {
        format!(
            r#"{{"format":"rexact-cert","version":1,"alphabet":"test","universe":[[0,127]],"classes":{classes},"a":"{a}","b":"{b}","pairs":{pairs}}}"#
        )
    }

    // a* and (a|e)* over {a} vs rest: classes [97] and the rest.
    const CLS: &str = "[[[0,96],[98,127]],[[97,97]]]";

    #[test]
    fn identical_terms_need_no_pairs() {
        let c = cert("(* [61])", "(* [61])", CLS, "[]");
        assert_eq!(check_certificate(&c).unwrap().pairs, 0);
    }

    #[test]
    fn a_valid_nontrivial_certificate_is_accepted() {
        // a* vs (a|e)*: normalisation makes these identical, so use a*  vs  e|aa*
        let c = cert(
            "(* [61])",
            "(| e (. [61] (* [61])))",
            CLS,
            r#"[["(* [61])","(| e (. [61] (* [61])))"]]"#,
        );
        let info = check_certificate(&c).unwrap();
        assert_eq!((info.pairs, info.classes), (1, 2));
    }

    #[test]
    fn missing_pair_is_rejected_with_e001() {
        let c = cert("(* [61])", "(| e (. [61] (* [61])))", CLS, "[]");
        assert_eq!(check_certificate(&c).unwrap_err().code, "RX-E001");
    }

    #[test]
    fn disagreeing_acceptance_is_rejected() {
        // a+ vs a*: start pair listed but they disagree on the empty string.
        let c = cert(
            "(. [61] (* [61]))",
            "(* [61])",
            CLS,
            r#"[["(. [61] (* [61]))","(* [61])"]]"#,
        );
        let e = check_certificate(&c).unwrap_err();
        assert_eq!(e.code, "RX-E001");
        assert!(e.message.contains("empty string"));
    }

    #[test]
    fn coarse_partition_is_rejected() {
        let c = cert("[61]", "[61]", "[[[0,127]]]", "[]");
        assert!(check_certificate(&c)
            .unwrap_err()
            .message
            .contains("splits a class"));
    }

    #[test]
    fn partition_must_cover_the_universe() {
        let c = cert("e", "e", "[[[0,96]]]", "[]");
        assert!(check_certificate(&c).unwrap_err().message.contains("cover"));
    }

    #[test]
    fn malformed_documents_are_e004() {
        assert_eq!(check_certificate("{").unwrap_err().code, "RX-E004");
        assert_eq!(
            check_certificate(r#"{"format":"x"}"#).unwrap_err().code,
            "RX-E004"
        );
        let c = cert("(. [61]", "e", CLS, "[]");
        assert_eq!(check_certificate(&c).unwrap_err().code, "RX-E004");
    }

    #[test]
    fn witness_simulation() {
        // (a|b)*c
        let spec = "(. (* [61-62]) [63])";
        assert!(check_witness(spec, &[97, 98, 99]).unwrap());
        assert!(!check_witness(spec, &[97, 98]).unwrap());
        assert!(!check_witness(spec, &[100]).unwrap());
        assert_eq!(
            check_counterexample("[61]", "[62]", &[97]).unwrap(),
            (true, false)
        );
    }

    #[test]
    fn complement_and_intersection() {
        // !a accepts "" and "b" but not "a".
        assert!(check_witness("(! [61])", &[]).unwrap());
        assert!(check_witness("(! [61])", &[98]).unwrap());
        assert!(!check_witness("(! [61])", &[97]).unwrap());
        assert!(check_witness("(& (* [61-62]) (! (. [61] (* [61-62]))))", &[98, 97]).unwrap());
        assert!(!check_witness("(& (* [61-62]) (! (. [61] (* [61-62]))))", &[97, 98]).unwrap());
    }
}
