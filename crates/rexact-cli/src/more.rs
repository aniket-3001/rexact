//! Commands added in M7: dialects, explain, trace, automaton, diff, simplify, lint.

use crate::app::{
    header_pub, notes_text_pub, witness_json_pub, Done, Failure, SCHEMA, UNICODE_VERSION,
};
use crate::cli::Common;
use rexact_analysis::dialects::{dialects, Basis};
use rexact_analysis::explain::{explain, export, trace, Export};
use rexact_analysis::lint::{lint, RULES};
use rexact_analysis::redos::{analyze, fit_times, predict, Attack, Class};
use rexact_analysis::repair::repair;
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

// ------------------------------------------------------------------- redos

/// Options of the `redos` command.
pub struct RedosArgs {
    pub engine: Option<String>,
    pub verify: bool,
    pub budget_length: Option<usize>,
    pub budget_steps: Option<u64>,
    pub verify_timeout: u64,
}

const BACKTRACKING: [(&str, Dialect); 3] = [
    ("backtracking-ecma", Dialect::Ecma),
    ("backtracking-python", Dialect::Python),
    ("backtracking-pcre2", Dialect::Pcre2),
];
const LINEAR_ENGINES: [&str; 3] = ["go", "rust", "re2"];

fn commas(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn sym_text(v: &[u32], alphabet: rexact_core::Alphabet) -> String {
    Witness::new(v.to_vec(), alphabet).escaped()
}

/// Smallest repetition count whose input exceeds the step budget, searched up to the length budget.
pub(crate) fn budget_threshold(
    p: &Pattern,
    attack: &Attack,
    max_len: usize,
    budget: u64,
    opt: &Options,
) -> Option<(usize, usize)> {
    let unit = attack.pump.len().max(1);
    let max_n = max_len.saturating_sub(attack.prefix.len() + attack.suffix.len()) / unit;
    let exceeds = |n: usize| {
        predict(p, attack, n, opt, budget)
            .map(|(_, capped)| capped)
            .unwrap_or(false)
    };
    if !exceeds(max_n) {
        return None;
    }
    let (mut lo, mut hi) = (0usize, max_n);
    while lo + 1 < hi {
        let mid = (lo + hi) / 2;
        if exceeds(mid) {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    Some((hi, attack.prefix.len() + hi * unit + attack.suffix.len()))
}

/// `rexact redos A`
pub fn run_redos(text: &str, pat: &Pattern, args: &RedosArgs, c: &Common, opt: &Options) -> Res {
    let wanted = |m: &str| args.engine.as_deref().map_or(true, |e| e == m);
    if let Some(e) = args.engine.as_deref() {
        let known = BACKTRACKING.iter().map(|b| b.0).chain(LINEAR_ENGINES);
        if !known.clone().any(|k| k == e) {
            let mut err = RexactError::new(ErrorCode::C003);
            err.detail = Some(format!(
                "unknown engine model '{e}'; valid: {}",
                known.collect::<Vec<_>>().join(", ")
            ));
            return Err(err.into());
        }
    }
    // Analyse the pattern text under each backtracking model's own dialect.
    let mut rows: Vec<(
        String,
        Dialect,
        Pattern,
        rexact_analysis::redos::RedosReport,
    )> = Vec::new();
    for (model, dialect) in BACKTRACKING {
        if !wanted(model) {
            continue;
        }
        let parsed = if dialect == pat.dialect {
            Some(pat.clone())
        } else {
            let letters: String = c
                .flags
                .chars()
                .filter(|l| Flags::from_letters(dialect, &l.to_string()).is_ok())
                .collect();
            Flags::from_letters(dialect, &letters)
                .ok()
                .and_then(|(f, _)| Pattern::parse(text, dialect, f).ok())
        };
        if let Some(p) = parsed {
            let r = analyze(&p, opt)?;
            rows.push((model.to_string(), dialect, p, r));
        }
    }
    let immune: Vec<&str> = LINEAR_ENGINES
        .iter()
        .copied()
        .filter(|m| wanted(m))
        .collect();
    if rows.is_empty() && immune.is_empty() {
        let mut err = RexactError::new(ErrorCode::C003);
        err.detail =
            Some("the pattern does not parse under any selected backtracking engine model".into());
        return Err(err.into());
    }

    // Group models with the same class.
    let mut groups: Vec<(Class, Vec<usize>)> = Vec::new();
    for (i, (_, _, _, r)) in rows.iter().enumerate() {
        match groups.iter_mut().find(|(c2, _)| *c2 == r.class) {
            Some((_, v)) => v.push(i),
            None => groups.push((r.class.clone(), vec![i])),
        }
    }
    groups.sort_by_key(|(c2, _)| std::cmp::Reverse(c2.rank()));

    let mut out = String::new();
    let mut js_groups = Vec::new();
    let mut worst = Class::Linear;
    for (class, idx) in &groups {
        let names: Vec<&str> = idx.iter().map(|&i| rows[i].0.as_str()).collect();
        out.push_str(&format!("{} ({})\n", class.label(), names.join(", ")));
        if let Class::Unknown(why) = class {
            out.push_str(&format!("  reason: {why}\n"));
        }
        if class.rank() > worst.rank() {
            worst = class.clone();
        }
        let (_, _, p0, r0) = &rows[idx[0]];
        let chars: Vec<char> = p0.source.chars().collect();
        if let Some((a, b)) = r0.span {
            let part: String = chars
                .get(a..b.min(chars.len()))
                .unwrap_or(&[])
                .iter()
                .collect();
            out.push_str(&format!(
                "  vulnerable part: {part}   columns {}\u{2013}{}\n",
                a + 1,
                b
            ));
        }
        if let Some(at) = &r0.attack {
            out.push_str(&format!(
                "  attack: prefix {} + pump {} \u{d7} n + suffix {}\n",
                sym_text(&at.prefix, r0.alphabet),
                sym_text(&at.pump, r0.alphabet),
                sym_text(&at.suffix, r0.alphabet)
            ));
            let pts: Vec<String> = r0
                .samples
                .iter()
                .map(|(n, s)| format!("n={n} \u{2192} {}", commas(*s)))
                .collect();
            out.push_str(&format!(
                "  predicted steps (predicted, naive backtracker): {}\n",
                pts.join("   ")
            ));
        }
        for n in &r0.notes {
            out.push_str(&format!("  note: {n}\n"));
        }
        js_groups.push(json!({
            "models": names, "class": class.label(), "reason": if let Class::Unknown(w) = class { Some(w.clone()) } else { None },
            "span": r0.span, "predicted": true,
            "attack": r0.attack.as_ref().map(|a| json!({"prefix": a.prefix, "pump": a.pump, "suffix": a.suffix})),
            "samples": r0.samples.iter().map(|(n, s)| json!({"n": n, "steps": s})).collect::<Vec<_>>(),
        }));
    }
    if !immune.is_empty() {
        out.push_str(&format!("  linear engines ({}): immune (matching time is guaranteed linear in the input length)\n", immune.join(", ")));
    }

    // Real-engine verification.
    let mut js_verify = Vec::new();
    if args.verify {
        let installed = rexact_engines::detect();
        let mut seen_engines = Vec::new();
        for (engine, version) in &installed {
            let (model, dialect) = match engine {
                rexact_engines::Engine::Node => ("backtracking-ecma", Dialect::Ecma),
                rexact_engines::Engine::Python => ("backtracking-python", Dialect::Python),
                rexact_engines::Engine::Pcre2 => ("backtracking-pcre2", Dialect::Pcre2),
                rexact_engines::Engine::Java => {
                    // Measured, not modelled: the JDK memoises nested group loops, so the naive
                    // backtracking prediction does not apply (see docs/09).
                    out.push_str(&format!(
                        "  java ({version}): not part of the prediction models; JDK 9+ memoises nested group loops, so run `rexact redos` results do not predict its time
"
                    ));
                    continue;
                }
                rexact_engines::Engine::Go | rexact_engines::Engine::Rust => {
                    // Linear-time engines: run the worst attack found for any model and show it stays flat.
                    let name = engine.name();
                    if !wanted(name) {
                        continue;
                    }
                    let d = if name == "go" {
                        Dialect::Go
                    } else {
                        Dialect::Rust
                    };
                    let letters = if pat.flags.i { "i" } else { "" };
                    let attack = rows.iter().find_map(|r| r.3.attack.clone());
                    let parsed = Pattern::parse(
                        &pat.source,
                        d,
                        Flags::from_letters(d, letters)
                            .map(|x| x.0)
                            .unwrap_or(pat.flags),
                    )
                    .ok();
                    let (Some(attack), Some(pp)) = (attack, parsed) else {
                        out.push_str(&format!("  measured ({name} {version}): no attack input, or the pattern is not valid in this dialect\n"));
                        continue;
                    };
                    let timeout = std::time::Duration::from_millis(args.verify_timeout);
                    let mut desc = Vec::new();
                    let mut worst_s = 0.0f64;
                    for n in [1_000usize, 4_000, 16_000] {
                        match rexact_engines::time_match(
                            *engine,
                            &pp.source,
                            letters,
                            &attack.input(n),
                            opt.mode == rexact_core::Mode::Search,
                            timeout,
                        ) {
                            Ok(rexact_engines::Timing::Done { seconds, .. }) => {
                                worst_s = worst_s.max(seconds);
                                desc.push(format!("n={n} \u{2192} {seconds:.3} s"));
                            }
                            Ok(rexact_engines::Timing::TimedOut) => {
                                desc.push(format!("n={n} \u{2192} timeout"))
                            }
                            Err(e) => desc.push(format!("n={n} \u{2192} error: {e}")),
                        }
                    }
                    out.push_str(&format!(
                        "  measured ({name} {version}): {}  => linear-time engine, no blow-up\n",
                        desc.join("   ")
                    ));
                    js_verify.push(json!({"engine": name, "version": version, "measured": true, "model": name, "worst_seconds": worst_s}));
                    continue;
                }
            };
            if !wanted(model) {
                continue;
            }
            seen_engines.push(model);
            let Some((_, _, p, r)) = rows.iter().find(|(m, _, _, _)| m == model) else {
                continue;
            };
            let Some(attack) = &r.attack else {
                out.push_str(&format!(
                    "  measured ({} {version}): no attack to run for class {}\n",
                    engine.name(),
                    r.class.label()
                ));
                continue;
            };
            let letters = if matches!(dialect, Dialect::Ecma | Dialect::Pcre2) {
                format!(
                    "{}{}",
                    if p.flags.i { "i" } else { "" },
                    if p.flags.u { "u" } else { "" }
                )
            } else {
                format!(
                    "{}{}",
                    if p.flags.i { "i" } else { "" },
                    if p.flags.a { "a" } else { "" }
                )
            };
            let timeout = std::time::Duration::from_millis(args.verify_timeout);
            let exp = matches!(r.class, Class::Exponential);
            let ladder: Vec<usize> = if exp {
                (6..=60).step_by(2).collect()
            } else {
                (0..40).map(|k| (30.0 * 1.5f64.powi(k)) as usize).collect()
            };
            let mut pts: Vec<(usize, u64)> = Vec::new();
            let mut timed_out = false;
            for n in ladder {
                let input = attack.input(n);
                match rexact_engines::time_match(
                    *engine,
                    &p.source,
                    &letters,
                    &input,
                    opt.mode == rexact_core::Mode::Search,
                    timeout,
                ) {
                    Ok(rexact_engines::Timing::Done { seconds, .. }) => {
                        pts.push((n, (seconds * 1e6) as u64));
                        if seconds > args.verify_timeout as f64 / 4000.0 && !exp {
                            break;
                        }
                        if seconds > args.verify_timeout as f64 / 1000.0 / 2.0 {
                            break;
                        }
                    }
                    Ok(rexact_engines::Timing::TimedOut) => {
                        timed_out = true;
                        pts.push((n, args.verify_timeout * 1000));
                        break;
                    }
                    Err(e) => {
                        out.push_str(&format!(
                            "  measured ({} {version}): engine error: {e}\n",
                            engine.name()
                        ));
                        break;
                    }
                }
            }
            let fit = if exp && timed_out {
                Class::Exponential
            } else {
                fit_times(&pts, timed_out)
            };
            let desc: Vec<String> = pts
                .iter()
                .map(|(n, us)| {
                    if timed_out && Some(&(*n, *us)) == pts.last() {
                        format!("n={n} \u{2192} timeout {:.1} s", *us as f64 / 1e6)
                    } else {
                        format!("n={n} \u{2192} {:.3} s", *us as f64 / 1e6)
                    }
                })
                .collect();
            out.push_str(&format!(
                "  measured ({} {version}): {}  => {}\n",
                engine.name(),
                desc.join("   "),
                fit.label()
            ));
            js_verify.push(json!({"engine": engine.name(), "version": version, "measured": true, "model": model,
                "points": pts.iter().map(|(n, us)| json!({"n": n, "microseconds": us})).collect::<Vec<_>>(), "timed_out": timed_out, "fitted_class": fit.label()}));
        }
        for (model, _) in BACKTRACKING {
            if wanted(model) && !seen_engines.contains(&model) {
                let why = "engine not installed";
                out.push_str(&format!("  skipped: {model} ({why})\n"));
                js_verify.push(json!({"model": model, "measured": false, "skipped": why}));
            }
        }
    }

    // Budget analysis.
    let mut js_budget = Value::Null;
    if let (Some(len), Some(steps)) = (args.budget_length, args.budget_steps) {
        if let Some((_, _, p, r)) = rows.iter().find(|(_, _, _, r)| r.attack.is_some()) {
            let a = r.attack.as_ref().unwrap_or_else(|| unreachable!());
            match budget_threshold(p, a, len, steps, opt) {
                Some((n, total)) => {
                    out.push_str(&format!("  budget: the worst case EXCEEDS {} steps at {total} input characters (n={n}); inputs of {len} characters are not safe\n", commas(steps)));
                    js_budget = json!({"fits": false, "threshold_length": total, "n": n, "predicted": true});
                }
                None => {
                    out.push_str(&format!("  budget: the worst case fits within {} steps for inputs up to {len} characters (predicted)\n", commas(steps)));
                    js_budget = json!({"fits": true, "predicted": true});
                }
            }
        } else {
            out.push_str(
                "  budget: no attack input exists, so the worst case is the linear scan\n",
            );
            js_budget = json!({"fits": true, "predicted": true});
        }
    }

    // Repair.
    let mut js_repair = Value::Null;
    if worst.rank() > 0 && !matches!(worst, Class::Unknown(_)) {
        let rep = repair(pat, opt)?;
        if rep.repairs.is_empty() {
            out.push_str("  repair: none found\n");
            for n in &rep.notes {
                out.push_str(&format!("    {n}\n"));
            }
            if let Some(w) = &rep.wrapper {
                out.push_str(&format!("    hardened-wrapper recommendation: {w}\n"));
            }
        }
        for r in &rep.repairs {
            out.push_str(&format!(
                "  repair: {}     proven equivalent ({} pairs, {}); class {}{}\n",
                r.text,
                r.proof_pairs,
                r.origin,
                r.class.label(),
                if r.changes_captures {
                    "; changes capture groups"
                } else {
                    ""
                }
            ));
        }
        if !rep.repairs.is_empty() {
            out.push_str("    equivalence is about which inputs match; reported match spans and captures may differ\n");
        }
        js_repair = json!({"repairs": rep.repairs.iter().map(|r| json!({"pattern": r.text, "class": r.class.label(), "origin": r.origin, "changes_captures": r.changes_captures, "proof_pairs": r.proof_pairs})).collect::<Vec<_>>(),
            "notes": rep.notes, "wrapper": rep.wrapper});
    }

    let (verdict, exit) = match &worst {
        Class::Linear => ("proven", 0),
        Class::Unknown(_) => ("unknown", 2),
        _ => ("refuted", 1),
    };
    let result = worst.label();
    let mut js = base("redos", verdict, &result, c);
    js["engine_models"] = json!(rows.iter().map(|r| r.0.clone()).collect::<Vec<_>>());
    js["evidence"] = json!({"groups": js_groups, "linear_engines": immune, "verification": js_verify, "budget": js_budget, "repair": js_repair});
    Ok(Done {
        exit,
        text: out,
        json: js,
    })
}

/// `rexact match-diff A [B]`
#[allow(clippy::too_many_arguments)]
pub fn run_match_diff(
    a: &Pattern,
    b: &Pattern,
    sem_a: &str,
    sem_b: &str,
    max_len: usize,
    max_inputs: u64,
    c: &Common,
    opt: &Options,
) -> Res {
    use rexact_analysis::matchdiff::{match_diff, Semantics};
    let parse = |s: &str| {
        Semantics::parse(s).ok_or_else(|| {
            let mut e = RexactError::new(ErrorCode::C003);
            e.detail = Some(format!("unknown semantics '{s}'; valid: first, longest"));
            Failure::from(e)
        })
    };
    let (sa, sb) = (parse(sem_a)?, parse(sem_b)?);
    let r = match_diff((a, sa), (b, sb), opt, max_len, max_inputs)?;
    let span = |sp: Option<(usize, usize)>, input: &rexact_analysis::Witness| match sp {
        None => "no match".to_string(),
        Some((s, e)) => {
            let syms: Vec<u32> = input.symbols[s..e].to_vec();
            format!(
                "[{s}, {e}) = {}",
                rexact_analysis::Witness::new(syms, input.alphabet).escaped()
            )
        }
    };
    let mut out = String::new();
    let (exit, verdict, result);
    match &r.found {
        Some(f) => {
            out.push_str(
                "SPANS DIFFER
",
            );
            out.push_str(&format!(
                "  shortest input found: {}  {}
",
                f.input.escaped(),
                f.input.code_points()
            ));
            out.push_str(&format!(
                "  first behaviour  ({}): {}
",
                sa.name(),
                span(f.a, &f.input)
            ));
            out.push_str(&format!(
                "  second behaviour ({}): {}
",
                sb.name(),
                span(f.b, &f.input)
            ));
            exit = 1;
            verdict = "refuted";
            result = "SPANS_DIFFER";
        }
        None => {
            out.push_str(
                "NO DIFFERENCE FOUND
",
            );
            out.push_str(&format!(
                "  searched {} inputs up to length {} over {} representative symbols{} (bounded search, not a proof)
",
                r.examined,
                r.max_len,
                r.alphabet_size,
                if r.capped { "; the input cap stopped it early" } else { "" }
            ));
            exit = 2;
            verdict = "unknown";
            result = "NO_DIFFERENCE_FOUND";
        }
    }
    out.push_str(&header_pub(r.alphabet, rexact_core::Mode::Search));
    let mut js = base("match-diff", verdict, result, c);
    js["evidence"] = match &r.found {
        Some(f) => json!({"input": witness_json_pub(&f.input),
            "first": {"semantics": sa.name(), "span": f.a}, "second": {"semantics": sb.name(), "span": f.b}}),
        None => {
            json!({"examined": r.examined, "max_length": r.max_len, "alphabet_size": r.alphabet_size, "capped": r.capped})
        }
    };
    Ok(Done {
        exit,
        text: out,
        json: js,
    })
}
