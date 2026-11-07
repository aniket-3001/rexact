//! Command execution and rendering.

use crate::cli::{Cli, Command, Common};
use rexact_analysis::decide::{
    Comparison, Decision, DecisionResult, EquivOutcome, EquivResult, Relation, Side,
};
use rexact_analysis::setexpr::{parse_set_expr, Source};
use rexact_analysis::witness;
use rexact_analysis::{prepare, Options, Witness};
use rexact_core::{Alphabet, Language, Limits, Mode};
use rexact_syntax::error::{ErrorCode, RexactError};
use rexact_syntax::matrix::MATRIX;
use rexact_syntax::{Dialect, Flags, Pattern};
use serde_json::{json, Value};
use std::io::{IsTerminal, Read, Write};
use std::time::{Duration, Instant};

pub const SCHEMA: &str = "rexact/1";
/// Unicode data version used for properties and case folding; filled in by
/// the Unicode data milestone.
pub const UNICODE_VERSION: &str = rexact_unicode::UNICODE_VERSION;

/// A finished command: exit code plus both renderings.
pub struct Done {
    pub exit: u8,
    pub text: String,
    pub json: Value,
}

/// A failure with the source text needed to draw a caret.
pub struct Failure {
    pub err: RexactError,
    pub source: Option<String>,
}

impl From<RexactError> for Failure {
    fn from(err: RexactError) -> Self {
        Failure { err, source: None }
    }
}

type Res = Result<Done, Failure>;

fn usage(why: String) -> Failure {
    let mut e = RexactError::new(ErrorCode::C003);
    e.detail = Some(why);
    e.into()
}

/// A command run without printing: for `batch` and `repl`.
pub enum Captured {
    Ok { exit: u8, text: String, json: Value },
    Err { exit: u8, text: String, json: Value },
}

pub fn run_capture(cli: &Cli) -> Captured {
    match execute(cli) {
        Ok(mut d) => {
            if let Some(o) = d.json.as_object_mut() {
                o.remove("sarif_doc");
                o.remove("markdown_doc");
            }
            Captured::Ok {
                exit: d.exit,
                text: d.text,
                json: d.json,
            }
        }
        Err(f) => {
            let code = f.err.kind.exit_code();
            let pos = f.err.position.map(|(l, c)| json!({"line": l, "column": c}));
            let json = json!({
                "schema": SCHEMA, "command": command_name(&cli.command), "verdict": "error",
                "error": {"code": f.err.kind.code(), "message": f.err.kind.meaning(), "detail": f.err.detail,
                    "position": pos, "remedy": f.err.kind.remedy(), "exit": code}
            });
            let text = match &f.source {
                Some(s) => format!("error: {}", f.err.render(s)),
                None => format!("error: {}", f.err),
            };
            Captured::Err {
                exit: code,
                text,
                json,
            }
        }
    }
}

pub fn run(cli: Cli) -> u8 {
    let started = Instant::now();
    let name = command_name(&cli.command);
    let color = match cli.common.color.as_str() {
        "always" => true,
        "never" => false,
        _ => std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none(),
    };
    let json_out = matches!(cli.common.format.as_str(), "json" | "ndjson");
    let compact = cli.common.format == "ndjson";
    let c_format = cli.common.format.clone();
    match execute(&cli) {
        Ok(mut done) => {
            if cli.common.stats {
                let ms = started.elapsed().as_secs_f64() * 1000.0;
                done.text
                    .push_str(&format!("  stats: {ms:.1} ms elapsed\n"));
                done.json["stats"] = json!({"elapsed_ms": ms});
            }
            let sarif_doc = done.json.get("sarif_doc").cloned();
            let md_doc = done.json.get("markdown_doc").cloned();
            if let Some(o) = done.json.as_object_mut() {
                o.remove("sarif_doc");
                o.remove("markdown_doc");
            }
            if c_format == "sarif" && sarif_doc.is_some() {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&sarif_doc).unwrap_or_default()
                );
            } else if c_format == "markdown" && md_doc.is_some() {
                print!(
                    "{}",
                    md_doc
                        .and_then(|v| v.as_str().map(str::to_string))
                        .unwrap_or_default()
                );
            } else if json_out {
                let t = if compact {
                    serde_json::to_string(&done.json)
                } else {
                    serde_json::to_string_pretty(&done.json)
                };
                println!("{}", t.unwrap_or_default());
            } else {
                print!("{}", paint(&done.text, color));
            }
            let _ = std::io::stdout().flush();
            done.exit
        }
        Err(f) => {
            let code = f.err.kind.exit_code();
            if json_out {
                let pos = f.err.position.map(|(l, c)| json!({"line": l, "column": c}));
                let v = json!({
                    "schema": SCHEMA, "command": name, "verdict": "error",
                    "error": {
                        "code": f.err.kind.code(), "message": f.err.kind.meaning(), "detail": f.err.detail,
                        "position": pos, "remedy": f.err.kind.remedy(), "exit": code
                    }
                });
                println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
            } else {
                match &f.source {
                    Some(s) => eprintln!("error: {}", f.err.render(s)),
                    None => eprintln!("error: {}", f.err),
                }
            }
            code
        }
    }
}

/// Colour the verdict (first line) when enabled.
fn paint(text: &str, color: bool) -> String {
    if !color {
        return text.to_string();
    }
    let (first, rest) = text.split_once('\n').unwrap_or((text, ""));
    let c = if first.starts_with("EQUIV")
        || first.starts_with("CLEAN")
        || first.starts_with("OK")
        || first.starts_with("EMPTY")
        || first.starts_with("UNIVERSAL")
        || first.starts_with("SUBSET")
        || first.starts_with("DISJOINT")
        || first.starts_with("VALID")
    {
        "32"
    } else if first.starts_with("UNKNOWN") {
        "33"
    } else {
        "31"
    };
    format!("\x1b[1;{c}m{first}\x1b[0m\n{rest}")
}

fn command_name(c: &Command) -> &'static str {
    match c {
        Command::Equiv { .. } => "equiv",
        Command::Compare { .. } => "compare",
        Command::Subset { .. } => "subset",
        Command::Disjoint { .. } => "disjoint",
        Command::Empty { .. } => "empty",
        Command::Universal { .. } => "universal",
        Command::Witness { .. } => "witness",
        Command::CheckCert { .. } => "check-cert",
        Command::Dialects { .. } => "dialects",
        Command::Explain { .. } => "explain",
        Command::Trace { .. } => "trace",
        Command::Automaton { .. } => "automaton",
        Command::Diff { .. } => "diff",
        Command::Simplify { .. } => "simplify",
        Command::Lint { .. } => "lint",
        Command::Redos { .. } => "redos",
        Command::Review { .. } => "review",
        Command::Scan { .. } => "scan",
        Command::Info => "info",
        Command::Selftest => "selftest",
        Command::Completions { .. } => "completions",
        Command::Batch { .. } => "batch",
        Command::Repl => "repl",
        Command::Gendoc { .. } => "gendoc",
        Command::MatchDiff { .. } => "match-diff",
    }
}

// ----------------------------------------------------------------- inputs

fn read_arg(arg: &str) -> Result<String, RexactError> {
    if arg == "-" {
        let mut s = String::new();
        std::io::stdin()
            .read_to_string(&mut s)
            .map_err(|e| io_err(&e.to_string()))?;
        return Ok(s.strip_suffix('\n').unwrap_or(&s).to_string());
    }
    if let Some(path) = arg.strip_prefix('@') {
        let s = std::fs::read_to_string(path).map_err(|e| io_err(&format!("{path}: {e}")))?;
        return Ok(s.strip_suffix('\n').unwrap_or(&s).to_string());
    }
    Ok(arg.to_string())
}

fn io_err(why: &str) -> RexactError {
    let mut e = RexactError::new(ErrorCode::I001);
    e.detail = Some(why.to_string());
    e
}

#[derive(Clone, Copy, PartialEq)]
enum Which {
    A,
    B,
}

fn side_settings(c: &Common, which: Which) -> Result<(Dialect, Flags, Vec<String>), RexactError> {
    let dname = match which {
        Which::A => c.dialect_a.as_deref(),
        Which::B => c.dialect_b.as_deref(),
    }
    .unwrap_or(&c.dialect);
    let letters = match which {
        Which::A => c.flags_a.as_deref(),
        Which::B => c.flags_b.as_deref(),
    }
    .unwrap_or(&c.flags);
    let dialect = Dialect::from_name(dname)?;
    let (flags, notes) = Flags::from_letters(dialect, letters)?;
    Ok((dialect, flags, notes))
}

/// Parse one command-line pattern argument into a [`Source`].
fn source(arg: &str, c: &Common, which: Which) -> Result<Box<dyn Source>, Failure> {
    let text = read_arg(arg)?;
    let (dialect, flags, notes) = side_settings(c, which)?;
    let wrap = |err: RexactError| Failure {
        err,
        source: Some(text.clone()),
    };
    if c.expr {
        return parse_set_expr(&text, dialect, flags)
            .map(|e| Box::new(e) as Box<dyn Source>)
            .map_err(wrap);
    }
    let mut pat = if c.literal {
        let p = Pattern::parse_literal(&text, dialect).map_err(wrap)?;
        if flags != Flags::none() {
            Pattern::parse(&p.source, dialect, p.flags.union(flags)).map_err(wrap)?
        } else {
            p
        }
    } else {
        Pattern::parse(&text, dialect, flags).map_err(wrap)?
    };
    pat.notes.extend(notes);
    Ok(Box::new(pat))
}

fn options_with(c: &Common, default_mode: &str) -> Result<Options, Failure> {
    let mode = match c.mode.as_deref().unwrap_or(default_mode) {
        "full" => Mode::Full,
        "search" => Mode::Search,
        other => {
            return Err(usage(format!(
                "unknown mode '{other}'; valid modes: full, search"
            )))
        }
    };
    let alphabet = match c.alphabet.as_deref() {
        None => None,
        Some("unicode") => Some(Alphabet::Unicode),
        Some("utf16") => Some(Alphabet::Utf16),
        Some("bytes") => Some(Alphabet::Bytes),
        Some(other) => {
            return Err(usage(format!(
                "unknown alphabet '{other}'; valid: unicode, utf16, bytes"
            )))
        }
    };
    if !matches!(
        c.format.as_str(),
        "text" | "json" | "ndjson" | "sarif" | "markdown" | "dot" | "mermaid" | "svg"
    ) {
        return Err(usage(format!(
            "unknown format '{}'; valid formats: text, json, ndjson, sarif, markdown, dot, mermaid, svg",
            c.format
        )));
    }
    let mut l = Limits::default();
    if let Some(v) = c.limit_states {
        l.states = v;
    }
    if let Some(v) = c.limit_time {
        l.time = Duration::from_millis(v);
    }
    if let Some(v) = c.limit_memory {
        l.memory_bytes = v.saturating_mul(1024 * 1024);
    }
    if let Some(v) = c.limit_repeat {
        l.repeat = v;
    }
    if let Some(v) = c.limit_length {
        l.length = v;
    }
    if let Some(v) = c.limit_depth {
        l.depth = v;
    }
    if let Some(v) = c.limit_enumerate {
        l.enumerate = v;
    }
    Ok(Options {
        alphabet,
        mode,
        limits: l,
        verify_certificate: true,
    })
}

fn limits_json(l: &Limits, hit: Option<ErrorCode>) -> Value {
    json!({
        "states": l.states, "time_ms": l.time.as_millis() as u64, "memory_mb": l.memory_bytes / (1024 * 1024),
        "repeat": l.repeat, "length": l.length, "depth": l.depth, "enumerate": l.enumerate,
        "hit": hit.map(|c| c.code())
    })
}

fn mode_name(m: Mode) -> &'static str {
    match m {
        Mode::Full => "full",
        Mode::Search => "search",
    }
}

/// Fields every JSON result carries (docs/06 section 5).
#[allow(clippy::too_many_arguments)]
fn base(
    cmd: &str,
    verdict: &str,
    result: &str,
    alphabet: Alphabet,
    mode: Mode,
    opt: &Options,
    c: &Common,
    notes: &[String],
    hit: Option<ErrorCode>,
) -> Value {
    json!({
        "schema": SCHEMA, "command": cmd, "verdict": verdict, "result": result,
        "alphabet": alphabet.name(), "mode": mode_name(mode), "unicode_version": UNICODE_VERSION,
        "limits": limits_json(&opt.limits, hit), "engine_models": [], "seed": c.seed, "warnings": notes
    })
}

fn header(alphabet: Alphabet, mode: Mode) -> String {
    format!(
        "  alphabet: {}   mode: {}   unicode data: {}\n",
        alphabet.name(),
        mode_name(mode),
        UNICODE_VERSION
    )
}

fn notes_text(notes: &[String]) -> String {
    notes.iter().map(|n| format!("  note: {n}\n")).collect()
}

fn witness_line(label: &str, w: &Witness) -> String {
    format!("  {label}: {}  {}\n", w.escaped(), w.code_points())
}

fn witness_json(w: &Witness) -> Value {
    json!({"escaped": w.escaped(), "code_points": w.symbols, "length": w.len()})
}

fn unknown_text(code: ErrorCode, trace: bool) -> String {
    let mut s = format!(
        "UNKNOWN\n  reason: {} {}\n  remedy: {}\n",
        code.code(),
        code.meaning(),
        code.remedy()
    );
    if trace {
        s.push_str(&format!(
            "  trace: the {} stopped the computation before a verdict; nothing was concluded either way\n",
            code.meaning().to_lowercase()
        ));
    }
    s
}

// --------------------------------------------------------------- commands

fn execute(cli: &Cli) -> Res {
    let mut done = execute_inner(cli)?;
    let c = &cli.common;
    if c.cross_check {
        let pair = match &cli.command {
            Command::Equiv { a, b, .. }
            | Command::Compare { a, b }
            | Command::Subset { a, b }
            | Command::Disjoint { a, b } => Some((a, b)),
            _ => None,
        };
        match pair {
            Some((a, b)) if !c.expr => {
                let opt = options_with(c, "full")?;
                let (pa, pb) = (pattern_arg(a, c, Which::A)?, pattern_arg(b, c, Which::B)?);
                let x = cross_check_pair(&pa, &pb, &opt, c)?;
                done.text.push_str(&x.text);
                done.json["cross_check"] = x.json;
                if x.diverged {
                    done.exit = 5;
                    done.text.push_str("  RX-E003: a reference engine disagrees with the verdict (recorded; see above)\n");
                }
            }
            _ => {
                done.text.push_str("  cross-check: not applicable to this command (supported: equiv, compare, subset, disjoint on plain patterns)\n");
                done.json["cross_check"] = json!({"applicable": false});
            }
        }
    }
    Ok(done)
}

/// Gather the counterexample and sampled inputs, then ask the engines.
fn cross_check_pair(
    pa: &Pattern,
    pb: &Pattern,
    opt: &Options,
    c: &Common,
) -> Result<crate::cross::Cross, Failure> {
    let alphabet = opt
        .alphabet
        .unwrap_or_else(|| Alphabet::default_for(pa.dialect, pa.flags));
    let mut samples: Vec<Vec<u32>> = vec![vec![]];
    let o = Options {
        alphabet: Some(alphabet),
        ..opt.clone()
    };
    if let EquivOutcome::NotEquivalent { witness, .. } = rexact_analysis::equiv(pa, pb, &o)?.outcome
    {
        samples.push(witness.symbols);
    }
    for p in [pa, pb] {
        let mut lang = Language::compile(p, Some(alphabet), opt.mode, &opt.limits)?;
        let m = lang.minimal()?;
        for accepting in [true, false] {
            if let Ok(v) = witness::k_shortest(&m, accepting, 6, &opt.limits) {
                samples.extend(v);
            }
        }
        if let Ok(v) = witness::random(&m, true, 6, 6, c.seed) {
            samples.extend(v);
        }
    }
    samples.sort();
    samples.dedup();
    Ok(crate::cross::run(
        &[("first pattern", pa), ("second pattern", pb)],
        &samples,
        alphabet,
        opt.mode,
        &opt.limits,
    ))
}

fn execute_inner(cli: &Cli) -> Res {
    let c = &cli.common;
    let opt = options_with(
        c,
        if matches!(
            cli.command,
            Command::Dialects { .. }
                | Command::MatchDiff { .. }
                | Command::Redos { .. }
                | Command::Review { .. }
                | Command::Scan { .. }
        ) {
            "search"
        } else {
            "full"
        },
    )?;
    if c.verbose {
        eprintln!(
            "rexact: command={} dialect={} mode={} format={}",
            command_name(&cli.command),
            c.dialect,
            c.mode.as_deref().unwrap_or("default"),
            c.format
        );
    }
    match &cli.command {
        Command::Equiv { a, b, cert } => {
            let (sa, sb) = (source(a, c, Which::A)?, source(b, c, Which::B)?);
            let r = rexact_analysis::equiv(&*sa, &*sb, &opt)?;
            equiv_done(&r, &opt, c, cert.as_deref())
        }
        Command::Compare { a, b } => {
            let (sa, sb) = (source(a, c, Which::A)?, source(b, c, Which::B)?);
            Ok(compare_done(
                &rexact_analysis::compare(&*sa, &*sb, &opt)?,
                &opt,
                c,
            ))
        }
        Command::Subset { a, b } => {
            let (sa, sb) = (source(a, c, Which::A)?, source(b, c, Which::B)?);
            Ok(query_done(
                "subset",
                "SUBSET",
                "NOT SUBSET",
                "shortest string in A but not in B",
                &rexact_analysis::subset(&*sa, &*sb, &opt)?,
                &opt,
                c,
            ))
        }
        Command::Disjoint { a, b } => {
            let (sa, sb) = (source(a, c, Which::A)?, source(b, c, Which::B)?);
            Ok(query_done(
                "disjoint",
                "DISJOINT",
                "NOT DISJOINT",
                "shortest common string",
                &rexact_analysis::disjoint(&*sa, &*sb, &opt)?,
                &opt,
                c,
            ))
        }
        Command::Empty { a } => {
            let sa = source(a, c, Which::A)?;
            Ok(query_done(
                "empty",
                "EMPTY",
                "NOT EMPTY",
                "shortest matching string",
                &rexact_analysis::empty(&*sa, &opt)?,
                &opt,
                c,
            ))
        }
        Command::Universal { a } => {
            let sa = source(a, c, Which::A)?;
            Ok(query_done(
                "universal",
                "UNIVERSAL",
                "NOT UNIVERSAL",
                "shortest string that does not match",
                &rexact_analysis::universal(&*sa, &opt)?,
                &opt,
                c,
            ))
        }
        Command::Witness {
            a,
            shortest,
            k,
            random,
            length,
            non_matching,
            near_miss,
        } => {
            let sa = source(a, c, Which::A)?;
            witness_cmd(
                &*sa,
                &opt,
                c,
                WitnessArgs {
                    shortest: *shortest,
                    k: *k,
                    random: *random,
                    length: *length,
                    non_matching: *non_matching,
                    near_miss: *near_miss,
                },
            )
        }
        Command::CheckCert { file } => check_cert(file, c),
        Command::Dialects { a } => crate::more::run_dialects(&read_arg(a)?, c, &opt),
        Command::Explain { a } => crate::more::run_explain(&pattern_arg(a, c, Which::A)?, c, &opt),
        Command::Trace { a, input } => {
            let sa = source(a, c, Which::A)?;
            crate::more::run_trace(&*sa, &read_arg(input)?, c, &opt)
        }
        Command::Automaton {
            a,
            export,
            max_states,
        } => {
            let sa = source(a, c, Which::A)?;
            let fmt = if matches!(c.format.as_str(), "dot" | "mermaid" | "svg") {
                c.format.as_str()
            } else {
                export.as_str()
            };
            crate::more::run_automaton(&*sa, fmt, *max_states, c, &opt)
        }
        Command::Diff { a, b, examples } => {
            let (sa, sb) = (source(a, c, Which::A)?, source(b, c, Which::B)?);
            let (d, f, _) = side_settings(c, Which::A)?;
            crate::more::run_diff(&*sa, &*sb, d, f, *examples, c, &opt)
        }
        Command::Simplify { a } => {
            let (d, f, _) = side_settings(c, Which::A)?;
            crate::more::run_simplify(&pattern_arg(a, c, Which::A)?, d, f, c, &opt)
        }
        Command::Lint { a } => crate::more::run_lint(&pattern_arg(a, c, Which::A)?, c),
        Command::Redos {
            a,
            engine,
            verify,
            budget_length,
            budget_steps,
            verify_timeout,
        } => {
            let text = read_arg(a)?;
            let pat = pattern_arg(a, c, Which::A)?;
            let args = crate::more::RedosArgs {
                engine: engine.clone(),
                verify: *verify,
                budget_length: *budget_length,
                budget_steps: *budget_steps,
                verify_timeout: *verify_timeout,
            };
            crate::more::run_redos(&text, &pat, &args, c, &opt)
        }
        Command::Review { base, head, policy } => {
            crate::review::run_review(base, head, policy.as_deref(), c, &opt)
        }
        Command::Scan { path, policy } => crate::review::run_scan(path, policy.as_deref(), c, &opt),
        Command::Info => Ok(info(c)),
        Command::Selftest => crate::selftest::run(c),
        Command::Completions { .. } => Ok(info(c)),
        Command::MatchDiff {
            a,
            b,
            semantics_a,
            semantics_b,
            max_length,
            max_inputs,
        } => {
            let pa = pattern_arg(a, c, Which::A)?;
            let pb = match b {
                Some(b) => pattern_arg(b, c, Which::B)?,
                None => pa.clone(),
            };
            crate::more::run_match_diff(
                &pa,
                &pb,
                semantics_a,
                semantics_b
                    .as_deref()
                    .unwrap_or(if b.is_some() { "first" } else { "longest" }),
                *max_length,
                *max_inputs,
                c,
                &opt,
            )
        }
        Command::Batch { .. } | Command::Repl | Command::Gendoc { .. } => Ok(info(c)),
    }
}

fn equiv_done(r: &EquivResult, opt: &Options, c: &Common, cert_path: Option<&str>) -> Res {
    let mut text;
    let (exit, mut js);
    match &r.outcome {
        EquivOutcome::Equivalent(cert) => {
            text = format!("EQUIVALENT\n{}  certificate: {} derivative pairs   (rexact check-cert verifies it)\n", header(r.alphabet, r.mode), cert.pairs);
            js = base(
                "equiv",
                "proven",
                "EQUIVALENT",
                r.alphabet,
                r.mode,
                opt,
                c,
                &r.notes,
                None,
            );
            js["evidence"] = json!({"certificate": serde_json::from_str::<Value>(&cert.json).unwrap_or(Value::Null), "pairs": cert.pairs});
            exit = 0;
            if let Some(path) = cert_path {
                write_atomic(path, &cert.json)?;
                text.push_str(&format!("  certificate written to {path}\n"));
            }
        }
        EquivOutcome::NotEquivalent {
            witness,
            accepted_by,
        } => {
            let who = if *accepted_by == Side::A {
                "first pattern only"
            } else {
                "second pattern only"
            };
            text = format!(
                "NOT EQUIVALENT\n{}{}  accepted by: {who}\n  independent matcher: confirmed\n",
                witness_line("shortest counterexample", witness),
                header(r.alphabet, r.mode)
            );
            js = base(
                "equiv",
                "refuted",
                "NOT_EQUIVALENT",
                r.alphabet,
                r.mode,
                opt,
                c,
                &r.notes,
                None,
            );
            js["evidence"] = json!({"counterexample": witness_json(witness), "accepted_by": if *accepted_by == Side::A { "A" } else { "B" }, "independent_matcher": "confirmed"});
            exit = 1;
        }
        EquivOutcome::Unknown(code) => {
            text = unknown_text(*code, c.trace_limits);
            text.push_str(&header(r.alphabet, r.mode));
            js = base(
                "equiv",
                "unknown",
                "UNKNOWN",
                r.alphabet,
                r.mode,
                opt,
                c,
                &r.notes,
                Some(*code),
            );
            js["reason"] =
                json!({"code": code.code(), "meaning": code.meaning(), "remedy": code.remedy()});
            exit = 2;
        }
    }
    text.push_str(&notes_text(&r.notes));
    Ok(Done {
        exit,
        text,
        json: js,
    })
}

fn query_done(
    cmd: &str,
    yes: &str,
    no: &str,
    witness_label: &str,
    r: &DecisionResult,
    opt: &Options,
    c: &Common,
) -> Done {
    let (mut text, mut js, exit);
    match &r.decision {
        Decision::Holds(cert) => {
            text = format!(
                "{yes}\n{}  proof: certificate with {} derivative pairs\n",
                header(r.alphabet, r.mode),
                cert.pairs
            );
            js = base(
                cmd,
                "proven",
                &yes.replace(' ', "_"),
                r.alphabet,
                r.mode,
                opt,
                c,
                &r.notes,
                None,
            );
            js["evidence"] = json!({"certificate": serde_json::from_str::<Value>(&cert.json).unwrap_or(Value::Null), "pairs": cert.pairs});
            exit = 0;
        }
        Decision::Fails(w) => {
            text = format!(
                "{no}\n{}{}",
                witness_line(witness_label, w),
                header(r.alphabet, r.mode)
            );
            js = base(
                cmd,
                "refuted",
                &no.replace(' ', "_"),
                r.alphabet,
                r.mode,
                opt,
                c,
                &r.notes,
                None,
            );
            js["evidence"] = json!({"witness": witness_json(w)});
            exit = 1;
        }
        Decision::Unknown(code) => {
            text = unknown_text(*code, c.trace_limits);
            js = base(
                cmd,
                "unknown",
                "UNKNOWN",
                r.alphabet,
                r.mode,
                opt,
                c,
                &r.notes,
                Some(*code),
            );
            js["reason"] =
                json!({"code": code.code(), "meaning": code.meaning(), "remedy": code.remedy()});
            exit = 2;
        }
    }
    text.push_str(&notes_text(&r.notes));
    Done {
        exit,
        text,
        json: js,
    }
}

fn region_text(label: &str, d: &Decision) -> String {
    match d {
        Decision::Holds(_) => format!("  {label}: none (proven empty)\n"),
        Decision::Fails(w) => format!("  {label}: {}  {}\n", w.escaped(), w.code_points()),
        Decision::Unknown(code) => format!("  {label}: unknown ({})\n", code.code()),
    }
}

fn region_json(d: &Decision) -> Value {
    match d {
        Decision::Holds(c) => json!({"empty": true, "pairs": c.pairs}),
        Decision::Fails(w) => json!({"empty": false, "shortest": witness_json(w)}),
        Decision::Unknown(code) => json!({"empty": null, "unknown": code.code()}),
    }
}

fn compare_done(r: &Comparison, opt: &Options, c: &Common) -> Done {
    let (title, result, exit) = match r.relation {
        Relation::Equal => ("EQUAL", "EQUAL", 0),
        Relation::ASubsetOfB => ("A IS STRICTLY CONTAINED IN B", "A_SUBSET_OF_B", 1),
        Relation::BSubsetOfA => (
            "B IS STRICTLY CONTAINED IN A (A CONTAINS B)",
            "B_SUBSET_OF_A",
            1,
        ),
        Relation::Overlapping => ("OVERLAPPING", "OVERLAPPING", 1),
        Relation::Disjoint => ("DISJOINT", "DISJOINT", 1),
        Relation::Unknown => ("UNKNOWN", "UNKNOWN", 2),
    };
    let verdict = match r.relation {
        Relation::Unknown => "unknown",
        Relation::Equal => "proven",
        _ => "refuted",
    };
    let mut text = format!(
        "{title}\n{}{}{}{}",
        region_text("only in A (shortest)", &r.a_only),
        region_text("only in B (shortest)", &r.b_only),
        region_text("in both   (shortest)", &r.both),
        header(r.alphabet, r.mode)
    );
    text.push_str(&notes_text(&r.notes));
    let mut js = base(
        "compare", verdict, result, r.alphabet, r.mode, opt, c, &r.notes, None,
    );
    js["evidence"] = json!({"a_only": region_json(&r.a_only), "b_only": region_json(&r.b_only), "both": region_json(&r.both)});
    Done {
        exit,
        text,
        json: js,
    }
}

struct WitnessArgs {
    shortest: bool,
    k: Option<usize>,
    random: Option<usize>,
    length: Option<usize>,
    non_matching: bool,
    near_miss: Option<usize>,
}

fn witness_cmd(src: &dyn Source, opt: &Options, c: &Common, w: WitnessArgs) -> Res {
    let prep = prepare(&[src], opt)?;
    let alphabet = prep.alphabet;
    let notes = prep.notes.clone();
    let mut lang = Language::from_parts(prep.store, prep.roots[0], alphabet, &opt.limits)?;
    let m = lang.minimal()?;
    let accepting = !w.non_matching;
    let show = |syms: &[u32]| Witness::new(syms.to_vec(), alphabet);
    let limit_err = |code: ErrorCode| -> Failure { RexactError::new(code).into() };

    let (kind, strings): (&str, Vec<Witness>) = if let Some(n) = w.near_miss {
        let v = witness::near_miss(&m, n, true, &opt.limits).map_err(limit_err)?;
        (
            "near-miss (rejected, one edit from a match)",
            v.iter().map(|x| show(&x.input)).collect(),
        )
    } else if let Some(n) = w.random {
        let len = match w.length {
            Some(l) => l,
            None => witness::shortest(&m, accepting)
                .map(|s| s.len())
                .unwrap_or(0),
        };
        let v = witness::random(&m, accepting, len, n, c.seed).map_err(limit_err)?;
        ("random", v.iter().map(|x| show(x)).collect())
    } else if let Some(k) = w.k {
        let v = witness::k_shortest(&m, accepting, k, &opt.limits).map_err(limit_err)?;
        ("k-shortest", v.iter().map(|x| show(x)).collect())
    } else {
        let _ = w.shortest; // the default
        (
            "shortest",
            witness::shortest(&m, accepting)
                .iter()
                .map(|x| show(x))
                .collect(),
        )
    };
    let what = if accepting {
        "matching"
    } else {
        "non-matching"
    };
    let exit = if strings.is_empty() { 1 } else { 0 };
    let mut text = if strings.is_empty() {
        format!("NONE\n  no {what} strings found\n")
    } else {
        format!("{} {what} string(s), {kind}\n", strings.len())
    };
    for s in &strings {
        text.push_str(&format!("  {}  {}\n", s.escaped(), s.code_points()));
    }
    text.push_str(&header(alphabet, opt.mode));
    if w.random.is_some() {
        text.push_str(&format!("  seed: {}\n", c.seed));
    }
    text.push_str(&notes_text(&notes));
    let verdict = if strings.is_empty() {
        "refuted"
    } else {
        "proven"
    };
    let mut js = base(
        "witness",
        verdict,
        if strings.is_empty() { "NONE" } else { "FOUND" },
        alphabet,
        opt.mode,
        opt,
        c,
        &notes,
        None,
    );
    js["evidence"] = json!({"kind": kind, "matching": accepting, "strings": strings.iter().map(witness_json).collect::<Vec<_>>()});
    Ok(Done {
        exit,
        text,
        json: js,
    })
}

fn check_cert(file: &str, c: &Common) -> Res {
    let text = std::fs::read_to_string(file).map_err(|e| io_err(&format!("{file}: {e}")))?;
    match rexact_check::check_certificate(&text) {
        Ok(info) => {
            let msg = format!("VALID\n  certificate accepted by the independent checker: {} pairs, {} symbol classes, alphabet {}\n", info.pairs, info.classes, info.alphabet);
            let js = json!({"schema": SCHEMA, "command": "check-cert", "verdict": "proven", "result": "VALID",
                "evidence": {"pairs": info.pairs, "classes": info.classes, "alphabet": info.alphabet}, "seed": c.seed, "warnings": []});
            Ok(Done {
                exit: 0,
                text: msg,
                json: js,
            })
        }
        Err(e) => {
            let code = if e.code == "RX-E004" {
                ErrorCode::E004
            } else {
                ErrorCode::E001
            };
            let mut err = RexactError::new(code);
            err.detail = Some(e.message);
            Err(err.into())
        }
    }
}

fn info(_c: &Common) -> Done {
    let codes: Vec<Value> = ErrorCode::ALL
        .iter()
        .map(|e| json!({"code": e.code(), "exit": e.exit_code(), "meaning": e.meaning(), "remedy": e.remedy()}))
        .collect();
    let matrix: Vec<Value> = MATRIX
        .iter()
        .map(|r| json!({"id": r.id, "ecma": r.status[0], "python": r.status[1], "go": r.status[2], "rust": r.status[3], "pcre2": r.status[4], "code": r.code.map(|c| c.code())}))
        .collect();
    let dialects: Vec<&str> = Dialect::ALL.iter().map(|d| d.name()).collect();
    let commands = [
        "dialects",
        "explain",
        "trace",
        "automaton",
        "diff",
        "simplify",
        "lint",
        "redos",
        "equiv",
        "compare",
        "subset",
        "disjoint",
        "empty",
        "universal",
        "witness",
        "check-cert",
        "info",
        "selftest",
    ];
    let js = json!({
        "schema": SCHEMA, "command": "info", "version": env!("CARGO_PKG_VERSION"), "unicode_version": UNICODE_VERSION,
        "dialects": dialects, "commands": commands, "error_codes": codes, "support_matrix": matrix
    });
    let text = format!(
        "rexact {}\n  unicode data: {}\n  dialects: {}\n  commands: {}\n  error codes: {} (see `rexact info --format json`)\n  support-matrix rows: {}\n",
        env!("CARGO_PKG_VERSION"),
        UNICODE_VERSION,
        dialects.join(", "),
        commands.join(", "),
        ErrorCode::ALL.len(),
        MATRIX.len()
    );
    Done {
        exit: 0,
        text,
        json: js,
    }
}

/// Write via a temporary file and rename (NFR-R05).
pub fn write_atomic(path: &str, content: &str) -> Result<(), RexactError> {
    let tmp = format!("{path}.tmp{}", std::process::id());
    std::fs::write(&tmp, content).map_err(|e| io_err(&format!("{tmp}: {e}")))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        io_err(&format!("{path}: {e}"))
    })
}

/// Parse one pattern argument into a [`Pattern`] (no set expressions).
fn pattern_arg(arg: &str, c: &Common, which: Which) -> Result<Pattern, Failure> {
    let text = read_arg(arg)?;
    let (dialect, flags, notes) = side_settings(c, which)?;
    let wrap = |err: RexactError| Failure {
        err,
        source: Some(text.clone()),
    };
    let mut pat = if c.literal {
        let p = Pattern::parse_literal(&text, dialect).map_err(wrap)?;
        if flags != Flags::none() {
            Pattern::parse(&p.source, dialect, p.flags.union(flags)).map_err(wrap)?
        } else {
            p
        }
    } else {
        Pattern::parse(&text, dialect, flags).map_err(wrap)?
    };
    pat.notes.extend(notes);
    Ok(pat)
}

pub fn header_pub(a: Alphabet, m: Mode) -> String {
    header(a, m)
}
pub fn notes_text_pub(n: &[String]) -> String {
    notes_text(n)
}
pub fn witness_json_pub(w: &Witness) -> Value {
    witness_json(w)
}
