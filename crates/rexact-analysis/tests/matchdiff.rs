//! match-diff: leftmost-first and leftmost-longest spans agree with Go's regexp
//! (default and `Longest()`), and the search finds the shortest differing input.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use rexact_analysis::matchdiff::{match_diff, Semantics};
use rexact_analysis::sim::{compile, contexts, simulate_with, SimMode};
use rexact_analysis::Options;
use rexact_core::resolve;
use rexact_core::Limits;
use rexact_syntax::{Dialect, Flags, Pattern};
use std::io::Write;
use std::process::{Command, Stdio};

fn go_spans(p: &str, strs: &[String], longest: bool) -> Option<Vec<Option<(usize, usize)>>> {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../oracle/go-oracle/");
    let exe = ["go-oracle.exe", "go-oracle"]
        .iter()
        .map(|n| format!("{root}{n}"))
        .find(|p| std::path::Path::new(p).is_file());
    let Some(exe) = exe else {
        assert!(
            std::env::var_os("REXACT_REQUIRE_ENGINES").is_none(),
            "go oracle missing"
        );
        return None;
    };
    let j = |s: &str| {
        let mut o = String::from("\"");
        for c in s.chars() {
            match c {
                '"' => o.push_str("\\\""),
                '\\' => o.push_str("\\\\"),
                c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
                c => o.push(c),
            }
        }
        o.push('"');
        o
    };
    let payload = format!(
        "{{\"reqs\":[{{\"p\":{},\"spans\":true,\"longest\":{longest},\"strs\":[{}]}}]}}",
        j(p),
        strs.iter().map(|s| j(s)).collect::<Vec<_>>().join(",")
    );
    let mut child = Command::new(exe)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(payload.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    let arr = v[0].as_array()?;
    Some(
        arr.iter()
            .map(|x| {
                x.as_array().map(|a| {
                    (
                        a[0].as_u64().unwrap() as usize,
                        a[1].as_u64().unwrap() as usize,
                    )
                })
            })
            .collect(),
    )
}

fn strings(syms: &[&str], max: usize) -> Vec<String> {
    let mut all = vec![String::new()];
    let mut layer = vec![String::new()];
    for _ in 0..max {
        let mut next = Vec::new();
        for s in &layer {
            for c in syms {
                next.push(format!("{s}{c}"));
            }
        }
        all.extend(next.iter().cloned());
        layer = next;
    }
    all
}

fn big<F: FnOnce() + Send + 'static>(f: F) {
    std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(f)
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn both_semantics_agree_with_go_on_every_short_string() {
    big(|| {
        let pats = [
            "a|ab",
            "ab|a",
            "a*",
            "a*?",
            "(a|ab)(c|bcd)",
            "a+b*",
            "(a*)(ab)*",
            "a|b|ab|ba",
            "(ab|a)(bc|c)?",
            "x*",
            "b+?",
            "(a|b)*?c",
            "a?b?",
            "(?:a|aa)+",
            "a{1,2}b?",
            "ab?|b",
        ];
        let strs = strings(&["a", "b", "c", "x"], 5);
        let (mut compared, mut checks) = (0, 0);
        for p in pats {
            let Some(first) = go_spans(p, &strs, false) else {
                return;
            };
            let longest = go_spans(p, &strs, true).unwrap();
            let pat = Pattern::parse(p, Dialect::Go, Flags::none()).unwrap();
            let mut res = resolve(&pat, None, &Limits::default()).unwrap();
            let prog = compile(&res.root, 100_000).unwrap();
            for (i, s) in strs.iter().enumerate() {
                let input: Vec<u32> = s.chars().map(u32::from).collect();
                let ctx = contexts(&mut res.store, &input);
                for (want, long) in [(&first, false), (&longest, true)] {
                    let got = simulate_with(
                        &prog,
                        &res.store,
                        &ctx,
                        &input,
                        SimMode::Search,
                        5_000_000,
                        long,
                    );
                    assert!(!got.capped);
                    assert_eq!(got.matched, want[i], "{p} on {s:?} longest={long}");
                    checks += 1;
                }
            }
            compared += 1;
        }
        assert!(compared >= 10 && checks > 10_000, "{compared} {checks}");
    });
}

#[test]
fn search_finds_the_shortest_differing_input() {
    big(|| {
        let p = |t: &str| Pattern::parse(t, Dialect::Ecma, Flags::none()).unwrap();
        let o = Options::default();
        let a = p("a|ab");
        let r = match_diff(
            (&a, Semantics::First),
            (&a, Semantics::Longest),
            &o,
            6,
            100_000,
        )
        .unwrap();
        let f = r.found.unwrap();
        assert_eq!(f.input.escaped(), "\"ab\"");
        assert_eq!((f.a, f.b), (Some((0, 1)), Some((0, 2))));
        // Patterns that agree in both semantics on all short inputs: nothing found.
        let b = p("a+");
        let r = match_diff(
            (&b, Semantics::First),
            (&b, Semantics::Longest),
            &o,
            5,
            100_000,
        )
        .unwrap();
        assert!(r.found.is_none() && r.examined > 10);
        // Two different patterns, same semantics.
        let (x, y) = (p("a|ab"), p("ab|a"));
        let r = match_diff(
            (&x, Semantics::First),
            (&y, Semantics::First),
            &o,
            5,
            100_000,
        )
        .unwrap();
        assert_eq!(r.found.unwrap().input.escaped(), "\"ab\"");
        // The input cap is reported, not silently ignored.
        let r = match_diff((&b, Semantics::First), (&b, Semantics::Longest), &o, 9, 20).unwrap();
        assert!(r.capped && r.examined == 20);
    });
}
