//! docs/generated/* must equal what the program prints (NFR-D02).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::process::Command;

#[test]
fn generated_docs_match_the_program() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    for w in ["errors", "matrix", "commands"] {
        let out = Command::new(env!("CARGO_BIN_EXE_rexact"))
            .args(["gendoc", w])
            .output()
            .unwrap();
        assert!(out.status.success());
        let want = String::from_utf8(out.stdout).unwrap();
        let have = std::fs::read_to_string(format!("{root}/docs/generated/{w}.md"))
            .unwrap()
            .replace("\r\n", "\n");
        assert_eq!(
            have, want,
            "docs/generated/{w}.md is stale: run `rexact gendoc {w} > docs/generated/{w}.md`"
        );
    }
    let bad = Command::new(env!("CARGO_BIN_EXE_rexact"))
        .args(["gendoc", "nope"])
        .output()
        .unwrap();
    assert_eq!(bad.status.code(), Some(3));
}
