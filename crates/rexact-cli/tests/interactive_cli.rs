//! `batch`, `repl` and `--cross-check` through the real binary.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use serde_json::Value;
use std::io::Write;
use std::process::{Command, Stdio};

fn run(args: &[&str], stdin: &str) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rexact"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    let o = child.wait_with_output().unwrap();
    (
        o.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&o.stdout).to_string(),
        String::from_utf8_lossy(&o.stderr).to_string(),
    )
}

#[test]
fn batch_gives_one_json_result_per_line_and_worst_exit_code() {
    let dir = std::env::temp_dir().join(format!("rexact_batch_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("q.txt");
    std::fs::write(
        &f,
        "# comment\nequiv '(a|b)*' '(a*b*)*'\n\nequiv 'a' 'b'\nrexact redos '(a+)+$'\nequiv '[' 'a'\nbogus\nbatch x\n",
    )
    .unwrap();
    let (code, out, _) = run(&["batch", f.to_str().unwrap()], "");
    let lines: Vec<Value> = out
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 6, "{out}");
    assert_eq!(lines[0]["result"], "EQUIVALENT");
    assert_eq!(lines[0]["line"], 2);
    assert_eq!(lines[1]["result"], "NOT_EQUIVALENT");
    assert_eq!(lines[2]["result"], "EXPONENTIAL");
    assert_eq!(lines[3]["error"]["code"], "RX-P007");
    assert_eq!(lines[4]["error"]["code"], "RX-C003");
    assert_eq!(lines[5]["error"]["code"], "RX-C003"); // batch cannot be nested
    assert_eq!(code, 3);
    let (code, _, err) = run(&["batch", "no/such/file"], "");
    assert_eq!(code, 6);
    assert!(err.contains("RX-I001"));
}

#[test]
fn repl_runs_commands_keeps_history_and_quits() {
    let (code, out, _) = run(
        &["repl"],
        "equiv '(a|b)*' '(a*b*)*'\nequiv a b\nhistory\n!1\nnonsense\nhelp\nquit\n",
    );
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("EQUIVALENT"), "{out}");
    assert!(out.contains("NOT EQUIVALENT"), "{out}");
    assert!(out.contains("   1  equiv '(a|b)*' '(a*b*)*'"), "{out}");
    assert_eq!(
        out.matches("certificate:").count(),
        2,
        "!1 reran the first command: {out}"
    );
    assert!(out.contains("commands: equiv"), "{out}");
}

#[test]
fn cross_check_agrees_on_real_engines_and_lists_unavailable_ones() {
    let (code, out, _) = run(&["equiv", "(ab|a)(c|bc)", "a(bc|c)", "--cross-check"], "");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("cross-check:"), "{out}");
    // Whatever is installed must agree; Node is required by the project's own tests.
    assert!(out.contains("node") && out.contains("agrees"), "{out}");
    assert!(!out.contains("DIVERGES"), "{out}");
    let (_, out, _) = run(
        &[
            "--dialect-a",
            "python",
            "--dialect-b",
            "go",
            "subset",
            "a+",
            "a*",
            "--cross-check",
            "--format",
            "json",
        ],
        "",
    );
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["cross_check"]["diverged"], false);
    let engines = v["cross_check"]["engines"].as_array().unwrap().len()
        + v["cross_check"]["unavailable"].as_array().unwrap().len();
    assert_eq!(
        engines, 2,
        "each side is either checked or listed as unavailable"
    );
}

#[test]
fn cross_check_covers_every_dialect_against_its_engine() {
    for d in ["ecma", "python", "go", "rust", "pcre2", "java"] {
        let (_, out, _) = run(&["-d", d, "equiv", "[a-c]+", "[a-d]+", "--cross-check"], "");
        assert!(
            out.contains("cross-check:") && !out.contains("DIVERGES"),
            "{d}: {out}"
        );
        assert!(
            out.contains("agrees") || out.contains("unavailable"),
            "{d}: {out}"
        );
    }
}
