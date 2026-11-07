//! `rexact match-diff` through the real binary.

#![allow(clippy::unwrap_used)]

use serde_json::Value;
use std::process::Command;

fn run(args: &[&str]) -> (i32, String, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_rexact"))
        .args(args)
        .output()
        .unwrap();
    (
        o.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&o.stdout).to_string(),
        String::from_utf8_lossy(&o.stderr).to_string(),
    )
}

#[test]
fn first_versus_longest_on_one_pattern() {
    let (code, out, _) = run(&["match-diff", "a|ab"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.starts_with("SPANS DIFFER"), "{out}");
    assert!(out.contains("shortest input found: \"ab\""), "{out}");
    assert!(out.contains("(leftmost-first): [0, 1) = \"a\""), "{out}");
    assert!(out.contains("(leftmost-longest): [0, 2) = \"ab\""), "{out}");
}

#[test]
fn two_patterns_and_json() {
    let (code, out, _) = run(&["match-diff", "a|ab", "ab|a", "--format", "json"]);
    assert_eq!(code, 1);
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["result"], "SPANS_DIFFER");
    assert_eq!(v["verdict"], "refuted");
    assert_eq!(v["evidence"]["first"]["span"], serde_json::json!([0, 1]));
    assert_eq!(v["evidence"]["second"]["span"], serde_json::json!([0, 2]));
}

#[test]
fn no_difference_is_unknown_not_proven() {
    let (code, out, _) = run(&["match-diff", "a+", "--max-length", "5"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("bounded search, not a proof"), "{out}");
}

#[test]
fn bad_semantics_is_a_usage_error() {
    let (code, _, err) = run(&["match-diff", "a", "--semantics-a", "fastest"]);
    assert_eq!(code, 3);
    assert!(err.contains("RX-C003"), "{err}");
}
