//! More checker tests: set syntax, operators, counterexamples, JSON details.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rexact_check::{check_certificate, check_counterexample, check_witness};

fn c2() -> String {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/c2.json");
    std::fs::read_to_string(dir).unwrap()
}

#[test]
fn set_syntax_ranges_and_errors() {
    assert!(check_witness("[61-63]", &[0x62]).unwrap());
    assert!(!check_witness("[61-63]", &[0x64]).unwrap());
    assert!(check_witness("[30-39,61]", &[0x35]).unwrap());
    assert!(check_witness("[30-39,61]", &[0x61]).unwrap());
    assert!(!check_witness("[30-39,61]", &[0x62]).unwrap());
    assert!(check_witness("[10FFFF]", &[0x10FFFF]).unwrap());
    assert!(check_witness("[0-10FFFF]", &[0x10FFFF]).unwrap());
    for bad in [
        "[63-61]",
        "[61",
        "[61,]",
        "[110000]",
        "[]",
        "[zz]",
        "(. [61]",
        "(? [61])",
        "(* )",
        "(* [61] [62])",
        "x",
    ] {
        assert!(check_witness(bad, &[0x61]).is_err(), "{bad}");
    }
}

#[test]
fn operators() {
    assert!(check_witness("e", &[]).unwrap());
    assert!(!check_witness("e", &[0x61]).unwrap());
    assert!(!check_witness("(! (* [0-FFFF]))", &[]).unwrap());
    assert!(check_witness("(! e)", &[0x61]).unwrap());
    assert!(!check_witness("(& [61] [62])", &[0x61]).unwrap());
    assert!(check_witness("(& [61-62] [62-63])", &[0x62]).unwrap());
    assert!(check_witness("(| e [61])", &[]).unwrap());
    assert!(check_witness("(| [61] [62] [63])", &[0x63]).unwrap());
}

#[test]
fn counterexample_reports_each_side() {
    assert_eq!(
        check_counterexample("[61]", "[62]", &[0x61]).unwrap(),
        (true, false)
    );
    assert_eq!(
        check_counterexample("[61]", "[62]", &[0x62]).unwrap(),
        (false, true)
    );
    assert_eq!(
        check_counterexample("[61]", "[61]", &[0x61]).unwrap(),
        (true, true)
    );
    assert_eq!(
        check_counterexample("[61]", "[62]", &[0x63]).unwrap(),
        (false, false)
    );
    assert!(check_counterexample("[61", "[62]", &[0x61]).is_err());
}

#[test]
fn json_string_escapes_and_whitespace() {
    let text = c2();
    check_certificate(&text).unwrap();
    let t = text.replace("[61]", "\\u005b6\\u0031\\u005d");
    // The minimal parser deliberately rejects \u escapes: certificates never contain them.
    assert!(check_certificate(&t).is_err());
    let t = text.replace("[61]", r"\x5b61]");
    assert!(check_certificate(&t).is_err());
    let t = text.replace("\"format\"", r#""for\/mat""#);
    assert!(check_certificate(&t).is_err());
    let t = text.replace("[61]", "[6\\\"1]");
    assert!(check_certificate(&t).is_err());
    let spaced = text.replace(',', " ,\n\t").replace(':', " : ");
    check_certificate(&spaced).unwrap();
    assert!(check_certificate(&format!("{text} x")).is_err());
    assert!(check_certificate(&text.replace("\"version\":1", "\"version\":1.5")).is_err());
    assert!(check_certificate(&text.replace("\"version\":1", "\"version\":-1")).is_err());
    assert!(
        check_certificate(&text.replace("\"format\":\"rexact-cert\"", "\"format\":nul")).is_err()
    );
}
