//! Repair of vulnerable patterns (FR-D09, FR-D11).
//!
//! Candidates come from two sources: local rewrite rules applied to the
//! pattern's own source text (merging nested quantifiers, removing duplicate
//! alternatives, combining adjacent repeats of the same item, factoring a
//! common prefix) and, when it preserves the matching mode, a pattern
//! synthesised from the minimal automaton.
//!
//! Contract: a candidate is offered only if (1) it parses in the target
//! dialect, (2) it is proven equivalent to the original in the analysed
//! matching mode by [`crate::equiv`] (certificate checked independently), and
//! (3) the ReDoS analysis puts it in a strictly better class. Nothing else is
//! ever shown (RULE-02). Equivalence is about accepted inputs: capture groups
//! and reported spans may differ, and every repair says so.

use crate::decide::{equiv, EquivOutcome, Options};
use crate::redos::{analyze, Class};
use rexact_core::Mode;
use rexact_syntax::ast::{Node, NodeKind};
use rexact_syntax::error::RexactError;
use rexact_syntax::Pattern;
use std::collections::HashSet;

/// One proven, better rewrite.
#[derive(Debug, Clone)]
pub struct Repair {
    /// The rewritten pattern text.
    pub text: String,
    /// Class of the rewrite.
    pub class: Class,
    /// Which rule or method produced it.
    pub origin: String,
    /// True when the number of capture groups changed.
    pub changes_captures: bool,
    /// Pairs in the equivalence certificate.
    pub proof_pairs: usize,
}

/// Outcome of a repair attempt.
#[derive(Debug, Clone)]
pub struct RepairResult {
    /// Class of the original.
    pub original: Class,
    /// Proven, strictly better rewrites, best first.
    pub repairs: Vec<Repair>,
    /// Why nothing was found, or caveats.
    pub notes: Vec<String>,
    /// Hardened-wrapper recommendation when no equivalent repair exists (FR-D11).
    pub wrapper: Option<String>,
}

fn slice(src: &[char], n: &Node) -> String {
    src.get(n.span.start..n.span.end.min(src.len()))
        .unwrap_or(&[])
        .iter()
        .collect()
}

fn quant(n: &Node) -> Option<(char, bool)> {
    if let NodeKind::Repeat {
        min, max, greedy, ..
    } = &n.kind
    {
        return match (min, max) {
            (0, None) => Some(('*', *greedy)),
            (1, None) => Some(('+', *greedy)),
            (0, Some(1)) => Some(('?', *greedy)),
            _ => None,
        };
    }
    None
}

fn is_atom(n: &Node) -> bool {
    matches!(
        n.kind,
        NodeKind::Literal(_)
            | NodeKind::Class(_)
            | NodeKind::ClassSet(_)
            | NodeKind::Any
            | NodeKind::Group { .. }
    )
}

fn atom_text(src: &[char], n: &Node) -> String {
    let t = slice(src, n);
    if is_atom(n) {
        t
    } else {
        format!("(?:{t})")
    }
}

fn merge_q(a: char, b: char) -> char {
    match (a, b) {
        ('*', _) | (_, '*') => '*',
        ('+', '+') => '+',
        ('?', '?') => '?',
        _ => '*', // one of them is '+' and the other '?'
    }
}

/// Peel capturing and non-capturing groups that wrap exactly one node.
fn unwrap_group(n: &Node) -> &Node {
    match &n.kind {
        NodeKind::Group { node, .. } => unwrap_group(node),
        _ => n,
    }
}

fn replace(src: &[char], n: &Node, with: &str) -> String {
    let mut s: String = src[..n.span.start].iter().collect();
    s.push_str(with);
    s.extend(&src[n.span.end..]);
    s
}

fn walk(src: &[char], n: &Node, out: &mut Vec<(String, &'static str)>) {
    match &n.kind {
        NodeKind::Repeat { node, .. } => {
            // R1: (X q1) q2  ->  X q
            let inner_node = unwrap_group(node);
            if let (Some((q2, g2)), Some((q1, g1))) = (quant(n), quant(inner_node)) {
                if g1 && g2 && matches!(node.kind, NodeKind::Group { .. }) {
                    if let NodeKind::Repeat { node: x, .. } = &inner_node.kind {
                        let q = merge_q(q1, q2);
                        out.push((
                            replace(src, n, &format!("{}{q}", atom_text(src, x))),
                            "merge nested quantifiers",
                        ));
                    }
                }
            }
            walk(src, node, out);
        }
        NodeKind::Alt(v) => {
            // R2: remove duplicate alternatives.
            let texts: Vec<String> = v.iter().map(|x| slice(src, x)).collect();
            let mut seen = HashSet::new();
            let uniq: Vec<&String> = texts.iter().filter(|t| seen.insert((*t).clone())).collect();
            if uniq.len() < texts.len() {
                let body = uniq
                    .iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join("|");
                out.push((replace(src, n, &body), "remove duplicate alternatives"));
            }
            // R4: all alternatives share a first literal: factor it out.
            let firsts: Vec<Option<u32>> = v
                .iter()
                .map(|x| match &x.kind {
                    NodeKind::Literal(c) => Some(*c),
                    NodeKind::Concat(items) => items.first().and_then(|f| {
                        if let NodeKind::Literal(c) = f.kind {
                            Some(c)
                        } else {
                            None
                        }
                    }),
                    _ => None,
                })
                .collect();
            if v.len() >= 2 && firsts.iter().all(|f| f.is_some() && *f == firsts[0]) {
                let rest: Vec<String> = v
                    .iter()
                    .map(|x| match &x.kind {
                        NodeKind::Concat(items) => {
                            let tail: String = src[items[1].span.start..x.span.end.min(src.len())]
                                .iter()
                                .collect();
                            if items.len() == 1 {
                                String::new()
                            } else {
                                tail
                            }
                        }
                        _ => String::new(),
                    })
                    .collect();
                let first = slice(
                    src,
                    match &v[0].kind {
                        NodeKind::Concat(items) => &items[0],
                        _ => &v[0],
                    },
                );
                out.push((
                    replace(src, n, &format!("{first}(?:{})", rest.join("|"))),
                    "factor common prefix",
                ));
            }
            v.iter().for_each(|x| walk(src, x, out));
        }
        NodeKind::Concat(items) => {
            // R5: adjacent repeats of the same item.
            for w in items.windows(2) {
                let (a, b) = (&w[0], &w[1]);
                let both = |x: &Node| {
                    if let NodeKind::Repeat { node, .. } = &x.kind {
                        Some(slice(src, node))
                    } else {
                        None
                    }
                };
                match (quant(a), quant(b), both(a), both(b)) {
                    (Some((qa, true)), Some((qb, true)), Some(ta), Some(tb))
                        if ta == tb && matches!(qa, '*' | '+') && matches!(qb, '*' | '+') =>
                    {
                        let q = if qa == '+' || qb == '+' { '+' } else { '*' };
                        let atom = if let NodeKind::Repeat { node, .. } = &a.kind {
                            atom_text(src, node)
                        } else {
                            ta
                        };
                        let mut s: String = src[..a.span.start].iter().collect();
                        s.push_str(&format!("{atom}{q}"));
                        s.extend(&src[b.span.end..]);
                        out.push((s, "combine adjacent repeats of the same item"));
                    }
                    (Some(('*', true)), None, Some(ta), None)
                        if ta == slice(src, b) && is_atom(b) =>
                    {
                        let mut s: String = src[..a.span.start].iter().collect();
                        s.push_str(&format!("{ta}+"));
                        s.extend(&src[b.span.end..]);
                        out.push((s, "combine a repeat with the item that follows it"));
                    }
                    _ => {}
                }
            }
            items.iter().for_each(|x| walk(src, x, out));
        }
        NodeKind::Group { node, .. }
        | NodeKind::FlagGroup { node, .. }
        | NodeKind::Look { node, .. } => walk(src, node, out),
        _ => {}
    }
}

fn has_context(n: &Node) -> bool {
    match &n.kind {
        NodeKind::Assert(_) | NodeKind::Look { .. } => true,
        NodeKind::Concat(v) | NodeKind::Alt(v) => v.iter().any(has_context),
        NodeKind::Repeat { node, .. }
        | NodeKind::Group { node, .. }
        | NodeKind::FlagGroup { node, .. } => has_context(node),
        _ => false,
    }
}

/// Find proven repairs for `pattern` in the mode of `opt`.
pub fn repair(pattern: &Pattern, opt: &Options) -> Result<RepairResult, RexactError> {
    let original = analyze(pattern, opt)?;
    let mut notes = Vec::new();
    if original.class == Class::Linear {
        notes.push("the pattern is already linear; nothing to repair".to_string());
        return Ok(RepairResult {
            original: original.class,
            repairs: vec![],
            notes,
            wrapper: None,
        });
    }
    if matches!(original.class, Class::Unknown(_)) {
        notes.push(
            "the class of the original is unknown, so no repair can be shown to be an improvement"
                .to_string(),
        );
        return Ok(RepairResult {
            original: original.class,
            repairs: vec![],
            notes,
            wrapper: None,
        });
    }
    let src: Vec<char> = pattern.source.chars().collect();
    let mut frontier = vec![(pattern.source.clone(), String::new())];
    let mut seen: HashSet<String> = HashSet::from([pattern.source.clone()]);
    let mut candidates: Vec<(String, String)> = Vec::new();
    for _depth in 0..3 {
        let mut next = Vec::new();
        for (text, _) in &frontier {
            let Ok(p) = Pattern::parse(text, pattern.dialect, pattern.flags) else {
                continue;
            };
            let chars: Vec<char> = text.chars().collect();
            let mut found = Vec::new();
            walk(&chars, &p.ast, &mut found);
            for (t, why) in found {
                if seen.insert(t.clone()) {
                    candidates.push((t.clone(), why.to_string()));
                    next.push((t, why.to_string()));
                }
            }
        }
        frontier = next;
        if candidates.len() > 60 {
            break;
        }
    }
    let _ = src;
    // Automaton-synthesised candidate (full-mode language), only where it can preserve the mode.
    if opt.mode == Mode::Full || !has_context(&pattern.ast) {
        let o = Options {
            mode: Mode::Full,
            ..opt.clone()
        };
        if let Ok(r) = crate::synth::simplify_any(pattern, pattern.dialect, pattern.flags, &o) {
            if seen.insert(r.clone()) {
                candidates.push((r, "synthesised from the minimal automaton".to_string()));
            }
        }
    }

    let mut repairs: Vec<Repair> = Vec::new();
    let mut rejected_unproven = 0;
    for (text, origin) in candidates {
        let Ok(cand) = Pattern::parse(&text, pattern.dialect, pattern.flags) else {
            continue;
        };
        let proof = match equiv(pattern, &cand, opt) {
            Ok(r) => match r.outcome {
                EquivOutcome::Equivalent(c) => c,
                _ => {
                    rejected_unproven += 1;
                    continue;
                }
            },
            Err(_) => continue,
        };
        let Ok(report) = analyze(&cand, opt) else {
            continue;
        };
        if report.class.rank() < original.class.rank() && !matches!(report.class, Class::Unknown(_))
        {
            repairs.push(Repair {
                changes_captures: cand.group_count != pattern.group_count,
                text,
                class: report.class,
                origin,
                proof_pairs: proof.pairs,
            });
        }
    }
    repairs.sort_by(|a, b| {
        (a.class.rank(), a.text.chars().count()).cmp(&(b.class.rank(), b.text.chars().count()))
    });
    repairs.truncate(5);
    let _ = rejected_unproven;
    notes.push("repairs preserve which inputs match; capture-group contents and reported match spans may differ".to_string());
    let wrapper = repairs.is_empty().then(|| {
        "no equivalent repair was found. Bound the input length before matching, apply a match timeout, or run the pattern on a linear-time engine (Go, Rust, RE2)".to_string()
    });
    if repairs.is_empty() {
        notes.push(
            "none of the rewrite rules produced a proven, strictly better pattern".to_string(),
        );
    }
    Ok(RepairResult {
        original: original.class,
        repairs,
        notes,
        wrapper,
    })
}
