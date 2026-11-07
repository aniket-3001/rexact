//! ReDoS analysis (FR-D01..D06, D08, D10).
//!
//! Method, in three stages, each independent of the next:
//! 1. **Static ambiguity analysis** on the position (Glushkov) automaton:
//!    exponential ambiguity (EDA) is a strongly connected component of the
//!    self-product containing both a diagonal and an off-diagonal state;
//!    polynomial ambiguity (IDA chains) is found by reachability in the triple
//!    product. This proposes a vulnerable sub-expression and a pump.
//! 2. **Attack synthesis**: prefix (shortest path to the pump state), pump
//!    (shortest loop word), suffix (shortest continuation that makes the
//!    whole match fail, from the pattern's DFA).
//! 3. **Confirmation by simulation**: the step-counting backtracker
//!    ([`crate::sim`]) is run on `prefix pump^n suffix` for growing `n`, and
//!    the class reported is the one the measured step counts support.
//!
//! Every step count is a *prediction* for a naive backtracker (RULE-06);
//! `--verify` measures real engines.
//!
//! Contract: a `LINEAR` verdict means no ambiguity chain exists in the
//! position automaton (lookaround and anchors are treated as empty, which can
//! only add paths). `UNKNOWN` is returned when limits are hit or the static
//! and simulated evidence disagree; it is never promoted (RULE-04).

use crate::decide::Options;
use crate::sim::{compile, simulate, SimMode};
use rexact_core::charset::CharSet;
use rexact_core::resolved::{RKind, RNode};
use rexact_core::term::TermKind;
use rexact_core::{resolve, Alphabet, Mode};
use rexact_syntax::error::RexactError;
use rexact_syntax::Pattern;
use std::collections::{HashMap, VecDeque};

/// Largest number of automaton positions analysed.
pub const MAX_POSITIONS: usize = 220;
/// Visited-node cap for one triple-product search.
const TRIPLE_CAP: usize = 1_500_000;
/// Step cap for one simulation.
pub const SIM_CAP: u64 = 4_000_000;

/// Backtracking behaviour classes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Class {
    /// Time is linear in the input length.
    Linear,
    /// Time grows as `n^degree`.
    Polynomial(u32),
    /// Time grows exponentially.
    Exponential,
    /// Could not be decided; the reason is stated.
    Unknown(String),
}

impl Class {
    /// Text form: `LINEAR`, `POLYNOMIAL(3)`, `EXPONENTIAL`, `UNKNOWN`.
    pub fn label(&self) -> String {
        match self {
            Class::Linear => "LINEAR".into(),
            Class::Polynomial(d) => format!("POLYNOMIAL({d})"),
            Class::Exponential => "EXPONENTIAL".into(),
            Class::Unknown(_) => "UNKNOWN".into(),
        }
    }
    /// Severity order for comparing classes (higher is worse).
    pub fn rank(&self) -> u32 {
        match self {
            Class::Linear => 0,
            Class::Polynomial(d) => 1 + d,
            Class::Exponential => 1000,
            Class::Unknown(_) => 500,
        }
    }
}

/// An input family `prefix · pump^n · suffix`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attack {
    /// Symbols before the repeated part.
    pub prefix: Vec<u32>,
    /// The repeated part.
    pub pump: Vec<u32>,
    /// Symbols that make the whole match fail.
    pub suffix: Vec<u32>,
}

impl Attack {
    /// The concrete input for `n` repetitions.
    pub fn input(&self, n: usize) -> Vec<u32> {
        let mut v = self.prefix.clone();
        for _ in 0..n {
            v.extend(&self.pump);
        }
        v.extend(&self.suffix);
        v
    }
}

/// The result of analysing one pattern.
#[derive(Debug, Clone)]
pub struct RedosReport {
    /// Class supported by the evidence.
    pub class: Class,
    /// Matching mode analysed.
    pub mode: Mode,
    /// Alphabet mode in force.
    pub alphabet: Alphabet,
    /// Source span of the vulnerable sub-expression (scalar offsets, end exclusive).
    pub span: Option<(usize, usize)>,
    /// The synthesised attack, when the class is not linear.
    pub attack: Option<Attack>,
    /// Predicted (n, steps) samples from the step simulator.
    pub samples: Vec<(usize, u64)>,
    /// Caveats.
    pub notes: Vec<String>,
}

// ------------------------------------------------------------------- NFA

struct Nfa {
    sets: Vec<CharSet>,
    spans: Vec<(usize, usize)>,
    follow: Vec<Vec<usize>>,
    first: Vec<usize>,
    last: Vec<bool>,
    nullable: bool,
    approximated: bool,
}

struct Frag {
    first: Vec<usize>,
    last: Vec<usize>,
    nullable: bool,
}

struct Builder {
    nfa: Nfa,
    limit: usize,
}

impl Builder {
    fn pos(&mut self, set: CharSet, span: (usize, usize)) -> Option<usize> {
        if self.nfa.sets.len() >= self.limit {
            return None;
        }
        self.nfa.sets.push(set);
        self.nfa.spans.push(span);
        self.nfa.follow.push(Vec::new());
        self.nfa.last.push(false);
        Some(self.nfa.sets.len() - 1)
    }

    fn link(&mut self, from: &[usize], to: &[usize]) {
        for &f in from {
            for &t in to {
                // Parallel edges are kept: each is a distinct derivation, and the
                // number of distinct derivations is what backtracking explores.
                self.nfa.follow[f].push(t);
            }
        }
    }

    fn seq(&mut self, a: Frag, b: Frag) -> Frag {
        self.link(&a.last, &b.first);
        let mut first = a.first.clone();
        if a.nullable {
            first.extend(&b.first);
        }
        let mut last = b.last.clone();
        if b.nullable {
            last.extend(&a.last);
        }
        Frag {
            first,
            last,
            nullable: a.nullable && b.nullable,
        }
    }

    fn build(&mut self, n: &RNode) -> Option<Frag> {
        Some(match &n.kind {
            RKind::Empty => Frag {
                first: vec![],
                last: vec![],
                nullable: true,
            },
            RKind::Set(s) => {
                let p = self.pos(s.clone(), n.span)?;
                Frag {
                    first: vec![p],
                    last: vec![p],
                    nullable: false,
                }
            }
            RKind::Cat(v) => {
                let mut acc = Frag {
                    first: vec![],
                    last: vec![],
                    nullable: true,
                };
                for x in v {
                    let f = self.build(x)?;
                    acc = self.seq(acc, f);
                }
                acc
            }
            RKind::Alt(v) => {
                let mut acc = Frag {
                    first: vec![],
                    last: vec![],
                    nullable: false,
                };
                for x in v {
                    let f = self.build(x)?;
                    acc.first.extend(f.first);
                    acc.last.extend(f.last);
                    acc.nullable |= f.nullable;
                }
                acc
            }
            RKind::Repeat { node, min, max, .. } => {
                let mut acc = Frag {
                    first: vec![],
                    last: vec![],
                    nullable: true,
                };
                for _ in 0..*min {
                    let f = self.build(node)?;
                    acc = self.seq(acc, f);
                }
                match max {
                    None => {
                        let f = self.build(node)?;
                        self.link(&f.last.clone(), &f.first.clone());
                        let star = Frag {
                            first: f.first,
                            last: f.last,
                            nullable: true,
                        };
                        acc = self.seq(acc, star);
                    }
                    Some(m) => {
                        // Nested optional copies: copy i+1 is only reachable after copy i.
                        let mut chain: Vec<Frag> = Vec::new();
                        for _ in 0..(m - min) {
                            chain.push(self.build(node)?);
                        }
                        for i in 0..chain.len().saturating_sub(1) {
                            let (l, f) = (chain[i].last.clone(), chain[i + 1].first.clone());
                            self.link(&l, &f);
                        }
                        if let Some(head) = chain.first() {
                            let opt = Frag {
                                first: head.first.clone(),
                                last: chain.iter().flat_map(|c| c.last.clone()).collect(),
                                nullable: true,
                            };
                            acc = self.seq(acc, opt);
                        }
                    }
                }
                acc
            }
            RKind::Assert(_) | RKind::LookAhead { .. } | RKind::LookBehind { .. } => {
                self.nfa.approximated = true;
                Frag {
                    first: vec![],
                    last: vec![],
                    nullable: true,
                }
            }
        })
    }
}

fn build_nfa(root: &RNode, search_prefix: Option<CharSet>) -> Option<Nfa> {
    let mut b = Builder {
        nfa: Nfa {
            sets: vec![],
            spans: vec![],
            follow: vec![],
            first: vec![],
            last: vec![],
            nullable: false,
            approximated: false,
        },
        limit: MAX_POSITIONS,
    };
    // Unanchored search restarts at every position: model it as a leading Σ*.
    let sigma = match search_prefix {
        Some(u) => {
            let p = b.pos(u, (0, 0))?;
            b.nfa.follow[p].push(p);
            Some(p)
        }
        None => None,
    };
    let f = b.build(root)?;
    let mut nfa = b.nfa;
    nfa.first = f.first.clone();
    nfa.nullable = f.nullable;
    for &l in &f.last {
        nfa.last[l] = true;
    }
    if let Some(s) = sigma {
        let first = nfa.first.clone();
        for t in first {
            nfa.follow[s].push(t);
        }
        nfa.first.insert(0, s);
        if nfa.nullable {
            nfa.last[s] = true;
        }
    }
    Some(nfa)
}

/// Successors from state `s` (`n` is the virtual initial state).
fn succ(nfa: &Nfa, s: usize) -> &[usize] {
    if s == nfa.sets.len() {
        &nfa.first
    } else {
        &nfa.follow[s]
    }
}

// ------------------------------------------------------- ambiguity analysis

struct Ambiguity {
    /// 0 = none, `u32::MAX` = exponential, else polynomial degree of paths.
    degree: u32,
    pump: Vec<usize>,    // positions along the loop word
    pump_syms: Vec<u32>, // symbols of one loop traversal
    entry: usize,        // position the pump starts and ends in
}

/// A readable member of a set: a printable ASCII character if there is one
/// (letters and digits before punctuation), else a space, else the smallest member.
fn pick(set: &CharSet) -> Option<u32> {
    for range in [
        (0x61, 0x7A),
        (0x41, 0x5A),
        (0x30, 0x39),
        (0x21, 0x7E),
        (0x20, 0x20),
    ] {
        let hit = set.intersect(&CharSet::range(range.0, range.1));
        if let Some(c) = hit.smallest() {
            return Some(c);
        }
    }
    set.smallest()
}

fn some_sym(sets: &[&CharSet]) -> Option<u32> {
    let mut cur = sets.first().map(|s| (*s).clone())?;
    for s in &sets[1..] {
        cur = cur.intersect(s);
    }
    pick(&cur)
}

fn reach_path(
    nfa: &Nfa,
    from: usize,
    to: usize,
    via_set: &dyn Fn(usize) -> bool,
) -> Option<Vec<usize>> {
    // BFS over positions from `from` (exclusive) to `to` (inclusive), through allowed states.
    let n = nfa.sets.len();
    let mut prev: Vec<Option<usize>> = vec![None; n + 1];
    let mut seen = vec![false; n + 1];
    let mut q = VecDeque::from([from]);
    seen[from] = true;
    while let Some(u) = q.pop_front() {
        for &v in succ(nfa, u) {
            if !via_set(v) || (seen[v] && !(v == to && v == from)) {
                continue;
            }
            seen[v] = true;
            prev[v] = Some(u);
            if v == to {
                let mut path = vec![v];
                let mut c = u;
                while c != from {
                    path.push(c);
                    c = prev[c].unwrap_or(from);
                }
                path.reverse();
                return Some(path);
            }
            q.push_back(v);
        }
    }
    None
}

fn analyse(nfa: &Nfa) -> Result<Ambiguity, String> {
    let n = nfa.sets.len();
    let init = n;
    let total = n + 1;
    // Reachable positions from init.
    let mut reach = vec![false; total];
    let mut q = VecDeque::from([init]);
    reach[init] = true;
    while let Some(u) = q.pop_front() {
        for &v in succ(nfa, u) {
            if !reach[v] {
                reach[v] = true;
                q.push_back(v);
            }
        }
    }
    // Compatibility of two successor positions (some common symbol).
    let compat: Vec<Vec<bool>> = (0..n)
        .map(|a| {
            (0..n)
                .map(|b| !nfa.sets[a].intersect(&nfa.sets[b]).is_empty())
                .collect()
        })
        .collect();

    // --- exponential: a state q with two distinct paths q -> q over the same word.
    // Product nodes (p, r, diverged); the flag is set once the two paths use different edges.
    let cyc_pos: Vec<usize> = (0..n)
        .filter(|&p| reach[p] && reach_path(nfa, p, p, &|_| true).is_some())
        .collect();
    for &q in &cyc_pos {
        let key = |p: usize, r: usize, f: usize| (p * total + r) * 2 + f;
        let start = key(q, q, 0);
        let goal = key(q, q, 1);
        let mut prev: HashMap<usize, (usize, u32)> = HashMap::new();
        let mut seen = std::collections::HashSet::from([start]);
        let mut queue = VecDeque::from([(q, q, 0usize)]);
        let mut found = false;
        while let Some((p, r, f)) = queue.pop_front() {
            if seen.len() > TRIPLE_CAP {
                return Err("exponential-ambiguity search limit reached".into());
            }
            for (i, &a) in succ(nfa, p).iter().enumerate() {
                for (j, &b) in succ(nfa, r).iter().enumerate() {
                    if a >= n || b >= n || !compat[a][b] {
                        continue;
                    }
                    let f2 = usize::from(f == 1 || p != r || i != j);
                    let Some(sym) = some_sym(&[&nfa.sets[a], &nfa.sets[b]]) else {
                        continue;
                    };
                    let k = key(a, b, f2);
                    if seen.insert(k) {
                        prev.insert(k, (key(p, r, f), sym));
                        if k == goal {
                            found = true;
                            break;
                        }
                        queue.push_back((a, b, f2));
                    }
                }
                if found {
                    break;
                }
            }
            if found {
                break;
            }
        }
        if found {
            let mut syms = Vec::new();
            let mut positions = Vec::new();
            let mut cur = goal;
            while cur != start {
                let (pk, sym) = prev[&cur];
                syms.push(sym);
                let node = cur / 2;
                positions.push(node / total);
                positions.push(node % total);
                cur = pk;
            }
            syms.reverse();
            return Ok(Ambiguity {
                degree: u32::MAX,
                pump: positions,
                pump_syms: syms,
                entry: q,
            });
        }
    }

    // --- polynomial: chains of IDA pairs via the triple product.
    let cyc: Vec<usize> = cyc_pos.clone();
    if cyc.len() < 2 {
        return Ok(Ambiguity {
            degree: 0,
            pump: vec![],
            pump_syms: vec![],
            entry: 0,
        });
    }
    let mut r_edges: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut witness: HashMap<(usize, usize), Vec<u32>> = HashMap::new();
    for &p in &cyc {
        for &q in &cyc {
            if p == q || reach_path(nfa, p, q, &|_| true).is_none() {
                continue;
            }
            if let Some(word) = triple_reach(nfa, p, q, &compat, TRIPLE_CAP)? {
                r_edges.entry(p).or_default().push(q);
                witness.insert((p, q), word);
            }
        }
    }
    if r_edges.is_empty() {
        return Ok(Ambiguity {
            degree: 0,
            pump: vec![],
            pump_syms: vec![],
            entry: 0,
        });
    }
    // Longest chain in the IDA relation.
    fn longest(
        p: usize,
        r: &HashMap<usize, Vec<usize>>,
        memo: &mut HashMap<usize, u32>,
        guard: &mut Vec<usize>,
    ) -> u32 {
        if let Some(&m) = memo.get(&p) {
            return m;
        }
        if guard.contains(&p) {
            return 0;
        }
        guard.push(p);
        let d = r.get(&p).map_or(0, |v| {
            v.iter()
                .map(|&q| 1 + longest(q, r, memo, guard))
                .max()
                .unwrap_or(0)
        });
        guard.pop();
        memo.insert(p, d);
        d
    }
    let mut memo = HashMap::new();
    let mut best_start = 0;
    let mut deg = 0;
    for &p in r_edges.keys() {
        let d = longest(p, &r_edges, &mut memo, &mut Vec::new());
        if d > deg {
            deg = d;
            best_start = p;
        }
    }
    let q = r_edges[&best_start][0];
    let word = witness.remove(&(best_start, q)).unwrap_or_default();
    Ok(Ambiguity {
        degree: deg,
        pump: vec![best_start, q],
        pump_syms: word,
        entry: best_start,
    })
}

/// Is `(p,p,q)` connected to `(p,q,q)` in the triple product? Returns the word.
fn triple_reach(
    nfa: &Nfa,
    p: usize,
    q: usize,
    compat: &[Vec<bool>],
    cap: usize,
) -> Result<Option<Vec<u32>>, String> {
    let n = nfa.sets.len();
    let key = |a: usize, b: usize, c: usize| (a * n + b) * n + c;
    let start = key(p, p, q);
    let goal = key(p, q, q);
    let mut prev: HashMap<usize, (usize, u32)> = HashMap::new();
    let mut seen = std::collections::HashSet::from([start]);
    let mut queue = VecDeque::from([(p, p, q)]);
    while let Some((a, b, c)) = queue.pop_front() {
        for &a2 in &nfa.follow[a] {
            for &b2 in &nfa.follow[b] {
                if !compat[a2][b2] {
                    continue;
                }
                for &c2 in &nfa.follow[c] {
                    if !compat[a2][c2] || !compat[b2][c2] {
                        continue;
                    }
                    let Some(sym) = some_sym(&[&nfa.sets[a2], &nfa.sets[b2], &nfa.sets[c2]]) else {
                        continue;
                    };
                    let k = key(a2, b2, c2);
                    if seen.insert(k) {
                        if seen.len() > cap {
                            return Err("triple-product search limit reached".into());
                        }
                        prev.insert(k, (key(a, b, c), sym));
                        if k == goal {
                            let mut word = vec![];
                            let mut cur = k;
                            while cur != start {
                                let (pk, s) = prev[&cur];
                                word.push(s);
                                cur = pk;
                            }
                            word.reverse();
                            return Ok(Some(word));
                        }
                        queue.push_back((a2, b2, c2));
                    }
                }
            }
        }
    }
    Ok(None)
}

// -------------------------------------------------------------- the pipeline

fn anchored_start(root: &RNode, store: &rexact_core::term::TermStore) -> bool {
    let mut cur = root;
    loop {
        match &cur.kind {
            RKind::Cat(v) => match v.first() {
                Some(x) => cur = x,
                None => return false,
            },
            RKind::Assert(t) => {
                return matches!(
                    store.kind(*t),
                    TermKind::Assert {
                        kind: rexact_core::term::AssertKind::TextStart,
                        ..
                    }
                )
            }
            _ => return false,
        }
    }
}

/// The smallest unbounded (or multiply-repeated) repetition whose span contains `inner`.
fn enclosing_repeat(root: &RNode, inner: (usize, usize)) -> Option<(usize, usize)> {
    fn walk(n: &RNode, inner: (usize, usize), best: &mut Option<(usize, usize)>) {
        let contains = n.span.0 <= inner.0 && inner.1 <= n.span.1;
        if let RKind::Repeat { max, .. } = &n.kind {
            if contains
                && max.map_or(true, |m| m > 1)
                && best.map_or(true, |b| n.span.1 - n.span.0 < b.1 - b.0)
            {
                *best = Some(n.span);
            }
        }
        match &n.kind {
            RKind::Cat(v) | RKind::Alt(v) => v.iter().for_each(|x| walk(x, inner, best)),
            RKind::Repeat { node, .. }
            | RKind::LookAhead { node, .. }
            | RKind::LookBehind { node, .. } => walk(node, inner, best),
            _ => {}
        }
    }
    let mut best = None;
    walk(root, inner, &mut best);
    best
}

/// The outermost unbounded (or multiply-repeated) repetition containing `inner`.
fn outermost_repeat(root: &RNode, inner: (usize, usize)) -> Option<(usize, usize)> {
    fn walk(n: &RNode, inner: (usize, usize), best: &mut Option<(usize, usize)>) {
        let contains = n.span.0 <= inner.0 && inner.1 <= n.span.1;
        if let RKind::Repeat { max, .. } = &n.kind {
            if contains
                && max.map_or(true, |m| m > 1)
                && best.map_or(true, |b| n.span.1 - n.span.0 > b.1 - b.0)
            {
                *best = Some(n.span);
            }
        }
        match &n.kind {
            RKind::Cat(v) | RKind::Alt(v) => v.iter().for_each(|x| walk(x, inner, best)),
            RKind::Repeat { node, .. }
            | RKind::LookAhead { node, .. }
            | RKind::LookBehind { node, .. } => walk(node, inner, best),
            _ => {}
        }
    }
    let mut best = None;
    walk(root, inner, &mut best);
    best
}

/// Shortest continuation that makes the whole input unmatched, from the DFA
/// state reached by `consumed`. `None` when every continuation is accepted.
fn failing_suffix(m: &rexact_core::dfa::MinDfa, consumed: &[u32]) -> Option<Vec<u32>> {
    let mut s = 0usize;
    for &c in consumed {
        let k = m.classes().iter().position(|k| k.contains(c))?;
        s = m.next(s, k);
    }
    let mut prev: HashMap<usize, (usize, u32)> = HashMap::new();
    let mut seen = std::collections::HashSet::from([s]);
    let mut q = VecDeque::from([s]);
    while let Some(u) = q.pop_front() {
        if !m.is_accepting(u) {
            let mut out = vec![];
            let mut cur = u;
            while cur != s {
                let (p, sym) = prev[&cur];
                out.push(sym);
                cur = p;
            }
            out.reverse();
            return Some(out);
        }
        for (k, set) in m.classes().iter().enumerate() {
            let v = m.next(u, k);
            if seen.insert(v) {
                prev.insert(v, (u, pick(set).unwrap_or(0)));
                q.push_back(v);
            }
        }
    }
    None
}

/// R^2 of the least-squares line through `(x, y)`.
fn r_squared(xy: &[(f64, f64)]) -> (f64, f64) {
    let n = xy.len() as f64;
    let (mx, my) = (
        xy.iter().map(|p| p.0).sum::<f64>() / n,
        xy.iter().map(|p| p.1).sum::<f64>() / n,
    );
    let sxx: f64 = xy.iter().map(|p| (p.0 - mx).powi(2)).sum();
    let syy: f64 = xy.iter().map(|p| (p.1 - my).powi(2)).sum();
    let sxy: f64 = xy.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    if sxx == 0.0 || syy == 0.0 {
        return (0.0, 0.0);
    }
    (sxy * sxy / (sxx * syy), sxy / sxx)
}

/// True when ln(steps) is closer to linear in n than in ln(n), and the
/// log-log slope is too steep for a plausible polynomial (> 5).
fn exponential_fits_better(pts: &[(f64, f64)]) -> bool {
    let exp: Vec<(f64, f64)> = pts.iter().map(|p| (p.0, p.1.ln())).collect();
    let pow: Vec<(f64, f64)> = pts.iter().map(|p| (p.0.ln(), p.1.ln())).collect();
    let (r_exp, _) = r_squared(&exp);
    let (r_pow, slope) = r_squared(&pow);
    r_exp > r_pow && slope > 5.0
}

/// Fit a class to measured `(n, steps)` samples.
fn classify_samples(samples: &[(usize, u64)], capped_early: bool) -> Class {
    let pts: Vec<(f64, f64)> = samples
        .iter()
        .filter(|(n, s)| *n > 0 && *s > 0)
        .map(|&(n, s)| (n as f64, s as f64))
        .collect();
    if pts.len() < 3 {
        return if capped_early {
            Class::Exponential
        } else {
            Class::Unknown("too few samples".into())
        };
    }
    // Local exponent between consecutive doublings (steps ~ n^e  =>  e = log2 ratio).
    let exps: Vec<f64> = pts
        .windows(2)
        .map(|w| (w[1].1 / w[0].1).ln() / (w[1].0 / w[0].0).ln())
        .collect();
    let last = *exps.last().unwrap_or(&1.0);
    let rising = exps.windows(2).all(|w| w[1] > w[0] + 0.4);
    if capped_early || (rising && exps.len() >= 2 && last > 3.5) || exponential_fits_better(&pts) {
        return Class::Exponential;
    }
    if last < 1.25 {
        Class::Linear
    } else {
        Class::Polynomial(last.round() as u32)
    }
}

/// Analyse `pattern` under a backtracking-engine model (full or search mode).
pub fn analyze(pattern: &Pattern, opt: &Options) -> Result<RedosReport, RexactError> {
    let mut notes = Vec::new();
    let mut res = resolve(pattern, opt.alphabet, &opt.limits)?;
    let alphabet = res.alphabet;
    let mode = opt.mode;
    let search = mode == Mode::Search && !anchored_start(&res.root, &res.store);
    let prefix = if search {
        Some(alphabet.universe())
    } else {
        None
    };
    let mk = |class: Class, span, attack, samples, notes| RedosReport {
        class,
        mode,
        alphabet,
        span,
        attack,
        samples,
        notes,
    };

    let Some(nfa) = build_nfa(&res.root, prefix) else {
        return Ok(mk(
            Class::Unknown(format!("more than {MAX_POSITIONS} automaton positions")),
            None,
            None,
            vec![],
            notes,
        ));
    };
    if nfa.approximated {
        notes.push("anchors and lookaround are treated as empty for the ambiguity analysis (this can only add paths); results are confirmed by simulation".into());
    }
    let amb = match analyse(&nfa) {
        Ok(a) => a,
        Err(why) => return Ok(mk(Class::Unknown(why), None, None, vec![], notes)),
    };
    if amb.degree == 0 {
        return Ok(mk(Class::Linear, None, None, vec![], notes));
    }

    // Attack synthesis.
    let n = nfa.sets.len();
    let init = n;
    let target = amb.entry;
    let prefix_syms: Vec<u32> = if target == init {
        vec![]
    } else {
        match reach_path(&nfa, init, target, &|_| true) {
            // In search mode position 0 is the virtual leading Σ, not part of the input.
            Some(path) => path
                .iter()
                .filter(|&&p| !(search && p == 0))
                .filter_map(|&p| pick(&nfa.sets[p]))
                .collect(),
            None => vec![],
        }
    };
    // In search mode the scan position is free, so a leading Σ position adds no symbols.
    let pump = if amb.pump_syms.is_empty() {
        pick(&nfa.sets[target.min(n.saturating_sub(1))])
            .into_iter()
            .collect()
    } else {
        amb.pump_syms.clone()
    };

    // Suffix: make the match fail. Uses the pattern's own automaton.
    // Full mode: the whole input must fail to match. Search mode: it is enough that the attempt
    // starting at position 0 fails, i.e. no prefix of the input matches (later starts add cost).
    let dfa = {
        let mut store = rexact_core::term::TermStore::new(alphabet.universe());
        let t = rexact_core::lower_into(&mut store, pattern, alphabet, Mode::Full, &opt.limits)?;
        let t = if mode == Mode::Search {
            let any = store.any_symbol();
            let sigma = store.star(any);
            store.concat(t, sigma)
        } else {
            t
        };
        rexact_core::minimal_of_term(&mut store, t, alphabet, &opt.limits)?
    };
    let mut probe = prefix_syms.clone();
    for _ in 0..3 {
        probe.extend(&pump);
    }
    let Some(suffix) = failing_suffix(&dfa, &probe) else {
        notes.push("no continuation makes the match fail after the repeated part, so backtracking ends at the first match".into());
        return Ok(mk(Class::Linear, None, None, vec![], notes));
    };
    let attack = Attack {
        prefix: prefix_syms,
        pump,
        suffix,
    };

    // Vulnerable span: each pump position widened to its enclosing repetition, then united.
    let mut lo = usize::MAX;
    let mut hi = 0usize;
    for &p in &amb.pump {
        if p < n && nfa.spans[p] != (0, 0) {
            let (a, b) = enclosing_repeat(&res.root, nfa.spans[p]).unwrap_or(nfa.spans[p]);
            lo = lo.min(a);
            hi = hi.max(b);
        }
    }
    let mut span = (lo != usize::MAX && lo <= hi).then_some((lo, hi));
    if amb.degree == u32::MAX {
        // For exponential ambiguity the culprit is the whole nested repetition.
        span = span.map(|sp| outermost_repeat(&res.root, sp).unwrap_or(sp));
    }

    // Confirm by simulation.
    let prog = match compile(&res.root, 200_000) {
        Ok(p) => p,
        Err(c) => {
            return Ok(mk(
                Class::Unknown(format!(
                    "{} while compiling the simulator program",
                    c.code()
                )),
                span,
                Some(attack),
                vec![],
                notes,
            ))
        }
    };
    let sim_mode = if mode == Mode::Search {
        SimMode::Search
    } else {
        SimMode::Full
    };
    let exponential = amb.degree == u32::MAX;
    let ladder: Vec<usize> = if exponential {
        vec![4, 8, 12, 16, 20, 24, 28, 32]
    } else {
        vec![8, 16, 32, 64, 128, 256]
    };
    let mut evaluate = |at: &Attack| -> (Vec<(usize, u64)>, Class) {
        let mut samples = Vec::new();
        let mut capped_early = false;
        for &k in &ladder {
            let r = simulate(&prog, &mut res.store, &at.input(k), sim_mode, SIM_CAP);
            if r.capped {
                capped_early = exponential;
                break; // a capped count is only a lower bound and is not used for fitting
            }
            samples.push((k, r.steps));
        }
        let c = classify_samples(&samples, capped_early);
        (samples, c)
    };
    let (mut samples, measured) = evaluate(&attack);

    // Shortest attack (FR-D05): try single-symbol pumps and an empty prefix first, and keep
    // the first candidate whose simulated class equals the confirmed one.
    let mut attack = attack;
    if !matches!(measured, Class::Linear | Class::Unknown(_)) {
        let mut pumps: Vec<Vec<u32>> = Vec::new();
        for &c in &attack.pump {
            if !pumps.contains(&vec![c]) {
                pumps.push(vec![c]);
            }
        }
        if attack.pump.len() > 1 {
            pumps.push(attack.pump.clone());
        }
        let mut prefixes: Vec<Vec<u32>> = vec![vec![]];
        if !attack.prefix.is_empty() {
            prefixes.push(attack.prefix.clone());
        }
        let mut options: Vec<(Vec<u32>, Vec<u32>)> = pumps
            .iter()
            .flat_map(|pm| prefixes.iter().map(move |pf| (pf.clone(), pm.clone())))
            .collect();
        options.sort_by_key(|(pf, pm)| pf.len() + pm.len());
        for (pf, pm) in options {
            if pf == attack.prefix && pm == attack.pump {
                break;
            }
            let mut probe = pf.clone();
            for _ in 0..3 {
                probe.extend(&pm);
            }
            let Some(suf) = failing_suffix(&dfa, &probe) else {
                continue;
            };
            let cand = Attack {
                prefix: pf,
                pump: pm,
                suffix: suf,
            };
            let (sm, cl) = evaluate(&cand);
            if cl == measured {
                attack = cand;
                samples = sm;
                break;
            }
        }
    }
    let class = match (&measured, amb.degree) {
        (Class::Linear, _) => {
            notes.push("the static analysis found ambiguity, but the simulated backtracking cost stays linear for this attack".into());
            Class::Unknown("static ambiguity not confirmed by the step simulator".into())
        }
        _ => measured,
    };
    notes.push("step counts are predictions for a naive backtracking matcher; real engines apply optimisations, use --verify to measure".into());
    Ok(mk(class, span, Some(attack), samples, notes))
}

/// Predicted steps for the attack at length `n`, capped.
pub fn predict(
    pattern: &Pattern,
    attack: &Attack,
    n: usize,
    opt: &Options,
    cap: u64,
) -> Result<(u64, bool), RexactError> {
    let mut res = resolve(pattern, opt.alphabet, &opt.limits)?;
    let prog = compile(&res.root, 200_000).map_err(RexactError::new)?;
    let sim_mode = if opt.mode == Mode::Search {
        SimMode::Search
    } else {
        SimMode::Full
    };
    let r = simulate(&prog, &mut res.store, &attack.input(n), sim_mode, cap);
    Ok((r.steps, r.capped))
}

/// Fit a growth class to measured `(n, microseconds)` timings. Points under
/// 1 ms are dropped as noise; fewer than three usable points gives `Unknown`.
pub fn fit_times(samples: &[(usize, u64)], timed_out: bool) -> Class {
    let usable: Vec<(usize, u64)> = samples
        .iter()
        .copied()
        .filter(|&(_, us)| us >= 1000)
        .collect();
    // Nothing took long enough to matter: no blow-up was observed over the tested sizes.
    if !timed_out && samples.len() >= 3 && samples.iter().all(|&(_, us)| us < 20_000) {
        return Class::Linear;
    }
    if usable.len() < 3 {
        return if timed_out {
            Class::Unknown("timed out before enough measurable points".into())
        } else {
            Class::Unknown("too fast to measure growth".into())
        };
    }
    classify_samples(&usable, false)
}
