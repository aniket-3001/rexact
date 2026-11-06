//! Difference synthesis and simplification (FR-C05, FR-C06): patterns are
//! produced by [`crate::print::synthesize`] and *proven* before they are shown.
//!
//! Contract: every returned pattern was re-parsed in the requested dialect and
//! shown equivalent to the language it claims to denote with
//! [`crate::equiv_terms`] (RULE-02). If proof fails or a limit is hit, no
//! pattern is returned for that item.

use crate::decide::{equiv_terms, prepare, EquivOutcome, Options};
use crate::display::Witness;
use crate::setexpr::Source;
use crate::witness::k_shortest;
use rexact_core::term::{TermId, TermStore};
use rexact_core::{Alphabet, Mode};
use rexact_syntax::error::{ErrorCode, RexactError};
use rexact_syntax::{Dialect, Flags, Pattern};

/// Example strings and a proven pattern for one side of a difference.
#[derive(Debug, Clone)]
pub struct Region {
    /// Shortest members in shortlex order (at most the requested count).
    pub examples: Vec<Witness>,
    /// True when the region has no members at all.
    pub empty: bool,
    /// A pattern denoting exactly the region, proven; `Err` carries why none is shown.
    pub pattern: Result<String, ErrorCode>,
}

/// Result of `diff`.
#[derive(Debug, Clone)]
pub struct DiffResult {
    /// Strings of A that B lacks.
    pub a_minus_b: Region,
    /// Strings of B that A lacks.
    pub b_minus_a: Region,
    /// Alphabet in force.
    pub alphabet: Alphabet,
    /// Notes (full mode only, mixed alphabets...).
    pub notes: Vec<String>,
}

/// Default size cap for synthesised patterns.
pub const DEFAULT_CAP: usize = 4000;

/// Print the language of `term` as a pattern in `dialect` and prove it.
fn synth_proven(
    store: &mut TermStore,
    term: TermId,
    alphabet: Alphabet,
    dialect: Dialect,
    flags: Flags,
    opt: &Options,
) -> Result<String, ErrorCode> {
    let m = rexact_core::minimal_of_term(store, term, alphabet, &opt.limits).map_err(|e| e.kind)?;
    let text = crate::print::synthesize(&m, store.universe(), alphabet, dialect, DEFAULT_CAP)?;
    prove_text(store, term, &text, alphabet, dialect, flags, opt)?;
    Ok(text)
}

/// Parse `text` in `dialect`, lower it into `store`, and prove it equals `term`.
pub fn prove_text(
    store: &mut TermStore,
    term: TermId,
    text: &str,
    alphabet: Alphabet,
    dialect: Dialect,
    flags: Flags,
    opt: &Options,
) -> Result<(), ErrorCode> {
    let pat = Pattern::parse(text, dialect, flags).map_err(|e| e.kind)?;
    let t = rexact_core::lower_into(store, &pat, alphabet, Mode::Full, &opt.limits)
        .map_err(|e| e.kind)?;
    match equiv_terms(store, term, t, alphabet, &opt.limits) {
        EquivOutcome::Equivalent(_) => Ok(()),
        EquivOutcome::NotEquivalent { .. } => Err(ErrorCode::X001),
        EquivOutcome::Unknown(c) => Err(c),
    }
}

fn region(
    store: &mut TermStore,
    term: TermId,
    alphabet: Alphabet,
    dialect: Dialect,
    flags: Flags,
    count: usize,
    opt: &Options,
) -> Result<Region, RexactError> {
    let m = rexact_core::minimal_of_term(store, term, alphabet, &opt.limits)?;
    let examples = k_shortest(&m, true, count, &opt.limits).map_err(RexactError::new)?;
    let empty = examples.is_empty();
    let pattern = if empty {
        Ok("[^\\s\\S]".to_string())
    } else {
        synth_proven(store, term, alphabet, dialect, flags, opt)
    };
    Ok(Region {
        examples: examples
            .into_iter()
            .map(|s| Witness::new(s, alphabet))
            .collect(),
        empty,
        pattern,
    })
}

/// `diff A B` in full mode: examples and proven patterns for A−B and B−A.
pub fn diff(
    a: &dyn Source,
    b: &dyn Source,
    dialect: Dialect,
    flags: Flags,
    count: usize,
    opt: &Options,
) -> Result<DiffResult, RexactError> {
    let o = Options {
        mode: Mode::Full,
        ..opt.clone()
    };
    let mut prep = prepare(&[a, b], &o)?;
    let (x, y) = (prep.roots[0], prep.roots[1]);
    let (nx, ny) = (prep.store.not(x), prep.store.not(y));
    let amb = prep.store.inter(&[x, ny]);
    let bma = prep.store.inter(&[y, nx]);
    let alphabet = prep.alphabet;
    let mut notes = prep.notes.clone();
    if opt.mode == Mode::Search {
        notes.push("diff works in full mode; --mode search was ignored".to_string());
    }
    let r1 = region(&mut prep.store, amb, alphabet, dialect, flags, count, &o)?;
    let r2 = region(&mut prep.store, bma, alphabet, dialect, flags, count, &o)?;
    Ok(DiffResult {
        a_minus_b: r1,
        b_minus_a: r2,
        alphabet,
        notes,
    })
}

/// Result of `simplify`.
#[derive(Debug, Clone)]
pub struct SimplifyResult {
    /// A proven-equivalent pattern shorter than the input, if one was found.
    pub simplified: Option<String>,
    /// Length of the original text in characters.
    pub original_len: usize,
    /// Why nothing is offered, when `simplified` is `None`.
    pub reason: String,
    /// Alphabet in force.
    pub alphabet: Alphabet,
}

/// `simplify A`: offer a shorter equivalent pattern in `dialect`, proven in full mode.
pub fn simplify(
    pattern: &Pattern,
    dialect: Dialect,
    flags: Flags,
    opt: &Options,
) -> Result<SimplifyResult, RexactError> {
    let o = Options {
        mode: Mode::Full,
        ..opt.clone()
    };
    let mut prep = prepare(&[pattern], &o)?;
    let t = prep.roots[0];
    let alphabet = prep.alphabet;
    let original_len = pattern.source.chars().count();
    match synth_proven(&mut prep.store, t, alphabet, dialect, flags, &o) {
        Ok(text) if text.chars().count() < original_len => {
            Ok(SimplifyResult { simplified: Some(text), original_len, reason: String::new(), alphabet })
        }
        Ok(text) => Ok(SimplifyResult {
            simplified: None,
            original_len,
            reason: format!("the shortest equivalent pattern found has {} characters, not fewer than the original {}", text.chars().count(), original_len),
            alphabet,
        }),
        Err(code) => Ok(SimplifyResult {
            simplified: None,
            original_len,
            reason: format!("no proven pattern could be produced ({} {})", code.code(), code.meaning()),
            alphabet,
        }),
    }
}

/// The synthesised pattern for `pattern`'s full-mode language, proven, regardless of length.
/// Used by repair as a candidate source.
pub fn simplify_any(
    pattern: &Pattern,
    dialect: Dialect,
    flags: Flags,
    opt: &Options,
) -> Result<String, ErrorCode> {
    let o = Options {
        mode: Mode::Full,
        ..opt.clone()
    };
    let mut prep = prepare(&[pattern], &o).map_err(|e| e.kind)?;
    let t = prep.roots[0];
    let alphabet = prep.alphabet;
    synth_proven(&mut prep.store, t, alphabet, dialect, flags, &o)
}
