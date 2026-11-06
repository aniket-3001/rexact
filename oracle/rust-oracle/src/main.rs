//! Reference-engine oracle for the Rust `regex` crate and PCRE2.
//!
//! stdin:  {"engine": "rust" | "pcre2",
//!          "reqs": [{"p": "<pattern>", "flags": "imsxu", "strs": ["..."]}]}
//! stdout: one entry per request: null when the engine rejects the pattern,
//!         otherwise an array with 1/0 per string (does the pattern match the
//!         WHOLE string?). Never part of the product (RULE-18).
use serde_json::{json, Value};

fn rust_regex(p: &str, flags: &str, wrap: bool) -> Option<regex::Regex> {
    // With strings to match, the pattern is wrapped so that it must match the
    // whole input; without strings it is compiled bare (a pure syntax check).
    let src = if wrap { format!(r"\A(?:{p})\z") } else { p.to_string() };
    let mut b = regex::RegexBuilder::new(&src);
    b.case_insensitive(flags.contains('i'))
        .multi_line(flags.contains('m'))
        .dot_matches_new_line(flags.contains('s'))
        .ignore_whitespace(flags.contains('x'))
        .unicode(!flags.contains('a'));
    b.build().ok()
}

fn pcre(p: &str, flags: &str, wrap: bool) -> Option<pcre2::bytes::Regex> {
    let mut b = pcre2::bytes::RegexBuilder::new();
    b.caseless(flags.contains('i'))
        .multi_line(flags.contains('m'))
        .dotall(flags.contains('s'))
        .extended(flags.contains('x'));
    if flags.contains('u') {
        b.utf(true).ucp(true);
    }
    let src = if wrap { format!(r"\A(?:{p})\z") } else { p.to_string() };
    b.build(&src).ok()
}

/// Which single characters does the pattern match in full? Ranges of code
/// points (scalar values; PCRE2 without `u` tests the bytes 0..=255).
fn charset(engine: &str, p: &str, flags: &str) -> Value {
    let mut ranges: Vec<(u32, u32)> = Vec::new();
    let mut push = |c: u32| match ranges.last_mut() {
        Some(r) if r.1 + 1 == c => r.1 = c,
        _ => ranges.push((c, c)),
    };
    if engine == "rust" {
        let Some(re) = rust_regex(p, flags, true) else { return Value::Null };
        for c in 0..=0x10FFFFu32 {
            if let Some(ch) = char::from_u32(c) {
                let mut buf = [0u8; 4];
                if re.is_match(ch.encode_utf8(&mut buf)) {
                    push(c);
                }
            }
        }
    } else {
        let Some(re) = pcre(p, flags, true) else { return Value::Null };
        if flags.contains('u') {
            for c in 0..=0x10FFFFu32 {
                if let Some(ch) = char::from_u32(c) {
                    let mut buf = [0u8; 4];
                    if re.is_match(ch.encode_utf8(&mut buf).as_bytes()).unwrap_or(false) {
                        push(c);
                    }
                }
            }
        } else {
            for c in 0..=255u32 {
                if re.is_match(&[c as u8]).unwrap_or(false) {
                    push(c);
                }
            }
        }
    }
    json!(ranges)
}

fn main() {
    let mut input = String::new();
    std::io::Read::read_to_string(&mut std::io::stdin(), &mut input).expect("stdin");
    let req: Value = serde_json::from_str(&input).expect("json");
    let engine = req["engine"].as_str().unwrap_or("rust");
    let mut out = Vec::new();
    for r in req["reqs"].as_array().expect("reqs") {
        if r["charset"].as_bool().unwrap_or(false) {
            out.push(charset(engine, r["p"].as_str().unwrap_or(""), r["flags"].as_str().unwrap_or("")));
            continue;
        }
        let p = r["p"].as_str().unwrap_or("");
        let flags = r["flags"].as_str().unwrap_or("");
        let strs: Vec<&str> = r["strs"].as_array().map(|a| a.iter().filter_map(|s| s.as_str()).collect()).unwrap_or_default();
        let res: Value = if engine == "rust" {
            match rust_regex(p, flags, !strs.is_empty()) {
                None => Value::Null,
                Some(re) => json!(strs.iter().map(|s| u8::from(re.is_match(s))).collect::<Vec<_>>()),
            }
        } else {
            match pcre(p, flags, !strs.is_empty()) {
                None => Value::Null,
                Some(re) => json!(strs
                    .iter()
                    .map(|s| match re.is_match(s.as_bytes()) { Ok(b) => u8::from(b), Err(_) => 2 })
                    .collect::<Vec<_>>()),
            }
        };
        out.push(res);
    }
    println!("{}", serde_json::to_string(&out).expect("serialise"));
}
