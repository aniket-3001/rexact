//! Real certificates (anchors, word boundaries, lookahead, lookbehind) from the
//! analysis crate, stored as files: all must verify, and targeted tampering must not.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rexact_check::{check_certificate, check_witness};

fn fixtures() -> Vec<(String, String)> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");
    let mut v: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .map(|p| {
            (
                p.file_name().unwrap().to_string_lossy().to_string(),
                std::fs::read_to_string(p).unwrap(),
            )
        })
        .collect();
    v.sort();
    v
}

#[test]
fn every_stored_certificate_verifies() {
    let f = fixtures();
    assert!(f.len() >= 10);
    for (name, text) in &f {
        check_certificate(text).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    }
}

#[test]
fn tampering_is_rejected() {
    let mut rejected = 0;
    let mut tried = 0;
    for (name, text) in fixtures() {
        let swaps: &[(&str, &str)] = &[
            ("\"s\":true", "\"s\":false"),
            ("(?= [62])", "(?! [62])"),
            ("(<! [61])", "(<= [61])"),
            ("(#A _ _)", "(#z _ _)"),
            ("(#b ", "(#B "),
            ("[61]", "[62]"),
            ("\"b\":0", "\"b\":1"),
            ("(. ", "(| "),
            ("(* ", "(+ "),
        ];
        for (from, to) in swaps {
            if !text.contains(from) {
                continue;
            }
            // Changing every occurrence changes the denoted languages; a valid cert would have to be lucky.
            let Some(i) = text.find("\"b\":\"") else {
                continue;
            };
            let j = i + 5;
            let k = j + text[j..].find('"').unwrap();
            if !text[j..k].contains(from) {
                continue;
            }
            let t = format!(
                "{}{}{}",
                &text[..j],
                text[j..k].replace(from, to),
                &text[k..]
            );
            tried += 1;
            if check_certificate(&t).is_err() {
                rejected += 1;
            }
        }
        // Dropping the final listed pair always breaks closure when there is one.
        if let Some(i) = text.find("\"pairs\":[[") {
            let cut = format!("{}\"pairs\":[]}}", &text[..i]);
            if check_certificate(&cut).is_err() {
                rejected += 1;
            }
            tried += 1;
        }
        let _ = name;
    }
    assert!(tried >= 20, "only {tried} tamperings applied");
    assert!(
        rejected * 10 >= tried * 8,
        "{rejected} of {tried} tampered certificates rejected"
    );
}

#[test]
fn malformed_documents_are_rejected_not_panicked_on() {
    for t in [
        "",
        "{",
        "null",
        "[]",
        "{\"format\":\"rexact-cert\"}",
        "{\"format\":\"x\",\"version\":1}",
        "\u{0}",
        "{\"a\":1e999}",
        "{\"format\":\"rexact-cert\",\"version\":2}",
    ] {
        assert!(check_certificate(t).is_err(), "{t:?}");
    }
}

#[test]
fn witness_semantics_for_assertions_and_lookaround() {
    // (. a (. (?= b) b)) accepts "ab" only.
    let s = "(. [61] (. (?= [62]) [62]))";
    assert!(check_witness(s, &[0x61, 0x62]).unwrap());
    assert!(!check_witness(s, &[0x61]).unwrap());
    assert!(!check_witness(s, &[0x61, 0x61]).unwrap());
    // Negative lookahead: a not followed by b, as a whole-string match only "a" (then end).
    let n = "(. [61] (?! [62]))";
    assert!(check_witness(n, &[0x61]).unwrap());
    // Start and end anchors.
    let anch = "(. (#A _ _) (. [61] (#z _ _)))";
    assert!(check_witness(anch, &[0x61]).unwrap());
    assert!(!check_witness(anch, &[0x61, 0x61]).unwrap());
    assert!(!check_witness(anch, &[]).unwrap());
    // Star, union, intersection, complement.
    assert!(check_witness("(* [61])", &[]).unwrap());
    assert!(check_witness("(* [61])", &[0x61, 0x61]).unwrap());
    assert!(!check_witness("(* [61])", &[0x62]).unwrap());
    assert!(check_witness("(| [61] [62])", &[0x62]).unwrap());
    assert!(check_witness("(& (* [61-62]) (! (. [62] (* [0-FFFF]))))", &[0x61, 0x62]).unwrap());
    assert!(!check_witness("(& (* [61-62]) (! (. [62] (* [0-FFFF]))))", &[0x62, 0x61]).unwrap());
}
