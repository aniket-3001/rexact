//! JSON-in, JSON-out entry point shared by the WebAssembly build and native
//! tests (AC-45: both must produce byte-identical output).
//!
//! Request: `{"fn": "equiv"|"compare"|"redos"|"lint", "a": "...", "b": "...",
//! "dialect": "ecma", "flags": "", "mode": "full"|"search"}`.
//! Errors are returned as `{"error": {"code", "message", "span", "remedy"}}`.

use rexact_analysis::decide::{Decision, Relation};
use rexact_analysis::redos::{analyze, Class};
use rexact_analysis::{compare, equiv, EquivOutcome, Options, Witness};
use rexact_core::Mode;
use rexact_syntax::error::RexactError;
use rexact_syntax::{Dialect, Flags, Pattern};
use serde_json::{json, Value};

fn err(e: &RexactError) -> Value {
    json!({"error": {
        "code": e.kind.code(), "message": e.kind.meaning(), "detail": e.detail,
        "span": e.position.map(|(l, c)| json!({"line": l, "column": c})), "remedy": e.kind.remedy()
    }})
}

fn bad(msg: &str) -> Value {
    json!({"error": {"code": "RX-C003", "message": msg, "detail": null, "span": null, "remedy": "see docs/06"}})
}

fn pat(req: &Value, key: &str) -> Result<Pattern, RexactError> {
    let text = req[key].as_str().unwrap_or("");
    let d = Dialect::from_name(req["dialect"].as_str().unwrap_or("ecma"))?;
    let (fl, _) = Flags::from_letters(d, req["flags"].as_str().unwrap_or(""))?;
    Pattern::parse(text, d, fl)
}

fn w(x: &Witness) -> Value {
    json!({"text": x.escaped()})
}

fn run(req: &Value) -> Result<Value, RexactError> {
    let f = req["fn"].as_str().unwrap_or("");
    // ReDoS defaults to search mode, like the command line.
    let mode = match (req["mode"].as_str(), f) {
        (Some("search"), _) | (None, "redos") => Mode::Search,
        _ => Mode::Full,
    };
    let opt = Options {
        mode,
        ..Options::default()
    };
    let head = |verdict: &str, result: &str| {
        json!({
            "schema": "rexact/1", "command": f, "verdict": verdict, "result": result,
            "unicode_version": rexact_unicode::UNICODE_VERSION,
            "mode": if mode == Mode::Full { "full" } else { "search" }
        })
    };
    match f {
        "equiv" => {
            let (a, b) = (pat(req, "a")?, pat(req, "b")?);
            let r = equiv(&a, &b, &opt)?;
            let mut v = match &r.outcome {
                EquivOutcome::Equivalent(c) => {
                    let mut v = head("proven", "EQUIVALENT");
                    v["certificate_pairs"] = json!(c.pairs);
                    v
                }
                EquivOutcome::NotEquivalent {
                    witness,
                    accepted_by,
                } => {
                    let mut v = head("refuted", "NOT_EQUIVALENT");
                    v["counterexample"] = w(witness);
                    v["accepted_by"] = json!(format!("{accepted_by:?}"));
                    v
                }
                EquivOutcome::Unknown(c) => {
                    let mut v = head("unknown", "UNKNOWN");
                    v["limit"] = json!(c.code());
                    v
                }
            };
            v["notes"] = json!(r.notes);
            Ok(v)
        }
        "compare" => {
            let (a, b) = (pat(req, "a")?, pat(req, "b")?);
            let c = compare(&a, &b, &opt)?;
            let name = match c.relation {
                Relation::Equal => "EQUAL",
                Relation::ASubsetOfB => "A_SUBSET_OF_B",
                Relation::BSubsetOfA => "B_SUBSET_OF_A",
                Relation::Overlapping => "OVERLAPPING",
                Relation::Disjoint => "DISJOINT",
                Relation::Unknown => "UNKNOWN",
            };
            let region = |d: &Decision| match d {
                Decision::Fails(x) => w(x),
                _ => Value::Null,
            };
            let mut v = head(
                if c.relation == Relation::Unknown {
                    "unknown"
                } else {
                    "proven"
                },
                name,
            );
            v["a_only"] = region(&c.a_only);
            v["b_only"] = region(&c.b_only);
            v["both"] = region(&c.both);
            Ok(v)
        }
        "redos" => {
            let a = pat(req, "a")?;
            let r = analyze(&a, &opt)?;
            let mut v = head(
                if r.class == Class::Linear {
                    "proven"
                } else {
                    "refuted"
                },
                &r.class.label(),
            );
            v["span"] = json!(r.span.map(|(s, e)| [s + 1, e]));
            if let Some(at) = &r.attack {
                let t = |x: &[u32]| Witness::new(x.to_vec(), r.alphabet).escaped();
                v["attack"] =
                    json!({"prefix": t(&at.prefix), "pump": t(&at.pump), "suffix": t(&at.suffix)});
            }
            v["steps"] = json!(r.samples);
            v["predicted"] = json!(true);
            Ok(v)
        }
        "lint" => {
            let a = pat(req, "a")?;
            let n = rexact_analysis::lint::lint(&a).len();
            let mut v = head("proven", "LINT");
            v["findings"] = json!(n);
            Ok(v)
        }
        _ => Ok(bad("unknown function; valid: equiv, compare, redos, lint")),
    }
}

/// Handle one request given as JSON text; always returns JSON text.
pub fn call(request: &str) -> String {
    let out = match serde_json::from_str::<Value>(request) {
        Err(e) => bad(&format!("request is not valid JSON: {e}")),
        Ok(req) => run(&req).unwrap_or_else(|e| err(&e)),
    };
    serde_json::to_string(&out).unwrap_or_else(|_| "{}".into())
}

#[cfg(test)]
mod tests {
    use super::call;

    #[test]
    fn equiv_and_errors() {
        let r = call(r#"{"fn":"equiv","a":"(a|b)*","b":"(a*b*)*"}"#);
        assert!(r.contains("\"EQUIVALENT\""), "{r}");
        let r = call(r#"{"fn":"equiv","a":"[","b":"a"}"#);
        assert!(r.contains("RX-P007"), "{r}");
        let r = call(r#"{"fn":"redos","a":"(a+)+$"}"#);
        assert!(r.contains("EXPONENTIAL"), "{r}");
        assert!(call("nope").contains("RX-C003"));
    }
}
