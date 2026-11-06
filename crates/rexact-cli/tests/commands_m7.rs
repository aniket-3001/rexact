//! End-to-end tests of the M7 commands through the real binary.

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
fn ac14_explain_names_each_part_and_shows_statistics() {
    let o = rexact(&["explain", "^[A-Z][a-z]+(?: [A-Z][a-z]+)*$"]);
    assert_eq!(o.code, 0, "{}{}", o.stdout, o.stderr);
    for needle in [
        "[A-Z]",
        "[a-z]+",
        "one or more times",
        "zero or more times",
        "minimal states",
        "symbol classes",
    ] {
        assert!(o.stdout.contains(needle), "missing {needle}: {}", o.stdout);
    }
}

#[test]
fn ac15_trace_reports_failure_at_the_fourth_character() {
    let o = rexact(&["trace", "ab*c", "abbd"]);
    assert_eq!(o.code, 1);
    assert!(o.stdout.starts_with("REJECTED"));
    assert!(
        o.stdout.contains("DEAD") && o.stdout.contains("character 4"),
        "{}",
        o.stdout
    );
    assert_eq!(rexact(&["trace", "ab*c", "abbc"]).code, 0);
}

#[test]
fn ac16_ac18_dialects_commands() {
    let o = rexact(&["dialects", "^\\w+$"]);
    assert_eq!(o.code, 1, "{}{}", o.stdout, o.stderr);
    assert!(
        o.stdout.starts_with("DIVERGENT")
            && o.stdout.contains("python")
            && o.stdout.contains("\\w"),
        "{}",
        o.stdout
    );
    let o = rexact(&["dialects", "foo$"]);
    assert!(
        o.stdout.contains("\"foo\\n\"") && o.stdout.contains("trailing newline"),
        "{}",
        o.stdout
    );
    let o = rexact(&["dialects", "abc"]);
    assert!(o.stdout.contains("readings that agree"));
}

#[test]
fn ac17_dot_all_flag_removes_the_newline_divergence() {
    let plain = rexact(&["dialects", "a.b"]);
    assert!(
        plain.stdout.contains("\\n") || plain.stdout.contains("\\r"),
        "{}",
        plain.stdout
    );
    let with_s = rexact(&["dialects", "a.b", "-f", "s"]);
    assert!(
        !with_s.stdout.contains("accepted by") || !with_s.stdout.contains("input \"a\\nb\""),
        "{}",
        with_s.stdout
    );
}

#[test]
fn ac19_utf16_versus_unicode() {
    let o = rexact(&["dialects", "^.$"]);
    assert!(
        o.stdout.contains("U+1F600") || o.stdout.contains("1F600"),
        "{}",
        o.stdout
    );
    assert!(o.stdout.contains("non-BMP"), "{}", o.stdout);
}

#[test]
fn diff_and_simplify() {
    let o = rexact(&["diff", "a*", "a+"]);
    assert_eq!(o.code, 1);
    assert!(
        o.stdout.contains("in A but not B")
            && o.stdout.contains("nothing (empty)")
            && o.stdout.contains("pattern (proven)"),
        "{}",
        o.stdout
    );
    assert_eq!(rexact(&["diff", "a|b", "b|a"]).code, 0);
    let o = rexact(&["simplify", "(a+)+"]);
    assert_eq!(o.code, 0);
    assert!(
        o.stdout.contains("SIMPLIFIED") && o.stdout.contains("a+"),
        "{}",
        o.stdout
    );
    let o = rexact(&["simplify", "a"]);
    assert!(o.stdout.contains("NO IMPROVEMENT"), "{}", o.stdout);
}

#[test]
fn automaton_exports() {
    for (fmt, start) in [
        ("dot", "digraph"),
        ("mermaid", "stateDiagram-v2"),
        ("svg", "<svg"),
        ("json", "{"),
    ] {
        let o = rexact(&["automaton", "(a|b)*abb", "--export", fmt]);
        assert_eq!(o.code, 0, "{fmt}: {}{}", o.stdout, o.stderr);
        assert!(o.stdout.starts_with(start), "{fmt}: {}", o.stdout);
    }
    let o = rexact(&[
        "automaton",
        "[ab]*a[ab]{6}",
        "--export",
        "dot",
        "--max-states",
        "5",
    ]);
    assert!(o.stderr.contains("truncated"), "{}", o.stderr);
    assert_eq!(rexact(&["automaton", "a", "--export", "png"]).code, 3);
}

#[test]
fn lint_findings_and_clean() {
    let o = rexact(&["lint", "[A-z]+1.5"]);
    assert_eq!(o.code, 1);
    assert!(
        o.stdout.contains("LNT-001") && o.stdout.contains("LNT-002"),
        "{}",
        o.stdout
    );
    assert_eq!(rexact(&["lint", "^[a-z]+$"]).code, 0);
}

#[test]
fn new_commands_support_json() {
    for args in [
        ["explain", "a+"].as_slice(),
        &["trace", "a+", "aa"],
        &["lint", "a"],
        &["diff", "a", "b"],
        &["simplify", "a|a"],
        &["dialects", "a"],
    ] {
        let mut a = args.to_vec();
        a.extend(["--format", "json"]);
        let o = rexact(&a);
        let v: Value = serde_json::from_str(&o.stdout)
            .unwrap_or_else(|e| panic!("{args:?}: {e}: {}", o.stdout));
        assert_eq!(v["schema"], "rexact/1", "{args:?}");
        assert!(
            ["proven", "refuted", "unknown"].contains(&v["verdict"].as_str().unwrap()),
            "{args:?}: {v}"
        );
    }
}
