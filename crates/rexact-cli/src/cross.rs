//! `--cross-check` (FR-G03, NFR-S03): run evidence and sampled inputs through
//! the reference engine that implements each pattern's dialect, and report
//! agreement or divergence per engine, listing engines that were unavailable.

use rexact_core::{Alphabet, Language, Limits, Mode};
use rexact_engines::{match_many, Batch, Engine};
use rexact_syntax::{Flags, Pattern};
use serde_json::{json, Value};
use std::time::Duration;

/// Result of a cross-check.
pub struct Cross {
    /// Text block for the terminal.
    pub text: String,
    /// JSON block.
    pub json: Value,
    /// True when some engine disagreed with Rexact (exit code 5).
    pub diverged: bool,
}

fn letters(f: &Flags) -> String {
    let mut s = String::new();
    for (on, c) in [
        (f.i, 'i'),
        (f.m, 'm'),
        (f.s, 's'),
        (f.u, 'u'),
        (f.x, 'x'),
        (f.a, 'a'),
    ] {
        if on {
            s.push(c);
        }
    }
    s
}

/// Symbols in the analysis alphabet back to code points; `None` when the
/// sample cannot be shown to an engine (lone surrogate, non-ASCII byte).
fn to_code_points(alphabet: Alphabet, syms: &[u32]) -> Option<Vec<u32>> {
    match alphabet {
        Alphabet::Unicode => Some(syms.to_vec()),
        Alphabet::Bytes => syms.iter().all(|&b| b < 128).then(|| syms.to_vec()),
        _ => {
            let mut out = Vec::new();
            let mut i = 0;
            while i < syms.len() {
                let u = syms[i];
                if (0xD800..0xDC00).contains(&u) {
                    let lo = *syms.get(i + 1)?;
                    if !(0xDC00..0xE000).contains(&lo) {
                        return None;
                    }
                    out.push(0x10000 + ((u - 0xD800) << 10) + (lo - 0xDC00));
                    i += 2;
                } else if (0xDC00..0xE000).contains(&u) {
                    return None;
                } else {
                    out.push(u);
                    i += 1;
                }
            }
            Some(out)
        }
    }
}

/// Compare Rexact's own answers with the reference engines on `samples`
/// (symbols in `alphabet`) for each labelled pattern.
pub fn run(
    pats: &[(&str, &Pattern)],
    samples: &[Vec<u32>],
    alphabet: Alphabet,
    mode: Mode,
    limits: &Limits,
) -> Cross {
    let search = mode == Mode::Search;
    let usable: Vec<(Vec<u32>, Vec<u32>)> = samples
        .iter()
        .filter_map(|s| to_code_points(alphabet, s).map(|cp| (s.clone(), cp)))
        .collect();
    let mut lines = Vec::new();
    let mut rows = Vec::new();
    let mut unavailable = Vec::new();
    let mut diverged = false;
    let mut seen: Vec<(Engine, String)> = Vec::new();
    for (label, p) in pats {
        let Some(engine) = Engine::for_dialect(p.dialect.name()) else {
            unavailable.push(format!(
                "{label}: no reference engine for dialect {}",
                p.dialect.name()
            ));
            continue;
        };
        if seen.iter().any(|(e, src)| *e == engine && *src == p.source) {
            continue;
        }
        seen.push((engine, p.source.clone()));
        let Some(version) = rexact_engines::version(engine) else {
            unavailable.push(format!("{}: not installed", engine.name()));
            continue;
        };
        let mut lang = match Language::compile(p, Some(alphabet), mode, limits) {
            Ok(l) => l,
            Err(e) => {
                unavailable.push(format!(
                    "{}: Rexact could not compile for comparison ({})",
                    engine.name(),
                    e.kind.code()
                ));
                continue;
            }
        };
        let inputs: Vec<Vec<u32>> = usable.iter().map(|u| u.1.clone()).collect();
        match match_many(
            engine,
            &p.source,
            &letters(&p.flags),
            &inputs,
            search,
            Duration::from_secs(20),
        ) {
            Ok(Batch::Done { matched, .. }) => {
                let mut bad = Vec::new();
                for (i, (syms, _)) in usable.iter().enumerate() {
                    let ours = lang.matches_units(syms).unwrap_or(!matched[i]);
                    if ours != matched[i] {
                        bad.push(i);
                    }
                }
                let verdict = if bad.is_empty() { "agrees" } else { "DIVERGES" };
                lines.push(format!(
                    "  {} {} ({}): {} on {} input(s)",
                    engine.name(),
                    version,
                    label,
                    verdict,
                    usable.len()
                ));
                for &i in &bad {
                    let w = rexact_analysis::Witness::new(usable[i].0.clone(), alphabet).escaped();
                    lines.push(format!(
                        "      input {w}: engine says {}, rexact says {}",
                        matched[i], !matched[i]
                    ));
                    diverged = true;
                }
                rows.push(json!({"engine": engine.name(), "version": version, "pattern": label, "inputs": usable.len(),
                    "agrees": bad.is_empty(), "disagreements": bad.iter().map(|&i| rexact_analysis::Witness::new(usable[i].0.clone(), alphabet).escaped()).collect::<Vec<_>>()}));
            }
            Ok(Batch::Rejected) => {
                lines.push(format!("  {} {} ({}): engine rejects this pattern text (recorded as a dialect difference)", engine.name(), version, label));
                rows.push(json!({"engine": engine.name(), "version": version, "pattern": label, "rejected": true}));
            }
            Ok(Batch::TimedOut) | Ok(Batch::GaveUp) => {
                unavailable.push(format!("{}: gave up or timed out", engine.name()));
            }
            Err(e) => unavailable.push(format!("{}: {e}", engine.name())),
        }
    }
    let mut text = String::from("  cross-check:\n");
    if lines.is_empty() {
        text.push_str("    no engine could be consulted\n");
    }
    for l in &lines {
        text.push_str(&format!("  {l}\n"));
    }
    for u in &unavailable {
        text.push_str(&format!("    unavailable: {u}\n"));
    }
    Cross {
        text,
        json: json!({"engines": rows, "unavailable": unavailable, "diverged": diverged}),
        diverged,
    }
}
