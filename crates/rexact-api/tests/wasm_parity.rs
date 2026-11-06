//! AC-45: the WebAssembly build and the native build give byte-identical JSON.
//! Needs `cargo build -p rexact-wasm --target wasm32-unknown-unknown --release`
//! and Node; the gate sets REXACT_REQUIRE_WASM=1 so a missing build is a failure there.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use std::io::Write;
use std::process::{Command, Stdio};

fn unhex(s: &str) -> String {
    s.split(' ')
        .filter(|h| !h.is_empty())
        .map(|h| char::from_u32(u32::from_str_radix(h, 16).unwrap()).unwrap())
        .collect()
}

#[test]
fn wasm_and_native_agree_byte_for_byte() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let wasm = format!("{root}/target/wasm32-unknown-unknown/release/rexact_wasm.wasm");
    let required = std::env::var_os("REXACT_REQUIRE_WASM").is_some();
    if !std::path::Path::new(&wasm).is_file()
        || Command::new("node").arg("--version").output().is_err()
    {
        assert!(!required, "wasm build or node missing");
        eprintln!("skipped: no wasm build or node");
        return;
    }
    let dir = std::env::temp_dir().join(format!("rexact_wasm_parity_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(&wasm, dir.join("rexact.wasm")).unwrap();
    for f in ["index.js", "raw.js"] {
        std::fs::copy(format!("{root}/npm/rexact/{f}"), dir.join(f)).unwrap();
    }
    let mut reqs: Vec<String> = Vec::new();
    let tsv = std::fs::read_to_string(format!("{root}/corpus/equiv_pairs.tsv")).unwrap();
    for line in tsv.lines().filter(|l| !l.starts_with('#')).take(200) {
        let c: Vec<&str> = line.split('\t').collect();
        if c.len() < 3 {
            continue;
        }
        for f in ["equiv", "compare"] {
            reqs.push(
                serde_json::json!({"fn": f, "dialect": c[0], "a": unhex(c[1]), "b": unhex(c[2])})
                    .to_string(),
            );
        }
    }
    for p in [
        "(a+)+$",
        "a*a*a*b",
        "^[a-z]+$",
        "(x+x+)+y",
        r"(\w+\s?)*$",
        "[",
        "(?<=a)b",
        r"\p{Foo}",
    ] {
        reqs.push(serde_json::json!({"fn": "redos", "a": p}).to_string());
        reqs.push(serde_json::json!({"fn": "lint", "a": p}).to_string());
        for f in ["dialects", "explain", "automaton"] {
            reqs.push(serde_json::json!({"fn": f, "a": p}).to_string());
        }
        reqs.push(serde_json::json!({"fn": "trace", "a": p, "input": "aab"}).to_string());
    }
    reqs.push("not json".into());
    let mut child = Command::new("node")
        .arg(dir.join("raw.js"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(reqs.join("\n").as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let got = String::from_utf8(out.stdout).unwrap();
    let got: Vec<&str> = got.lines().collect();
    assert_eq!(got.len(), reqs.len());
    for (r, g) in reqs.iter().zip(got) {
        assert_eq!(rexact_api::call(r), g, "request {r}");
    }
}
