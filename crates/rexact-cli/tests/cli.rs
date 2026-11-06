//! End-to-end tests of the `rexact` binary: acceptance scenarios, exit codes,
//! JSON shape, determinism, and error reporting (docs/12).

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use serde_json::Value;
use std::io::Write;
use std::process::{Command, Stdio};

struct Out {
    code: i32,
    stdout: String,
    stderr: String,
}

fn rexact(args: &[&str]) -> Out {
    rexact_in(args, None)
}

fn rexact_in(args: &[&str], stdin: Option<&str>) -> Out {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_rexact"));
    cmd.args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().expect("spawn rexact");
    if let Some(s) = stdin {
        child
            .stdin
            .take()
            .expect("stdin")
            .write_all(s.as_bytes())
            .unwrap();
    } else {
        drop(child.stdin.take());
    }
    let o = child.wait_with_output().expect("wait");
    Out {
        code: o.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&o.stdout).to_string(),
        stderr: String::from_utf8_lossy(&o.stderr).to_string(),
    }
}

fn json(args: &[&str]) -> (i32, Value) {
    let mut a = args.to_vec();
    a.extend(["--format", "json"]);
    let o = rexact(&a);
    let v: Value =
        serde_json::from_str(&o.stdout).unwrap_or_else(|e| panic!("bad JSON ({e}): {}", o.stdout));
    (o.code, v)
}

// ------------------------------------------------------------ equivalence

#[test]
fn ac01_equivalent_exit_0_with_certificate_that_check_cert_accepts() {
    let dir = std::env::temp_dir().join(format!("rexact_cli_ac01_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let cert = dir.join("c.json");
    let o = rexact(&[
        "equiv",
        "(a|b)*",
        "(a*b*)*",
        "--cert",
        cert.to_str().unwrap(),
    ]);
    assert_eq!(o.code, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.starts_with("EQUIVALENT\n"), "{}", o.stdout);
    assert!(o.stdout.contains("certificate:") && o.stdout.contains("derivative pairs"));
    let c = rexact(&["check-cert", cert.to_str().unwrap()]);
    assert_eq!(c.code, 0, "{}{}", c.stdout, c.stderr);
    assert!(c.stdout.starts_with("VALID"));

    // AC-09: a modified certificate is rejected with RX-E001, exit 5.
    let text = std::fs::read_to_string(&cert).unwrap();
    let start = text.find("\"pairs\":[").unwrap() + 9;
    std::fs::write(&cert, format!("{}]}}", &text[..start])).unwrap();
    let bad = rexact(&["check-cert", cert.to_str().unwrap()]);
    assert_eq!(bad.code, 5);
    assert!(bad.stderr.contains("RX-E001"), "{}", bad.stderr);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn ac02_not_equivalent_shows_abbc_and_exits_1() {
    let o = rexact(&["equiv", "(ab|a)(c|bc)", "a(bc|c)"]);
    assert_eq!(o.code, 1);
    assert!(o.stdout.starts_with("NOT EQUIVALENT\n"));
    assert!(
        o.stdout.contains("\"abbc\"  U+0061 U+0062 U+0062 U+0063"),
        "{}",
        o.stdout
    );
    assert!(o.stdout.contains("accepted by: first pattern only"));
    assert!(o.stdout.contains("independent matcher: confirmed"));
}

#[test]
fn ac03_ac04_equivalences() {
    for (a, b) in [("(a+)+", "a+"), ("[ab]{2,3}", "[ab][ab][ab]?")] {
        assert_eq!(rexact(&["equiv", a, b]).code, 0, "{a} vs {b}");
    }
}

#[test]
fn ac05_compare_a_star_a_plus() {
    let o = rexact(&["compare", "a*", "a+"]);
    assert_eq!(o.code, 1);
    assert!(
        o.stdout.starts_with("B IS STRICTLY CONTAINED IN A"),
        "{}",
        o.stdout
    );
    assert!(o.stdout.contains("only in A (shortest): \"\""));
    assert!(o
        .stdout
        .contains("only in B (shortest): none (proven empty)"));
    assert_eq!(rexact(&["compare", "a|b", "b|a"]).code, 0);
}

#[test]
fn ac06_set_expressions() {
    let o = rexact(&["empty", "--expr", "(a&!a)"]);
    assert_eq!(o.code, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.starts_with("EMPTY"));
    // A & !B compared directly.
    assert_eq!(rexact(&["empty", "--expr", "/a+/ & !/a*/"]).code, 0);
    let o = rexact(&["empty", "--expr", "/a*/ - /a+/"]);
    assert_eq!(o.code, 1);
    assert!(o.stdout.contains("\"\""), "{}", o.stdout);
    assert_eq!(rexact(&["equiv", "--expr", "/a|b/ & !/b/", "a"]).code, 0);
}

#[test]
fn ac08_state_limit_is_unknown_exit_2() {
    let o = rexact(&[
        "equiv",
        "(a|b)*a[ab]{8}",
        "(a*b*)*a[ab]{8}",
        "--limit-states",
        "10",
    ]);
    assert_eq!(o.code, 2, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.starts_with("UNKNOWN"));
    assert!(o.stdout.contains("RX-L001") && o.stdout.contains("--limit-states"));
}

#[test]
fn decision_queries() {
    assert_eq!(rexact(&["subset", "a", "a|b"]).code, 0);
    let o = rexact(&["subset", "a|b", "a"]);
    assert_eq!((o.code, o.stdout.starts_with("NOT SUBSET")), (1, true));
    assert!(o.stdout.contains("\"b\""));
    assert_eq!(rexact(&["disjoint", "a", "b"]).code, 0);
    assert_eq!(rexact(&["disjoint", "[ab]", "[bc]"]).code, 1);
    assert_eq!(rexact(&["empty", "[]"]).code, 0);
    assert_eq!(rexact(&["universal", "[\\s\\S]*"]).code, 0);
    assert_eq!(rexact(&["universal", "a*"]).code, 1);
}

// ----------------------------------------------------------------- witnesses

#[test]
fn ac10_ac11_witnesses() {
    let o = rexact(&["witness", "[a-c]{2}x", "--shortest"]);
    assert_eq!(o.code, 0);
    assert!(o.stdout.contains("\"aax\""), "{}", o.stdout);
    let o = rexact(&["witness", "[a-c]{2}x", "--k", "5"]);
    let lines: Vec<&str> = o.stdout.lines().filter(|l| l.contains("U+")).collect();
    let got: Vec<&str> = lines.iter().map(|l| l.split('"').nth(1).unwrap()).collect();
    assert_eq!(got, vec!["aax", "abx", "acx", "bax", "bbx"]);
}

#[test]
fn ac12_near_miss() {
    let (code, v) = json(&["witness", "[a-c]{2}x", "--near-miss", "5"]);
    assert_eq!(code, 0);
    assert_eq!(v["evidence"]["strings"].as_array().unwrap().len(), 5);
}

#[test]
fn ac13_random_is_deterministic_for_a_seed() {
    let a = rexact(&["witness", "[a-z]{8}", "--random", "3", "--seed", "7"]);
    let b = rexact(&["witness", "[a-z]{8}", "--random", "3", "--seed", "7"]);
    assert_eq!(a.stdout, b.stdout);
    assert!(a.stdout.contains("seed: 7"));
    assert_eq!(a.stdout.lines().filter(|l| l.contains("U+")).count(), 3);
    let c = rexact(&["witness", "[a-z]{8}", "--random", "3", "--seed", "8"]);
    assert_ne!(a.stdout, c.stdout);
}

#[test]
fn non_matching_witness() {
    let o = rexact(&["witness", "a*", "--non-matching"]);
    assert_eq!(o.code, 0);
    assert!(o.stdout.contains("U+0000"), "{}", o.stdout);
    assert_eq!(rexact(&["witness", "[]"]).code, 1);
}

// --------------------------------------------------------------------- errors

#[test]
fn ac35_backreference_is_unsupported_exit_4_with_position() {
    let o = rexact(&["equiv", "(a)\\1", "a"]);
    assert_eq!(o.code, 4);
    assert!(
        o.stderr.contains("RX-U001") && o.stderr.contains("line 1, column 4"),
        "{}",
        o.stderr
    );
}

#[test]
fn ac36_atomic_group() {
    let o = rexact(&["--dialect", "python", "equiv", "(?>a+)b", "a+b"]);
    assert_eq!(o.code, 4);
    assert!(o.stderr.contains("RX-U004"));
}

#[test]
fn ac37_38_hostile_inputs_finish_with_a_limit_error() {
    let o = rexact(&["equiv", "(a{1000}){1000}", "a"]);
    assert!(
        o.code == 2 || o.code == 3,
        "limit error or unknown, never a crash: {}",
        o.code
    );
    assert!(
        o.stderr.contains("RX-L004") || o.stdout.contains("RX-L004"),
        "{}{}",
        o.stdout,
        o.stderr
    );
    // Passed on stdin: 100,000 groups exceed the operating-system argument limit.
    let deep = format!("{}{}", "(".repeat(100_000), ")".repeat(100_000));
    let o = rexact_in(&["equiv", "-", "a"], Some(&deep));
    assert_eq!(o.code, 3);
    assert!(o.stderr.contains("RX-L006"), "{}", o.stderr);
}

#[test]
fn ac39_unclosed_class_has_a_caret_under_the_opener() {
    let o = rexact(&["equiv", "[", "a"]);
    assert_eq!(o.code, 3);
    assert!(o.stderr.contains("RX-P007"));
    assert!(o.stderr.contains("\n  [\n  ^"), "{}", o.stderr);
}

#[test]
fn usage_errors() {
    let o = rexact(&["--dialect", "perl", "equiv", "a", "b"]);
    assert_eq!(o.code, 3);
    assert!(o.stderr.contains("RX-P002") && o.stderr.contains("ecma"));
    assert_eq!(rexact(&["--mode", "weird", "equiv", "a", "b"]).code, 3);
    assert_eq!(rexact(&["equiv", "-f", "z", "a", "b"]).code, 3);
    assert_eq!(rexact(&["check-cert", "/nonexistent/cert.json"]).code, 6);
}

#[test]
fn json_errors_go_to_stdout_as_an_error_object() {
    let (code, v) = json(&["equiv", "[", "a"]);
    assert_eq!(code, 3);
    assert_eq!(v["verdict"], "error");
    assert_eq!(v["error"]["code"], "RX-P007");
    assert_eq!(v["error"]["position"]["line"], 1);
}

// ------------------------------------------------------------ inputs and flags

#[test]
fn patterns_from_stdin_and_files_and_literals() {
    let o = rexact_in(&["equiv", "-", "a+"], Some("(a+)+\n"));
    assert_eq!(o.code, 0, "{}{}", o.stdout, o.stderr);
    let dir = std::env::temp_dir().join(format!("rexact_cli_files_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("p.txt");
    std::fs::write(&f, "a|b\n").unwrap();
    let at = format!("@{}", f.display());
    assert_eq!(rexact(&["equiv", &at, "[ab]"]).code, 0);
    assert_eq!(rexact(&["equiv", "/a|b/", "/[ab]/", "--literal"]).code, 0);
    // Case-insensitivity applies to one side only here, so the languages differ.
    assert_eq!(
        rexact(&["equiv", "/[a-b]/gi", "/[ab]/", "--literal"]).code,
        1
    );
    assert_eq!(
        rexact(&["equiv", "/[a-b]/gi", "/[ab]/i", "--literal"]).code,
        0
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn ac07_python_digits_are_unicode_unless_ascii_flag() {
    // Python \d is Unicode: it differs from [0-9] with a non-ASCII digit as the witness.
    let o = rexact(&[
        "equiv",
        r"\d+",
        "[0-9]+",
        "--dialect-a",
        "python",
        "--dialect-b",
        "ecma",
    ]);
    assert_eq!(o.code, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("U+0660"), "{}", o.stdout); // ARABIC-INDIC DIGIT ZERO is the smallest
                                                          // With the ASCII flag on the Python side they are equal.
    let o = rexact(&[
        "equiv",
        r"\d+",
        "[0-9]+",
        "--dialect-a",
        "python",
        "--dialect-b",
        "ecma",
        "--flags-a",
        "a",
    ]);
    assert_eq!(o.code, 0, "{}{}", o.stdout, o.stderr);
    // ECMAScript \d is ASCII on both sides.
    assert_eq!(rexact(&["equiv", r"\d+", "[0-9]+"]).code, 0);
}

#[test]
fn case_insensitive_and_property_options() {
    let o = rexact(&["equiv", "[a-z]", "[a-zA-Z]", "-f", "i"]);
    assert_eq!(o.code, 0, "{}{}", o.stdout, o.stderr);
    // Kelvin sign: ECMAScript /iu folds it to k, legacy mode does not.
    assert_eq!(rexact(&["equiv", "k", "[kKK]", "-f", "iu"]).code, 0);
    assert_eq!(rexact(&["equiv", "k", "[kKK]", "-f", "i"]).code, 1);
    assert_eq!(rexact(&["equiv", r"\p{Lu}", "[A-Z]", "-f", "u"]).code, 1);
    assert_eq!(
        rexact(&["equiv", r"\p{Nd}", r"\p{Decimal_Number}", "-f", "u"]).code,
        0
    );
    let o = rexact(&["equiv", r"\p{Foo}", "a", "-f", "u"]);
    assert_eq!(o.code, 3);
    assert!(o.stderr.contains("RX-P008"), "{}", o.stderr);
}

#[test]
fn search_mode_and_alphabet_option() {
    let o = rexact(&["equiv", "ab", "a(b)", "--mode", "search"]);
    assert_eq!(o.code, 0);
    assert!(o.stdout.contains("spans"));
    let o = rexact(&["equiv", "..", "[\\s\\S]{2}", "--alphabet", "utf16"]);
    assert_eq!(o.code, 1);
    let o = rexact(&["equiv", "..", "[\\s\\S]{2}", "--alphabet", "unicode"]);
    assert_eq!(o.code, 1);
}

// ------------------------------------------------------------------- JSON etc.

#[test]
fn ac41_json_has_the_documented_fields_and_three_valued_verdict() {
    let cases: [&[&str]; 4] = [
        &["equiv", "a", "a"],
        &["equiv", "a", "b"],
        &[
            "equiv",
            "(a|b)*a[ab]{8}",
            "(a*b*)*a[ab]{8}",
            "--limit-states",
            "10",
        ],
        &["empty", "[]"],
    ];
    for args in cases {
        let (_, v) = json(args);
        assert_eq!(v["schema"], "rexact/1");
        assert!(
            ["proven", "refuted", "unknown"].contains(&v["verdict"].as_str().unwrap()),
            "{v}"
        );
        for key in [
            "command",
            "result",
            "alphabet",
            "mode",
            "unicode_version",
            "limits",
            "engine_models",
            "seed",
            "warnings",
        ] {
            assert!(v.get(key).is_some(), "missing {key} in {v}");
        }
        assert!(v["limits"].get("states").is_some() && v["limits"].get("hit").is_some());
    }
    let (_, v) = json(&["equiv", "a", "b"]);
    assert_eq!(v["evidence"]["counterexample"]["escaped"], "\"a\"");
    assert_eq!(v["evidence"]["accepted_by"], "A");
    let (_, v) = json(&[
        "equiv",
        "(a|b)*a[ab]{8}",
        "(a*b*)*a[ab]{8}",
        "--limit-states",
        "10",
    ]);
    assert_eq!(v["verdict"], "unknown");
    assert_eq!(v["limits"]["hit"], "RX-L001");
}

#[test]
fn json_certificate_is_embedded_and_verifiable() {
    let (_, v) = json(&["equiv", "(a|b)*", "(a*b*)*"]);
    let cert = v["evidence"]["certificate"].to_string();
    assert!(rexact_check::check_certificate(&cert).is_ok());
}

#[test]
fn ac42_info_lists_dialects_codes_and_matrix() {
    let (code, v) = json(&["info"]);
    assert_eq!(code, 0);
    assert_eq!(v["dialects"].as_array().unwrap().len(), 5);
    assert_eq!(v["error_codes"].as_array().unwrap().len(), 38);
    assert!(v["support_matrix"].as_array().unwrap().len() > 30);
    assert!(v.get("unicode_version").is_some());
}

#[test]
fn ac46_selftest_passes() {
    let o = rexact(&["selftest"]);
    assert_eq!(o.code, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.starts_with("PASS"));
}

#[test]
fn ac47_output_is_deterministic_and_has_no_colour_when_piped() {
    let a = rexact(&["equiv", "(ab|a)(c|bc)", "a(bc|c)"]);
    let b = rexact(&["equiv", "(ab|a)(c|bc)", "a(bc|c)"]);
    assert_eq!(a.stdout, b.stdout);
    assert!(!a.stdout.contains('\x1b'));
    let forced = rexact(&["equiv", "a", "b", "--color", "always"]);
    assert!(forced.stdout.contains('\x1b'));
    assert!(!rexact(&["equiv", "a", "b", "--color", "never"])
        .stdout
        .contains('\x1b'));
}

#[test]
fn help_shows_a_runnable_example_for_each_command() {
    for cmd in [
        "equiv",
        "compare",
        "subset",
        "disjoint",
        "empty",
        "universal",
        "witness",
        "check-cert",
    ] {
        let o = rexact(&[cmd, "--help"]);
        assert_eq!(o.code, 0, "{cmd}");
        assert!(
            o.stdout.contains("rexact ") && o.stdout.contains("Example"),
            "{cmd}: {}",
            o.stdout
        );
    }
}

#[test]
fn stats_flag_reports_elapsed_time() {
    let o = rexact(&["equiv", "a", "a", "--stats"]);
    assert!(o.stdout.contains("stats:") && o.stdout.contains("ms"));
    let (_, v) = json(&["equiv", "a", "a", "--stats"]);
    assert!(v["stats"]["elapsed_ms"].is_number());
}
