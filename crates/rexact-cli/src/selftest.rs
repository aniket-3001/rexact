//! `rexact selftest`: an embedded known-answer suite and a certificate round
//! trip (FR-G06). Exits non-zero on any failure.

use crate::app::{Done, Failure, SCHEMA};
use crate::cli::Common;
use rexact_analysis::{equiv, EquivOutcome, Options};
use rexact_syntax::error::{ErrorCode, RexactError};
use rexact_syntax::{Dialect, Flags, Pattern};
use serde_json::json;

fn es(p: &str) -> Option<Pattern> {
    Pattern::parse(p, Dialect::Ecma, Flags::none()).ok()
}

fn outcome(a: &str, b: &str, opt: &Options) -> Option<EquivOutcome> {
    equiv(&es(a)?, &es(b)?, opt).ok().map(|r| r.outcome)
}

pub fn run(c: &Common) -> Result<Done, Failure> {
    let opt = Options::default();
    let mut failures: Vec<String> = Vec::new();
    let mut checks = 0usize;
    let mut check = |name: &str, ok: bool| {
        checks += 1;
        if !ok {
            failures.push(name.to_string());
        }
    };

    for (a, b) in [
        ("(a|b)*", "(a*b*)*"),
        ("(a+)+", "a+"),
        ("[ab]{2,3}", "[ab][ab][ab]?"),
    ] {
        check(
            &format!("{a} == {b}"),
            matches!(outcome(a, b, &opt), Some(EquivOutcome::Equivalent(_))),
        );
    }
    match outcome("(ab|a)(c|bc)", "a(bc|c)", &opt) {
        Some(EquivOutcome::NotEquivalent { witness, .. }) => check(
            "(ab|a)(c|bc) != a(bc|c) with counterexample abbc",
            witness.symbols == vec![97, 98, 98, 99],
        ),
        _ => check("(ab|a)(c|bc) != a(bc|c)", false),
    }
    // Certificate round trip, and a corrupted copy must be rejected.
    match outcome("(a|b)*", "(a*b*)*", &opt) {
        Some(EquivOutcome::Equivalent(cert)) => {
            check(
                "certificate accepted by the independent checker",
                rexact_check::check_certificate(&cert.json).is_ok(),
            );
            let start = cert.json.find("\"pairs\":[").map(|i| i + 9).unwrap_or(0);
            let corrupted = format!("{}]}}", &cert.json[..start]);
            check(
                "corrupted certificate rejected",
                rexact_check::check_certificate(&corrupted).is_err(),
            );
        }
        _ => check("certificate round trip", false),
    }
    check(
        "witness simulation (a|b)*c",
        rexact_check::check_witness("(. (* [61-62]) [63])", &[97, 98, 99]) == Ok(true),
    );
    check(
        "unsupported construct is rejected",
        Pattern::parse("(a)\\1", Dialect::Ecma, Flags::none())
            .map(|_| ())
            .map_err(|e| e.kind)
            == Err(ErrorCode::U001),
    );

    if failures.is_empty() {
        let js = json!({"schema": SCHEMA, "command": "selftest", "verdict": "proven", "result": "PASS", "checks": checks, "seed": c.seed, "warnings": []});
        Ok(Done {
            exit: 0,
            text: format!("PASS\n  {checks} checks passed\n"),
            json: js,
        })
    } else {
        let mut e = RexactError::new(ErrorCode::X001);
        e.detail = Some(format!("selftest failed: {}", failures.join("; ")));
        Err(e.into())
    }
}
