//! Cross-dialect behaviour through the real binary: the same pattern text
//! means different things in different dialects, and constructs the language
//! engine cannot analyse are rejected with the dialect's own codes.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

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
        .expect("spawn rexact");
    Out {
        code: o.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&o.stdout).to_string(),
        stderr: String::from_utf8_lossy(&o.stderr).to_string(),
    }
}

#[test]
fn word_class_differs_between_dialects() {
    // \w is ASCII in Go and ECMAScript, Unicode in Rust and Python.
    let o = rexact(
        &[r"\w", "--dialect-a", "go", "--dialect-b", "rust"]
            .iter()
            .fold(vec!["equiv", r"\w"], |mut v, a| {
                v.push(a);
                v
            }),
    );
    assert_eq!(o.code, 1, "{}{}", o.stdout, o.stderr);
    assert!(
        o.stdout.contains("accepted by: second pattern only"),
        "{}",
        o.stdout
    );
    assert_eq!(
        rexact(&[
            "equiv",
            r"\w",
            r"\w",
            "--dialect-a",
            "go",
            "--dialect-b",
            "ecma"
        ])
        .code,
        0
    );
    assert_eq!(
        rexact(&[
            "equiv",
            r"\w",
            r"\w",
            "--dialect-a",
            "rust",
            "--dialect-b",
            "python"
        ])
        .code,
        1
    );
    // With ASCII mode on both sides Rust and Python agree again.
    let o = rexact(&[
        "equiv",
        r"\w",
        r"\w",
        "--dialect-a",
        "rust",
        "--dialect-b",
        "python",
        "--flags-a",
        "a",
        "--flags-b",
        "a",
    ]);
    assert_eq!(o.code, 0, "{}{}", o.stdout, o.stderr);
}

#[test]
fn pcre2_works_on_bytes_unless_utf_mode_is_requested() {
    // Without `u` a non-ASCII character is several bytes, so `..` matches it; with `u` it is one character.
    let bytes = rexact(&[
        "--dialect",
        "pcre2",
        "equiv",
        "..",
        r"[\x00-\xFF]{2}",
        "--flags",
        "s",
    ]);
    assert_eq!(bytes.code, 0, "{}{}", bytes.stdout, bytes.stderr);
    assert!(
        rexact(&[
            "--dialect",
            "pcre2",
            "equiv",
            "..",
            r"[\s\S]{2}",
            "--flags",
            "u"
        ])
        .code
            == 1
    );
}

#[test]
fn unsupported_constructs_name_their_codes_across_dialects() {
    for (d, p, code) in [
        ("pcre2", r"(a)\1", "RX-U001"),
        ("pcre2", "(?R)", "RX-U002"),
        ("pcre2", "(?>a)", "RX-U004"),
        ("python", "(?>a)", "RX-U004"),
        ("go", r"(a)\1", "RX-P004"),
        ("rust", "(?=a)", "RX-P001"),
    ] {
        let o = rexact(&["--dialect", d, "equiv", p, "a"]);
        assert!(o.stderr.contains(code), "{d} {p}: {}", o.stderr);
    }
}
