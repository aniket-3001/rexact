//! Dialect divergence (FR-C07): read one pattern text under every dialect and
//! flag combination, group the readings by language, and show for every pair
//! of different languages the shortest distinguishing input.
//!
//! Contract: readings with the same alphabet mode are compared exactly with
//! [`crate::equiv_terms`] (proof or shortest counterexample). Readings in
//! different alphabet modes (UTF-16 units, bytes, Unicode scalars) have no
//! common string universe, so they are compared by a bounded search over the
//! shortest accepted and rejected strings of both sides plus a fixed probe set;
//! a difference found there is real evidence, but finding none is reported as
//! `Unknown` (RULE-04), never as "same".

use crate::decide::{equiv_terms, prepare, EquivOutcome, Options, Side};
use rexact_core::{Alphabet, Language};
use rexact_syntax::error::RexactError;
use rexact_syntax::{Dialect, Flags, Pattern};

/// One interpretation of the pattern text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reading {
    /// Human label, e.g. `python+a`.
    pub label: String,
    /// Dialect.
    pub dialect: Dialect,
    /// Flag letters actually applied.
    pub flags: String,
}

/// A reading that could not be analysed, with the reason.
#[derive(Debug, Clone)]
pub struct Rejected {
    /// The reading.
    pub label: String,
    /// Catalogue code.
    pub code: &'static str,
    /// Message.
    pub message: String,
}

/// How a pair of groups was found to differ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Basis {
    /// Exact: shortest counterexample from the equivalence algorithm.
    Exact,
    /// Found by bounded search across alphabet modes.
    Search,
}

/// A divergence between two groups of readings.
#[derive(Debug, Clone)]
pub struct Divergence {
    /// Labels in the first group.
    pub a: Vec<String>,
    /// Labels in the second group.
    pub b: Vec<String>,
    /// Distinguishing input as Unicode text.
    pub input: String,
    /// True when the first group accepts it.
    pub accepted_by_a: bool,
    /// Likely cause, from the nature of the input and the pattern.
    pub cause: String,
    /// How it was established.
    pub basis: Basis,
}

/// The full report.
#[derive(Debug, Clone)]
pub struct DialectReport {
    /// Groups of readings with equal languages (exact where comparable).
    pub groups: Vec<Vec<String>>,
    /// Divergences between groups.
    pub divergences: Vec<Divergence>,
    /// Pairs of groups that could not be settled (`label a`, `label b`, reason).
    pub unknown: Vec<(String, String, String)>,
    /// Readings that failed to parse or are unsupported.
    pub rejected: Vec<Rejected>,
}

/// The readings considered, each with the flag letters that are valid for the dialect.
pub fn readings(extra: &str) -> Vec<Reading> {
    let base: [(&str, Dialect, &str); 11] = [
        ("ecma", Dialect::Ecma, ""),
        ("ecma+u", Dialect::Ecma, "u"),
        ("python", Dialect::Python, ""),
        ("python+a", Dialect::Python, "a"),
        ("go", Dialect::Go, ""),
        ("rust", Dialect::Rust, ""),
        ("rust+a", Dialect::Rust, "a"),
        ("pcre2", Dialect::Pcre2, ""),
        ("pcre2+u", Dialect::Pcre2, "u"),
        ("java", Dialect::Java, ""),
        ("java+u", Dialect::Java, "u"),
    ];
    base.iter()
        .map(|&(label, dialect, own)| {
            let mut letters = own.to_string();
            for c in extra.chars() {
                if !letters.contains(c)
                    && Flags::from_letters(dialect, &format!("{own}{c}")).is_ok()
                    && !matches!(c, 'u' | 'a')
                {
                    letters.push(c);
                }
            }
            Reading {
                label: label.to_string(),
                dialect,
                flags: letters,
            }
        })
        .collect()
}

const PROBES: &[&str] = &[
    "",
    "a",
    "A",
    "0",
    "1",
    "_",
    " ",
    "\n",
    "\r",
    "a\n",
    "\na",
    "foo\n",
    "foo\n\n",
    "a\nb",
    "a\rb",
    "\u{e9}",
    "\u{e9}a",
    "a\u{e9}",
    "\u{663}",
    "\u{a0}",
    "\u{feff}",
    "\u{2028}",
    "\u{85}",
    "\u{17f}",
    "\u{212a}",
    "\u{1F600}",
    "a\u{1F600}",
    "ab",
    "aa",
    "ab\n",
];

fn decode(alphabet: Alphabet, symbols: &[u32]) -> Option<String> {
    match alphabet {
        Alphabet::Unicode => symbols.iter().map(|&c| char::from_u32(c)).collect(),
        Alphabet::Utf16 => {
            let units: Vec<u16> = symbols.iter().map(|&c| c as u16).collect();
            String::from_utf16(&units).ok()
        }
        Alphabet::Bytes => String::from_utf8(symbols.iter().map(|&c| c as u8).collect()).ok(),
    }
}

fn describe(input: &str, pattern: &str) -> String {
    let has = |p: &str| pattern.contains(p);
    let nl_end = input.ends_with('\n') && input.len() > 1;
    if input.chars().any(|c| c as u32 > 0xFFFF) {
        return "non-BMP character: one symbol in Unicode mode, two UTF-16 units without the Unicode flag".into();
    }
    if input.chars().any(|c| c.is_numeric() && !c.is_ascii_digit()) && (has("\\d") || has("\\w")) {
        return "\\d / \\w: Unicode digits versus ASCII digits".into();
    }
    if input.chars().any(|c| c.is_alphabetic() && !c.is_ascii()) && (has("\\w") || has("\\b")) {
        return "\\w / \\b: Unicode letters versus ASCII word characters".into();
    }
    if input.chars().any(|c| c.is_whitespace() && !c.is_ascii()) && has("\\s") {
        return "\\s: the set of whitespace characters differs".into();
    }
    if nl_end && has("$") {
        return "$ before a trailing newline: accepted by Python and PCRE2, not by ECMAScript, Go or Rust".into();
    }
    if input
        .chars()
        .any(|c| matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}' | '\u{85}'))
        && has(".")
    {
        return ". and line terminators: which characters the dot excludes differs (use the dot-all flag)".into();
    }
    if input.chars().any(|c| matches!(c, '\u{17f}' | '\u{212a}')) {
        return "case folding of special characters (long s, Kelvin sign)".into();
    }
    if input.is_ascii() && input.bytes().any(|b| b >= 0x80) {
        return "byte mode versus character mode".into();
    }
    "the dialects interpret this construct differently".into()
}

struct Compiled {
    label: String,
    pattern: Pattern,
    lang: Language,
}

fn compile_all(text: &str, rs: &[Reading], opt: &Options) -> (Vec<Compiled>, Vec<Rejected>) {
    let (mut ok, mut bad) = (Vec::new(), Vec::new());
    for r in rs {
        let attempt = || -> Result<Compiled, RexactError> {
            let (flags, _) = Flags::from_letters(r.dialect, &r.flags)?;
            let pattern = Pattern::parse(text, r.dialect, flags)?;
            let lang = Language::compile(&pattern, opt.alphabet, opt.mode, &opt.limits)?;
            Ok(Compiled {
                label: r.label.clone(),
                pattern,
                lang,
            })
        };
        match attempt() {
            Ok(c) => ok.push(c),
            Err(e) => bad.push(Rejected {
                label: r.label.clone(),
                code: e.kind.code(),
                message: e.to_string(),
            }),
        }
    }
    (ok, bad)
}

/// Compare two readings. `Ok(None)` = proven equal; `Ok(Some(..))` = differ;
/// `Err(reason)` = undecided.
fn compare(
    a: &mut Compiled,
    b: &mut Compiled,
    text: &str,
    opt: &Options,
) -> Result<Option<(String, bool, Basis)>, String> {
    let (aa, ab) = (a.lang.alphabet(), b.lang.alphabet());
    if aa == ab {
        let o = Options {
            alphabet: Some(aa),
            ..opt.clone()
        };
        let mut prep = prepare(&[&a.pattern, &b.pattern], &o).map_err(|e| e.to_string())?;
        let (x, y) = (prep.roots[0], prep.roots[1]);
        return match equiv_terms(&mut prep.store, x, y, aa, &opt.limits) {
            EquivOutcome::Equivalent(_) => Ok(None),
            EquivOutcome::NotEquivalent {
                witness,
                accepted_by,
            } => {
                let s = decode(aa, &witness.symbols).ok_or("counterexample is not valid text")?;
                Ok(Some((s, accepted_by == Side::A, Basis::Exact)))
            }
            EquivOutcome::Unknown(code) => Err(format!("{} reached", code.code())),
        };
    }
    // Different alphabets: bounded search over candidate strings.
    let mut candidates: Vec<String> = PROBES.iter().map(|s| s.to_string()).collect();
    for c in [&mut *a, &mut *b] {
        let alpha = c.lang.alphabet();
        if let Ok(m) = c.lang.minimal() {
            for accepting in [true, false] {
                if let Ok(v) = crate::witness::k_shortest(&m, accepting, 40, &opt.limits) {
                    candidates.extend(v.iter().filter_map(|w| decode(alpha, w)));
                }
            }
        }
    }
    candidates.sort_by(|x, y| (x.chars().count(), x).cmp(&(y.chars().count(), y)));
    candidates.dedup();
    for s in candidates {
        let ra = a.lang.matches(&s).map_err(|e| e.to_string())?;
        let rb = b.lang.matches(&s).map_err(|e| e.to_string())?;
        if ra != rb {
            return Ok(Some((s, ra, Basis::Search)));
        }
    }
    let _ = text;
    Err(
        "different alphabet modes: no difference found by bounded search, equality not proven"
            .into(),
    )
}

/// Analyse `text` under every reading.
pub fn dialects(text: &str, extra_flags: &str, opt: &Options) -> DialectReport {
    let rs = readings(extra_flags);
    let (mut ok, rejected) = compile_all(text, &rs, opt);
    // Group by pairwise comparison with each group's representative.
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut unknown: Vec<(String, String, String)> = Vec::new();
    let mut divergences: Vec<Divergence> = Vec::new();
    for i in 0..ok.len() {
        let mut placed = false;
        for group in groups.iter_mut() {
            // Representatives always precede the reading being placed.
            let rep = group[0];
            let (left, right) = ok.split_at_mut(i);
            if let Ok(None) = compare(&mut left[rep], &mut right[0], text, opt) {
                group.push(i);
                placed = true;
                break;
            }
        }
        if !placed {
            groups.push(vec![i]);
        }
    }
    for g1 in 0..groups.len() {
        for g2 in g1 + 1..groups.len() {
            let (i, j) = (groups[g1][0], groups[g2][0]);
            let (left, right) = ok.split_at_mut(j);
            let (a, b) = (&mut left[i], &mut right[0]);
            let names = |g: &Vec<usize>, ok: &[Compiled]| {
                g.iter().map(|&k| ok[k].label.clone()).collect::<Vec<_>>()
            };
            match compare(a, b, text, opt) {
                Ok(Some((input, by_a, basis))) => {
                    let cause = describe(&input, text);
                    divergences.push(Divergence {
                        a: names(&groups[g1], &ok),
                        b: names(&groups[g2], &ok),
                        input,
                        accepted_by_a: by_a,
                        cause,
                        basis,
                    });
                }
                Ok(None) => {}
                Err(why) => unknown.push((ok[i].label.clone(), ok[j].label.clone(), why)),
            }
        }
    }
    let groups = groups
        .iter()
        .map(|g| g.iter().map(|&k| ok[k].label.clone()).collect())
        .collect();
    DialectReport {
        groups,
        divergences,
        unknown,
        rejected,
    }
}
