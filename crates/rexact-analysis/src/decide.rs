//! Decision procedures: equivalence, inclusion, disjointness, emptiness,
//! universality, relationship (FR-C01..C03).
//!
//! Contract: every answer is one of three outcomes (RULE-01): proven (with a
//! certificate), refuted (with a shortest counterexample, re-checked by the
//! independent checker before it is returned, RULE-03) or unknown (a limit was
//! reached, with the code of the limit). Unknown is never converted to either
//! of the others (RULE-04).
//!
//! Algorithm: breadth-first exploration of pairs of derivatives with classes
//! ordered by smallest member, so the first mismatching pair yields the
//! shortlex-smallest counterexample. A closed exploration is the certificate.

use crate::display::Witness;
use crate::setexpr::Source;
use rexact_core::charset::{refine_all, CharSet};
use rexact_core::limits::{Budget, Limits};
use rexact_core::term::{TermId, TermStore, NO_CTX};
use rexact_core::{Alphabet, Mode};
use rexact_syntax::error::{ErrorCode, RexactError};
use std::collections::HashMap;

/// Memory charged per explored pair (two interned terms and a table slot).
const PAIR_BYTES: u64 = 256;

/// Settings shared by every analysis.
#[derive(Debug, Clone)]
pub struct Options {
    /// Alphabet mode; `None` picks the common default of the patterns.
    pub alphabet: Option<Alphabet>,
    /// Full or search matching.
    pub mode: Mode,
    /// Resource limits.
    pub limits: Limits,
    /// Re-verify certificates with the independent checker before returning.
    pub verify_certificate: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            alphabet: None,
            mode: Mode::Full,
            limits: Limits::default(),
            verify_certificate: true,
        }
    }
}

/// Which pattern accepts a string.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// The first pattern.
    A,
    /// The second pattern.
    B,
}

/// Evidence that two terms are equivalent: the `rexact-cert` JSON document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Certificate {
    /// The document, verifiable with `rexact_check::check_certificate`.
    pub json: String,
    /// Number of listed derivative pairs.
    pub pairs: usize,
}

/// Outcome of comparing two languages for equality.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EquivOutcome {
    /// Proven equal.
    Equivalent(Certificate),
    /// Refuted: a shortest string accepted by exactly one side.
    NotEquivalent {
        /// The counterexample.
        witness: Witness,
        /// The side that accepts it.
        accepted_by: Side,
    },
    /// A limit was reached before a verdict.
    Unknown(ErrorCode),
}

/// Result of an analysis on two patterns, with the context to report it.
#[derive(Debug, Clone)]
pub struct EquivResult {
    /// The verdict.
    pub outcome: EquivOutcome,
    /// Alphabet mode used.
    pub alphabet: Alphabet,
    /// Matching mode used.
    pub mode: Mode,
    /// Caveats the user should see (mixed alphabets, search-mode spans).
    pub notes: Vec<String>,
}

/// Patterns lowered into one shared store.
pub struct Prepared {
    /// Shared term store.
    pub store: TermStore,
    /// One root per input pattern.
    pub roots: Vec<TermId>,
    /// Alphabet in force.
    pub alphabet: Alphabet,
    /// Notes accumulated while preparing.
    pub notes: Vec<String>,
}

/// Lower sources (patterns or set expressions) into one store under a common
/// alphabet.
pub fn prepare(patterns: &[&dyn Source], opt: &Options) -> Result<Prepared, RexactError> {
    let mut notes = Vec::new();
    let defaults: Vec<Alphabet> = patterns.iter().flat_map(|p| p.alphabets()).collect();
    let alphabet = match opt.alphabet {
        Some(a) => a,
        None if defaults.windows(2).all(|w| w[0] == w[1]) => {
            defaults.first().copied().unwrap_or(Alphabet::Unicode)
        }
        None => {
            notes.push(
                "the patterns have different default alphabets; compared over Unicode scalar values (use --alphabet to override)"
                    .to_string(),
            );
            Alphabet::Unicode
        }
    };
    let mut store = TermStore::new(alphabet.universe());
    let mut roots = Vec::with_capacity(patterns.len());
    for p in patterns {
        roots.push(p.lower(&mut store, alphabet, opt.mode, &opt.limits)?);
        notes.extend(p.notes());
    }
    if opt.mode == Mode::Search {
        notes.push(
            "search mode compares the sets of inputs that contain a match; two equivalent patterns can still report different match spans"
                .to_string(),
        );
    }
    Ok(Prepared {
        store,
        roots,
        alphabet,
        notes,
    })
}

fn json_ranges(s: &CharSet) -> String {
    let parts: Vec<String> = s
        .ranges()
        .iter()
        .map(|&(l, h)| format!("[{l},{h}]"))
        .collect();
    format!("[{}]", parts.join(","))
}

/// Decide whether two terms in `store` denote the same language.
pub fn equiv_terms(
    store: &mut TermStore,
    a: TermId,
    b: TermId,
    alphabet: Alphabet,
    limits: &Limits,
) -> EquivOutcome {
    let (pa, pb) = (store.partition(a), store.partition(b));
    let classes = refine_all(&pa, &pb);
    let dep = |s: &TermStore, x: TermId, y: TermId| s.ctx_dep(x) || s.ctx_dep(y);
    let start_ctx = if dep(store, a, b) {
        store.ctx_start()
    } else {
        NO_CTX
    };
    if a == b {
        return EquivOutcome::Equivalent(build_certificate(
            store,
            alphabet,
            &classes,
            a,
            b,
            start_ctx,
            &[],
        ));
    }
    let mut budget = Budget::new(limits.clone());
    let reps: Vec<u32> = classes.iter().filter_map(CharSet::smallest).collect();

    // nodes[i] = (left, right, context, parent index, symbol that led here)
    let mut nodes: Vec<(TermId, TermId, u32, usize, u32)> = vec![(a, b, start_ctx, usize::MAX, 0)];
    let mut seen: HashMap<(TermId, TermId, u32), usize> = HashMap::new();
    seen.insert((a, b, start_ctx), 0);
    let mut seen_terms = store.approx_bytes();
    let mut head = 0;
    while head < nodes.len() {
        if let Err(code) = budget.check_time() {
            return EquivOutcome::Unknown(code);
        }
        let (x, y, ctx, _, _) = nodes[head];
        let (ax, ay) = (store.accepting(x, ctx), store.accepting(y, ctx));
        if ax != ay {
            let mut symbols = Vec::new();
            let mut i = head;
            while nodes[i].3 != usize::MAX {
                symbols.push(nodes[i].4);
                i = nodes[i].3;
            }
            symbols.reverse();
            let accepted_by = if ax { Side::A } else { Side::B };
            return EquivOutcome::NotEquivalent {
                witness: Witness::new(symbols, alphabet),
                accepted_by,
            };
        }
        for &rep in &reps {
            let (dx, dy) = (store.deriv_in(x, rep, ctx), store.deriv_in(y, rep, ctx));
            let next_ctx = if dep(store, dx, dy) {
                store.advance_ctx(ctx, rep)
            } else {
                NO_CTX
            };
            if dx == dy || seen.contains_key(&(dx, dy, next_ctx)) {
                continue;
            }
            let now_bytes = store.approx_bytes();
            let grown = now_bytes.saturating_sub(seen_terms);
            seen_terms = now_bytes;
            if let Err(code) = budget
                .add_states(1)
                .and_then(|()| budget.add_memory(PAIR_BYTES + grown))
            {
                return EquivOutcome::Unknown(code);
            }
            seen.insert((dx, dy, next_ctx), nodes.len());
            nodes.push((dx, dy, next_ctx, head, rep));
        }
        head += 1;
    }
    let pairs: Vec<(TermId, TermId, u32)> = nodes.iter().map(|n| (n.0, n.1, n.2)).collect();
    let cert = build_certificate(store, alphabet, &classes, a, b, start_ctx, &pairs);
    // The independent checker holds unshared terms and needs roughly 64x the certificate size in
    // memory; a certificate it cannot be given within the memory limit is not claimed (RULE-02).
    if (cert.json.len() as u64).saturating_mul(64) > limits.memory_bytes {
        return EquivOutcome::Unknown(ErrorCode::L003);
    }
    EquivOutcome::Equivalent(cert)
}

fn ctx_json(store: &TermStore, id: u32) -> String {
    if id == NO_CTX {
        return "null".to_string();
    }
    let c = store.ctx(id);
    let tracks: Vec<String> = c
        .tracks
        .iter()
        .map(|&t| format!("\"{}\"", store.to_spec(t)))
        .collect();
    format!(
        "{{\"s\":{},\"b\":{},\"t\":[{}]}}",
        c.start,
        c.bits,
        tracks.join(",")
    )
}

fn build_certificate(
    store: &mut TermStore,
    alphabet: Alphabet,
    classes: &[CharSet],
    a: TermId,
    b: TermId,
    start_ctx: u32,
    pairs: &[(TermId, TermId, u32)],
) -> Certificate {
    // Identical pairs are trivially equivalent and need not be listed.
    let listed: Vec<&(TermId, TermId, u32)> = pairs.iter().filter(|(x, y, _)| x != y).collect();
    let classes_json: Vec<String> = classes.iter().map(json_ranges).collect();
    let pairs_json: Vec<String> = listed
        .iter()
        .map(|(x, y, c)| {
            format!(
                "[\"{}\",\"{}\",{}]",
                store.to_spec(*x),
                store.to_spec(*y),
                ctx_json(store, *c)
            )
        })
        .collect();
    let aux: Vec<String> = store.aux_sets().iter().map(json_ranges).collect();
    let trackers: Vec<String> = (0..=u8::MAX)
        .map_while(|i| store.tracker_body(i))
        .map(|b| format!("\"{}\"", store.to_spec(b)))
        .collect();
    let json = format!(
        "{{\"format\":\"rexact-cert\",\"version\":1,\"alphabet\":\"{}\",\"universe\":{},\"classes\":[{}],\"aux\":[{}],\"trackers\":[{}],\"start_ctx\":{},\"a\":\"{}\",\"b\":\"{}\",\"pairs\":[{}]}}",
        alphabet.name(),
        json_ranges(store.universe()),
        classes_json.join(","),
        aux.join(","),
        trackers.join(","),
        ctx_json(store, start_ctx),
        store.to_spec(a),
        store.to_spec(b),
        pairs_json.join(",")
    );
    Certificate {
        json,
        pairs: listed.len(),
    }
}

/// Re-check evidence with the independent checker (RULE-03). A failure is a
/// hard error (`RX-E001` / `RX-E002`), never a warning.
pub fn verify_outcome(
    store: &TermStore,
    a: TermId,
    b: TermId,
    outcome: &EquivOutcome,
    verify_certificate: bool,
) -> Result<(), RexactError> {
    let fail = |code: ErrorCode, why: String| {
        let mut e = RexactError::new(code);
        e.detail = Some(why);
        e
    };
    match outcome {
        EquivOutcome::NotEquivalent {
            witness,
            accepted_by,
        } => {
            let (sa, sb) = (store.to_spec(a), store.to_spec(b));
            match rexact_check::check_counterexample(&sa, &sb, &witness.symbols) {
                Ok((x, y)) if x != y && (x == (*accepted_by == Side::A)) => Ok(()),
                Ok((x, y)) => Err(fail(
                    ErrorCode::E002,
                    format!("independent matcher says A accepts: {x}, B accepts: {y}"),
                )),
                Err(e) => Err(fail(ErrorCode::E002, e.to_string())),
            }
        }
        EquivOutcome::Equivalent(c) if verify_certificate => {
            rexact_check::check_certificate(&c.json)
                .map(|_| ())
                .map_err(|e| fail(ErrorCode::E001, e.message))
        }
        _ => Ok(()),
    }
}

fn two_sided(
    a: &dyn Source,
    b: &dyn Source,
    opt: &Options,
    combine: impl FnOnce(&mut TermStore, TermId, TermId) -> (TermId, TermId),
) -> Result<EquivResult, RexactError> {
    let mut prep = prepare(&[a, b], opt)?;
    let (x, y) = combine(&mut prep.store, prep.roots[0], prep.roots[1]);
    let outcome = equiv_terms(&mut prep.store, x, y, prep.alphabet, &opt.limits);
    verify_outcome(&prep.store, x, y, &outcome, opt.verify_certificate)?;
    Ok(EquivResult {
        outcome,
        alphabet: prep.alphabet,
        mode: opt.mode,
        notes: prep.notes,
    })
}

/// `equiv A B`: are the languages equal?
pub fn equiv(a: &dyn Source, b: &dyn Source, opt: &Options) -> Result<EquivResult, RexactError> {
    two_sided(a, b, opt, |_, x, y| (x, y))
}

/// Outcome of a yes/no query about languages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// The property holds, with a proof.
    Holds(Certificate),
    /// The property fails, with a shortest witness.
    Fails(Witness),
    /// A limit was reached.
    Unknown(ErrorCode),
}

/// Result of a query, with context.
#[derive(Debug, Clone)]
pub struct DecisionResult {
    /// The decision.
    pub decision: Decision,
    /// Alphabet mode used.
    pub alphabet: Alphabet,
    /// Matching mode used.
    pub mode: Mode,
    /// Caveats.
    pub notes: Vec<String>,
}

fn emptiness_of(prep: &mut Prepared, t: TermId, opt: &Options) -> Result<Decision, RexactError> {
    let z = prep.store.empty();
    let outcome = equiv_terms(&mut prep.store, t, z, prep.alphabet, &opt.limits);
    verify_outcome(&prep.store, t, z, &outcome, opt.verify_certificate)?;
    Ok(match outcome {
        EquivOutcome::Equivalent(c) => Decision::Holds(c),
        EquivOutcome::NotEquivalent { witness, .. } => Decision::Fails(witness),
        EquivOutcome::Unknown(c) => Decision::Unknown(c),
    })
}

fn decision(prep: Prepared, d: Decision, opt: &Options) -> DecisionResult {
    DecisionResult {
        decision: d,
        alphabet: prep.alphabet,
        mode: opt.mode,
        notes: prep.notes,
    }
}

/// `empty A`: does A match nothing? On failure the witness is a shortest match.
pub fn empty(a: &dyn Source, opt: &Options) -> Result<DecisionResult, RexactError> {
    let mut prep = prepare(&[a], opt)?;
    let t = prep.roots[0];
    let d = emptiness_of(&mut prep, t, opt)?;
    Ok(decision(prep, d, opt))
}

/// `universal A`: does A match every string? On failure the witness is a
/// shortest string that A does not match.
pub fn universal(a: &dyn Source, opt: &Options) -> Result<DecisionResult, RexactError> {
    let mut prep = prepare(&[a], opt)?;
    let n = prep.store.not(prep.roots[0]);
    let d = emptiness_of(&mut prep, n, opt)?;
    Ok(decision(prep, d, opt))
}

/// `subset A B`: is every match of A also a match of B? The witness is a
/// shortest string in A but not in B.
pub fn subset(
    a: &dyn Source,
    b: &dyn Source,
    opt: &Options,
) -> Result<DecisionResult, RexactError> {
    let mut prep = prepare(&[a, b], opt)?;
    let nb = prep.store.not(prep.roots[1]);
    let t = prep.store.inter(&[prep.roots[0], nb]);
    let d = emptiness_of(&mut prep, t, opt)?;
    Ok(decision(prep, d, opt))
}

/// `disjoint A B`: do A and B share no string? The witness is a shortest
/// common string.
pub fn disjoint(
    a: &dyn Source,
    b: &dyn Source,
    opt: &Options,
) -> Result<DecisionResult, RexactError> {
    let mut prep = prepare(&[a, b], opt)?;
    let t = prep.store.inter(&[prep.roots[0], prep.roots[1]]);
    let d = emptiness_of(&mut prep, t, opt)?;
    Ok(decision(prep, d, opt))
}

/// Relationship between two languages (FR-C02).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relation {
    /// Same language.
    Equal,
    /// A is strictly contained in B.
    ASubsetOfB,
    /// B is strictly contained in A.
    BSubsetOfA,
    /// They share strings and each has strings the other lacks.
    Overlapping,
    /// They share no string (and neither is empty).
    Disjoint,
    /// A limit was reached for at least one region.
    Unknown,
}

/// Comparison with a decision per region. A region's `Holds` means the region
/// is empty; `Fails` carries a shortest member.
#[derive(Debug, Clone)]
pub struct Comparison {
    /// The relationship.
    pub relation: Relation,
    /// Strings matched by A only.
    pub a_only: Decision,
    /// Strings matched by B only.
    pub b_only: Decision,
    /// Strings matched by both.
    pub both: Decision,
    /// Alphabet mode used.
    pub alphabet: Alphabet,
    /// Matching mode used.
    pub mode: Mode,
    /// Caveats.
    pub notes: Vec<String>,
}

/// `compare A B`.
pub fn compare(a: &dyn Source, b: &dyn Source, opt: &Options) -> Result<Comparison, RexactError> {
    let mut prep = prepare(&[a, b], opt)?;
    let (x, y) = (prep.roots[0], prep.roots[1]);
    let (nx, ny) = (prep.store.not(x), prep.store.not(y));
    let a_only_t = prep.store.inter(&[x, ny]);
    let b_only_t = prep.store.inter(&[y, nx]);
    let both_t = prep.store.inter(&[x, y]);
    let a_only = emptiness_of(&mut prep, a_only_t, opt)?;
    let b_only = emptiness_of(&mut prep, b_only_t, opt)?;
    let both = emptiness_of(&mut prep, both_t, opt)?;
    let empty_a = matches!(a_only, Decision::Holds(_));
    let empty_b = matches!(b_only, Decision::Holds(_));
    let empty_both = matches!(both, Decision::Holds(_));
    let any_unknown = [&a_only, &b_only, &both]
        .iter()
        .any(|d| matches!(d, Decision::Unknown(_)));
    let relation = if any_unknown {
        Relation::Unknown
    } else if empty_a && empty_b {
        Relation::Equal
    } else if empty_a {
        Relation::ASubsetOfB
    } else if empty_b {
        Relation::BSubsetOfA
    } else if empty_both {
        Relation::Disjoint
    } else {
        Relation::Overlapping
    };
    Ok(Comparison {
        relation,
        a_only,
        b_only,
        both,
        alphabet: prep.alphabet,
        mode: opt.mode,
        notes: prep.notes,
    })
}
