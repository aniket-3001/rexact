//! Commands added in M7: dialects, explain, trace, automaton, diff, simplify, lint.

use crate::app::{
    header_pub, notes_text_pub, witness_json_pub, Done, Failure, SCHEMA, UNICODE_VERSION,
};
use crate::cli::Common;
use rexact_analysis::dialects::{dialects, Basis};
use rexact_analysis::explain::{explain, export, trace, Export};
use rexact_analysis::lint::{lint, RULES};
use rexact_analysis::synth::{diff, simplify};
use rexact_analysis::{prepare, Options, Source, Witness};
use rexact_core::Language;
use rexact_syntax::error::{ErrorCode, RexactError};
use rexact_syntax::{Dialect, Flags, Pattern};
use serde_json::{json, Value};

type Res = Result<Done, Failure>;

fn base(cmd: &str, verdict: &str, result: &str, c: &Common) -> Value {
    json!({"schema": SCHEMA, "command": cmd, "verdict": verdict, "result": result,
           "unicode_version": UNICODE_VERSION, "seed": c.seed, "warnings": []})
}

/// `rexact dialects PATTERN`
pub fn run_dialects(text: &str, c: &Common, opt: &Options) -> Res {
    let r = dialects(text, &c.flags, opt);
    let mut out = String::new();
    let any = !r.divergences.is_empty();
    out.push_str(if any {
        "DIVERGENT\n"
    } else if r.unknown.is_empty() {
        "CONSISTENT\n"
    } else {
        "UNKNOWN\n"
    });
    out.push_str(&format!("  pattern text: {text}\n  readings that agree:\n"));
    for g in &r.groups {
        out.push_str(&format!("    {}\n", g.join(", ")));
    }
    for d in &r.divergences {
        let w = Witness::new(
            d.input.chars().map(|c| c as u32).collect(),
            rexact_core::Alphabet::Unicode,
        );
        out.push_str(&format!(
            "  [{}] vs [{}]: input {} is accepted by {} only{}\n    cause: {}\n",
            d.a.join(", "),
            d.b.join(", "),
            w.escaped(),
            if d.accepted_by_a {
                d.a.join(", ")
            } else {
                d.b.join(", ")
            },
            if d.basis == Basis::Search {
                " (found by bounded search)"
            } else {
                ""
            },
            d.cause
        ));
    }
    for (a, b, why) in &r.unknown {
        out.push_str(&format!("  unknown: {a} vs {b}: {why}\n"));
    }
    for x in &r.rejected {
        out.push_str(&format!(
            "  not analysed: {} ({}: {})\n",
            x.label,
            x.code,
            x.message.split(" (").next().unwrap_or("")
        ));
    }
    let exit = if any {
        1
    } else if r.unknown.is_empty() {
        0
    } else {
        2
    };
    let mut js = base(
        "dialects",
        if any {
            "refuted"
        } else if r.unknown.is_empty() {
            "proven"
        } else {
            "unknown"
        },
        if any { "DIVERGENT" } else { "CONSISTENT" },
        c,
    );
    js["evidence"] = json!({
        "groups": r.groups,
        "divergences": r.divergences.iter().map(|d| json!({"a": d.a, "b": d.b, "input": d.input, "accepted_by_a": d.accepted_by_a, "cause": d.cause, "basis": if d.basis == Basis::Exact {"exact"} else {"bounded-search"}})).collect::<Vec<_>>(),
        "unknown": r.unknown.iter().map(|(a, b, w)| json!({"a": a, "b": b, "reason": w})).collect::<Vec<_>>(),
        "rejected": r.rejected.iter().map(|x| json!({"reading": x.label, "code": x.code, "message": x.message})).collect::<Vec<_>>()
    });
    Ok(Done {
        exit,
        text: out,
        json: js,
    })
}

/// `rexact explain A`
pub fn run_explain(p: &Pattern, c: &Common, opt: &Options) -> Res {
    let e = explain(p, opt)?;
    let mut t = format!(
        "{}\n  alphabet: {}\n  tokens:\n",
        e.summary,
        e.alphabet.name()
    );
    for k in &e.tokens {
        t.push_str(&format!(
            "    {}{:<14} {}\n",
            "  ".repeat(k.depth),
            k.text,
            k.meaning
        ));
    }
    t.push_str(&format!(
        "  automaton: {} minimal states, {} symbol classes\n",
        e.min_states, e.classes
    ));
    let mut js = base("explain", "proven", "EXPLAINED", c);
    js["result_detail"] = json!({"summary": e.summary, "alphabet": e.alphabet.name(), "min_states": e.min_states, "classes": e.classes,
        "tokens": e.tokens.iter().map(|k| json!({"text": k.text, "meaning": k.meaning, "depth": k.depth})).collect::<Vec<_>>()});
    Ok(Done {
        exit: 0,
        text: t,
        json: js,
    })
}

/// `rexact trace A INPUT`
pub fn run_trace(src: &dyn Source, input: &str, c: &Common, opt: &Options) -> Res {
    let tr = trace(src, input, opt)?;
    let mut t = format!(
        "{}\n{}",
        if tr.accepted { "ACCEPTED" } else { "REJECTED" },
        header_pub(tr.alphabet, opt.mode)
    );
    t.push_str(&format!("  input: {}\n", tr.input.escaped()));
    for (i, s) in tr.steps.iter().enumerate() {
        let ch = Witness::new(vec![s.symbol], tr.alphabet).escaped();
        t.push_str(&format!(
            "  {:>3}  {:<10} {}{}\n",
            i + 1,
            ch,
            if s.dead {
                "DEAD: no continuation can match".to_string()
            } else {
                format!("remaining: {}", s.residual)
            },
            if s.accepting && !s.dead {
                "   [accepting here]"
            } else {
                ""
            }
        ));
    }
    if let Some(i) = tr.failed_at {
        t.push_str(&format!(
            "  failure: matching became impossible at character {} of the input\n",
            i + 1
        ));
    } else if tr.accepted {
        t.push_str("  the whole input is accepted\n");
    } else {
        t.push_str("  the input ends before the pattern can finish\n");
    }
    let mut js = base(
        "trace",
        if tr.accepted { "proven" } else { "refuted" },
        if tr.accepted { "ACCEPTED" } else { "REJECTED" },
        c,
    );
    js["evidence"] = json!({"steps": tr.steps.iter().map(|s| json!({"symbol": s.symbol, "residual": s.residual, "dead": s.dead, "accepting": s.accepting})).collect::<Vec<_>>(), "failed_at": tr.failed_at});
    Ok(Done {
        exit: if tr.accepted { 0 } else { 1 },
        text: t,
        json: js,
    })
}

/// `rexact automaton A --export dot|mermaid|svg|json`
pub fn run_automaton(src: &dyn Source, fmt: &str, cap: usize, c: &Common, opt: &Options) -> Res {
    let format = match fmt {
        "dot" => Export::Dot,
        "mermaid" => Export::Mermaid,
        "svg" => Export::Svg,
        "json" => Export::Json,
        other => {
            let mut e = RexactError::new(ErrorCode::C003);
            e.detail = Some(format!(
                "unknown automaton format '{other}'; valid: dot, mermaid, svg, json"
            ));
            return Err(e.into());
        }
    };
    let prep = prepare(&[src], opt)?;
    let mut lang = Language::from_parts(prep.store, prep.roots[0], prep.alphabet, &opt.limits)?;
    let m = lang.minimal()?;
    let (text, note) = export(&m, format, cap);
    if let Some(n) = &note {
        eprintln!("note: {n}");
    }
    let mut js = base("automaton", "proven", "EXPORTED", c);
    js["evidence"] = json!({"format": fmt, "states": m.num_states(), "classes": m.num_classes(), "truncated": note.is_some(), "content": text});
    Ok(Done {
        exit: 0,
        text,
        json: js,
    })
}

fn region_text(label: &str, r: &rexact_analysis::synth::Region) -> String {
    let mut s = String::new();
    if r.empty {
        s.push_str(&format!("  {label}: nothing (empty)\n"));
        return s;
    }
    s.push_str(&format!("  {label}:\n"));
    for w in &r.examples {
        s.push_str(&format!(
            "    example {}  {}\n",
            w.escaped(),
            w.code_points()
        ));
    }
    match &r.pattern {
        Ok(p) => s.push_str(&format!("    pattern (proven): {p}\n")),
        Err(code) => s.push_str(&format!(
            "    pattern: not shown ({} {}; examples above are still valid)\n",
            code.code(),
            code.meaning()
        )),
    }
    s
}

fn region_json(r: &rexact_analysis::synth::Region) -> Value {
    json!({"empty": r.empty, "examples": r.examples.iter().map(witness_json_pub).collect::<Vec<_>>(),
           "pattern": r.pattern.as_ref().ok(), "pattern_error": r.pattern.as_ref().err().map(|c| c.code())})
}

/// `rexact diff A B`
pub fn run_diff(
    a: &dyn Source,
    b: &dyn Source,
    dialect: Dialect,
    flags: Flags,
    count: usize,
    c: &Common,
    opt: &Options,
) -> Res {
    let d = diff(a, b, dialect, flags, count, opt)?;
    let same = d.a_minus_b.empty && d.b_minus_a.empty;
    let mut t = format!("{}\n", if same { "NO DIFFERENCE" } else { "DIFFERENT" });
    t.push_str(&region_text("in A but not B", &d.a_minus_b));
    t.push_str(&region_text("in B but not A", &d.b_minus_a));
    t.push_str(&header_pub(d.alphabet, rexact_core::Mode::Full));
    t.push_str(&notes_text_pub(&d.notes));
    let mut js = base(
        "diff",
        if same { "proven" } else { "refuted" },
        if same { "NO_DIFFERENCE" } else { "DIFFERENT" },
        c,
    );
    js["evidence"] =
        json!({"a_minus_b": region_json(&d.a_minus_b), "b_minus_a": region_json(&d.b_minus_a)});
    Ok(Done {
        exit: if same { 0 } else { 1 },
        text: t,
        json: js,
    })
}

/// `rexact simplify A`
pub fn run_simplify(p: &Pattern, dialect: Dialect, flags: Flags, c: &Common, opt: &Options) -> Res {
    let r = simplify(p, dialect, flags, opt)?;
    let (t, js) = match &r.simplified {
        Some(s) => (
            format!("SIMPLIFIED\n  {s}\n  proven equivalent to the original ({} -> {} characters, full mode)\n{}", r.original_len, s.chars().count(), header_pub(r.alphabet, rexact_core::Mode::Full)),
            {
                let mut j = base("simplify", "proven", "SIMPLIFIED", c);
                j["evidence"] = json!({"pattern": s, "original_length": r.original_len, "length": s.chars().count()});
                j
            },
        ),
        None => (
            format!("NO IMPROVEMENT\n  {}\n", r.reason),
            {
                let mut j = base("simplify", "proven", "NO_IMPROVEMENT", c);
                j["evidence"] = json!({"reason": r.reason});
                j
            },
        ),
    };
    Ok(Done {
        exit: 0,
        text: t,
        json: js,
    })
}

/// `rexact lint A`
pub fn run_lint(p: &Pattern, c: &Common) -> Res {
    let findings = lint(p);
    let mut t = if findings.is_empty() {
        "CLEAN\n  no pitfalls found\n".to_string()
    } else {
        format!("{} FINDING(S)\n", findings.len())
    };
    let chars: Vec<char> = p.source.chars().collect();
    for f in &findings {
        let piece: String = chars
            .get(f.start..f.end.min(chars.len()))
            .unwrap_or(&[])
            .iter()
            .collect();
        t.push_str(&format!(
            "  {} at {}-{} `{}`: {}\n",
            f.rule,
            f.start + 1,
            f.end,
            piece,
            f.message
        ));
    }
    let mut js = base(
        "lint",
        if findings.is_empty() {
            "proven"
        } else {
            "refuted"
        },
        if findings.is_empty() {
            "CLEAN"
        } else {
            "FINDINGS"
        },
        c,
    );
    js["evidence"] = json!({"findings": findings.iter().map(|f| json!({"rule": f.rule, "start": f.start, "end": f.end, "message": f.message})).collect::<Vec<_>>(),
        "rules": RULES.iter().map(|(i, d)| json!({"id": i, "description": d})).collect::<Vec<_>>()});
    Ok(Done {
        exit: if findings.is_empty() { 0 } else { 1 },
        text: t,
        json: js,
    })
}
