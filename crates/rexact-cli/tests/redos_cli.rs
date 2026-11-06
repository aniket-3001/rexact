//! `rexact redos` through the real binary (AC-20..AC-27).

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use serde_json::Value;
use std::process::Command;

struct Out {
    code: i32,
    stdout: String,
    stderr: String,
}

fn rexact(args: &[&str]) -> Out {
    let o = Command::new(env!("CARGO_BIN_EXE_rexact"))
        .args(args)
        .output()
        .expect("spawn");
    Out {
        code: o.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&o.stdout).to_string(),
        stderr: String::from_utf8_lossy(&o.stderr).to_string(),
    }
}

#[test]
fn ac20_exponential_with_span_attack_and_immune_linear_engines() {
    let o = rexact(&["redos", "(a+)+$"]);
    assert_eq!(o.code, 1, "{}{}", o.stdout, o.stderr);
    assert!(
        o.stdout.starts_with(
            "EXPONENTIAL (backtracking-ecma, backtracking-python, backtracking-pcre2)"
        ),
        "{}",
        o.stdout
    );
    assert!(
        o.stdout
            .contains("vulnerable part: (a+)+   columns 1\u{2013}5"),
        "{}",
        o.stdout
    );
    assert!(
        o.stdout.contains("attack: prefix \"\" + pump \"a\""),
        "{}",
        o.stdout
    );
    assert!(
        o.stdout.contains("(predicted"),
        "predictions must be labelled: {}",
        o.stdout
    );
    assert!(
        o.stdout.contains("linear engines (go, rust, re2): immune"),
        "{}",
        o.stdout
    );
}

#[test]
fn ac21_verify_measures_real_engines_and_lists_skipped_ones() {
    let o = rexact(&["redos", "(a+)+$", "--verify", "--verify-timeout", "1500"]);
    assert_eq!(o.code, 1, "{}{}", o.stdout, o.stderr);
    let measured: Vec<&str> = o
        .stdout
        .lines()
        .filter(|l| l.contains("measured ("))
        .collect();
    assert!(!measured.is_empty(), "no engine measured:\n{}", o.stdout);
    assert!(
        measured.iter().any(|l| l.contains("=> EXPONENTIAL")),
        "{measured:?}"
    );
    // Every backtracking engine is either measured or listed as skipped, never silently absent.
    for (model, engine) in [
        ("backtracking-ecma", "node"),
        ("backtracking-python", "python"),
        ("backtracking-pcre2", "pcre2"),
    ] {
        assert!(
            o.stdout.contains(&format!("measured ({engine}"))
                || o.stdout.contains(&format!("skipped: {model}")),
            "{model} neither measured nor skipped:
{}",
            o.stdout
        );
    }
}

#[test]
fn ac22_word_space_loop() {
    let o = rexact(&["redos", "(\\w+\\s?)*$"]);
    assert_eq!(o.code, 1);
    assert!(o.stdout.starts_with("EXPONENTIAL"), "{}", o.stdout);
    assert!(o.stdout.contains("attack:"));
}

#[test]
fn ac23_polynomial_degree_matches_measured_engines() {
    // Measured in Node and Python: a*a*a*b is quartic when unanchored (docs/12 amended).
    let o = rexact(&["redos", "a*a*a*b"]);
    assert!(o.stdout.starts_with("POLYNOMIAL(4)"), "{}", o.stdout);
    let o = rexact(&["redos", "a*a*a*b", "--mode", "full"]);
    assert!(o.stdout.starts_with("POLYNOMIAL(3)"), "{}", o.stdout);
}

#[test]
fn ac24_safe_pattern_is_linear_exit_0() {
    let o = rexact(&["redos", "^[a-z]+@[a-z]+\\.com$"]);
    assert_eq!(o.code, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.starts_with("LINEAR"));
}

#[test]
fn ac25_repair_is_proven_and_better() {
    let o = rexact(&["redos", "(a+)+$", "--mode", "full"]);
    assert!(
        o.stdout.contains("repair: a+")
            && o.stdout.contains("proven equivalent")
            && o.stdout.contains("class LINEAR"),
        "{}",
        o.stdout
    );
    // Unanchored, the best equivalent repair is honestly quadratic.
    let o = rexact(&["redos", "(a+)+$"]);
    assert!(
        o.stdout.contains("repair: a+$") && o.stdout.contains("class POLYNOMIAL(2)"),
        "{}",
        o.stdout
    );
}

#[test]
fn ac26_budget_reports_the_smallest_exceeding_length() {
    let o = rexact(&[
        "redos",
        "(x+x+)+y",
        "--budget-length",
        "4096",
        "--budget-steps",
        "1000000",
    ]);
    assert!(
        o.stdout
            .contains("budget: the worst case EXCEEDS 1,000,000 steps at"),
        "{}",
        o.stdout
    );
    let o = rexact(&[
        "redos",
        "^[a-z]+$",
        "--mode",
        "full",
        "--budget-length",
        "100",
        "--budget-steps",
        "1000000",
    ]);
    assert_eq!(o.code, 0);
}

#[test]
fn ac27_no_repair_says_so_and_recommends_a_wrapper() {
    let o = rexact(&["redos", "a+b"]);
    assert!(
        o.stdout.contains("repair: none found")
            && o.stdout.contains("hardened-wrapper recommendation"),
        "{}",
        o.stdout
    );
}

#[test]
fn engine_selection_and_json() {
    let o = rexact(&["redos", "(a+)+$", "--engine", "go"]);
    assert_eq!(o.code, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("immune") && !o.stdout.contains("EXPONENTIAL"));
    assert_eq!(rexact(&["redos", "a", "--engine", "perl"]).code, 3);
    let o = rexact(&["redos", "(a+)+$", "--format", "json"]);
    let v: Value = serde_json::from_str(&o.stdout).unwrap();
    assert_eq!(v["verdict"], "refuted");
    assert_eq!(v["result"], "EXPONENTIAL");
    assert_eq!(v["evidence"]["groups"][0]["predicted"], true);
    assert!(v["evidence"]["repair"]["repairs"][0]["pattern"].is_string());
}

#[test]
fn python_and_pcre_read_the_same_text_under_their_own_rules() {
    // In Python \w matches Unicode letters, but the class of this pattern does not depend on that.
    let o = rexact(&["--dialect", "python", "redos", "(\\w+\\s?)*$"]);
    assert!(o.stdout.starts_with("EXPONENTIAL"), "{}", o.stdout);
}
