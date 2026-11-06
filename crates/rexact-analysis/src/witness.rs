//! Witness generation on the minimal automaton (FR-C04): shortest, the k
//! shortest in shortlex order, seeded uniform random strings of a given
//! length, shortest non-matching strings, and one-edit-away strings.
//!
//! Contract: all strings are over the alphabet of the automaton; "shortlex"
//! is length first, then code point order. Counting uses checked `u128`
//! arithmetic; if a count would overflow, the call fails with `RX-L007`
//! instead of returning a biased sample (RULE-05).

use rexact_core::dfa::MinDfa;
use rexact_core::limits::Limits;
use rexact_syntax::error::ErrorCode;
use std::collections::VecDeque;

/// Largest counting table (states x lengths) built for enumeration.
const MAX_TABLE: usize = 8_000_000;

#[derive(Clone, Copy)]
struct Seg {
    lo: u32,
    hi: u32,
    class: usize,
}

/// Maximal runs of code points that share a class, in ascending order.
fn segments(m: &MinDfa) -> Vec<Seg> {
    let mut v: Vec<Seg> = Vec::new();
    for (class, set) in m.classes().iter().enumerate() {
        for &(lo, hi) in set.ranges() {
            v.push(Seg { lo, hi, class });
        }
    }
    v.sort_by_key(|s| s.lo);
    v
}

fn is_target(m: &MinDfa, s: usize, accepting: bool) -> bool {
    m.is_accepting(s) == accepting
}

/// Shortlex-smallest string that is accepted (`accepting = true`) or rejected
/// (`false`), or `None` when there is none.
pub fn shortest(m: &MinDfa, accepting: bool) -> Option<Vec<u32>> {
    let n = m.num_states();
    let mut parent: Vec<Option<(usize, u32)>> = vec![None; n];
    let mut seen = vec![false; n];
    let mut queue = VecDeque::from([0usize]);
    seen[0] = true;
    while let Some(s) = queue.pop_front() {
        if is_target(m, s, accepting) {
            let mut out = Vec::new();
            let mut cur = s;
            while let Some((p, c)) = parent[cur] {
                out.push(c);
                cur = p;
            }
            out.reverse();
            return Some(out);
        }
        for (class, set) in m.classes().iter().enumerate() {
            let t = m.next(s, class);
            if !seen[t] {
                seen[t] = true;
                parent[t] = Some((s, set.smallest().unwrap_or(0)));
                queue.push_back(t);
            }
        }
    }
    None
}

/// States from which a target state is reachable.
fn live(m: &MinDfa, accepting: bool) -> Vec<bool> {
    let n = m.num_states();
    let mut preds: Vec<Vec<usize>> = vec![Vec::new(); n];
    for s in 0..n {
        for c in 0..m.num_classes() {
            preds[m.next(s, c)].push(s);
        }
    }
    let mut live = vec![false; n];
    let mut stack: Vec<usize> = (0..n).filter(|&s| is_target(m, s, accepting)).collect();
    for &s in &stack {
        live[s] = true;
    }
    while let Some(t) = stack.pop() {
        for &p in &preds[t] {
            if !live[p] {
                live[p] = true;
                stack.push(p);
            }
        }
    }
    live
}

/// Does the set of target strings contain infinitely many strings? True when
/// a cycle lies on a path from the start to a target state.
fn infinite(m: &MinDfa, accepting: bool) -> bool {
    let n = m.num_states();
    let live = live(m, accepting);
    if !live[0] {
        return false;
    }
    // Iterative DFS with colours over reachable live states.
    let mut colour = vec![0u8; n]; // 0 new, 1 on stack, 2 done
    let mut stack: Vec<(usize, usize)> = vec![(0, 0)];
    colour[0] = 1;
    while let Some(&mut (s, ref mut i)) = stack.last_mut() {
        if *i == m.num_classes() {
            colour[s] = 2;
            stack.pop();
            continue;
        }
        let t = m.next(s, *i);
        *i += 1;
        if !live[t] {
            continue;
        }
        match colour[t] {
            1 => return true,
            0 => {
                colour[t] = 1;
                stack.push((t, 0));
            }
            _ => {}
        }
    }
    false
}

/// `counts[r][s]`: number of strings of length `r` from `s` ending in a
/// target state. Fails with `RX-L007` on overflow or an oversized table.
fn extend_counts(
    m: &MinDfa,
    accepting: bool,
    counts: &mut Vec<Vec<u128>>,
    upto: usize,
) -> Result<(), ErrorCode> {
    let n = m.num_states();
    if counts.is_empty() {
        counts.push(
            (0..n)
                .map(|s| u128::from(is_target(m, s, accepting)))
                .collect(),
        );
    }
    let sizes: Vec<u128> = m.classes().iter().map(|c| u128::from(c.count())).collect();
    while counts.len() <= upto {
        if (counts.len() + 1).saturating_mul(n) > MAX_TABLE {
            return Err(ErrorCode::L007);
        }
        let prev = &counts[counts.len() - 1];
        let mut row = vec![0u128; n];
        for (s, slot) in row.iter_mut().enumerate() {
            let mut total: u128 = 0;
            for (c, &size) in sizes.iter().enumerate() {
                let add = size
                    .checked_mul(prev[m.next(s, c)])
                    .ok_or(ErrorCode::L007)?;
                total = total.checked_add(add).ok_or(ErrorCode::L007)?;
            }
            *slot = total;
        }
        counts.push(row);
    }
    Ok(())
}

/// The `k` shortest target strings in shortlex order.
pub fn k_shortest(
    m: &MinDfa,
    accepting: bool,
    k: usize,
    limits: &Limits,
) -> Result<Vec<Vec<u32>>, ErrorCode> {
    let mut out: Vec<Vec<u32>> = Vec::new();
    if k == 0 || !live(m, accepting)[0] {
        return Ok(out);
    }
    let segs = segments(m);
    let max_len = if infinite(m, accepting) {
        usize::MAX
    } else {
        m.num_states()
    };
    let mut counts: Vec<Vec<u128>> = Vec::new();
    let mut len = 0usize;
    while len <= max_len && out.len() < k {
        extend_counts(m, accepting, &mut counts, len)?;
        if counts[len][0] > 0 {
            enumerate_len(m, &segs, &counts, len, k, &mut out, limits)?;
        }
        len += 1;
    }
    Ok(out)
}

/// Depth-first enumeration of all target strings of one length, in order.
fn enumerate_len(
    m: &MinDfa,
    segs: &[Seg],
    counts: &[Vec<u128>],
    len: usize,
    k: usize,
    out: &mut Vec<Vec<u32>>,
    limits: &Limits,
) -> Result<(), ErrorCode> {
    struct Frame {
        state: usize,
        seg: usize,
        offset: u32,
    }
    let mut prefix: Vec<u32> = Vec::with_capacity(len);
    let mut stack = vec![Frame {
        state: 0,
        seg: 0,
        offset: 0,
    }];
    let started = rexact_core::limits::Clock::now();
    while !stack.is_empty() {
        if started.elapsed() > limits.time {
            return Err(ErrorCode::L002);
        }
        let depth = stack.len() - 1;
        let rem = len - depth;
        if rem == 0 {
            out.push(prefix.clone());
            if out.len() >= k {
                return Ok(());
            }
            stack.pop();
            prefix.pop();
            continue;
        }
        let Some(f) = stack.last_mut() else { break };
        // Advance to the next viable character of this frame.
        let mut next: Option<(u32, usize)> = None;
        while f.seg < segs.len() {
            let sg = segs[f.seg];
            let ns = m.next(f.state, sg.class);
            if counts[rem - 1][ns] == 0 || sg.lo + f.offset > sg.hi {
                f.seg += 1;
                f.offset = 0;
                continue;
            }
            next = Some((sg.lo + f.offset, ns));
            f.offset += 1;
            break;
        }
        match next {
            Some((c, ns)) => {
                prefix.push(c);
                stack.push(Frame {
                    state: ns,
                    seg: 0,
                    offset: 0,
                });
            }
            None => {
                stack.pop();
                prefix.pop();
            }
        }
    }
    Ok(())
}

/// SplitMix64: tiny, fixed, platform-independent (RULE-09).
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// Uniform in `0..total` by rejection sampling.
    fn below(&mut self, total: u128) -> u128 {
        let zone = u128::MAX - (u128::MAX % total);
        loop {
            let r = (u128::from(self.next()) << 64) | u128::from(self.next());
            if r < zone {
                return r % total;
            }
        }
    }
}

/// `count` strings of exactly `len` symbols drawn uniformly from the target
/// strings of that length. Same seed, same output.
pub fn random(
    m: &MinDfa,
    accepting: bool,
    len: usize,
    count: usize,
    seed: u64,
) -> Result<Vec<Vec<u32>>, ErrorCode> {
    let mut counts: Vec<Vec<u128>> = Vec::new();
    extend_counts(m, accepting, &mut counts, len)?;
    if counts[len][0] == 0 {
        return Ok(Vec::new());
    }
    let segs = segments(m);
    let mut rng = Rng(seed);
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let mut r = rng.below(counts[len][0]);
        let (mut s, mut s_str) = (0usize, Vec::with_capacity(len));
        for rem in (1..=len).rev() {
            let mut chosen = None;
            for sg in &segs {
                let ns = m.next(s, sg.class);
                let below = counts[rem - 1][ns];
                if below == 0 {
                    continue;
                }
                let weight = u128::from(sg.hi - sg.lo + 1) * below;
                if r < weight {
                    let idx = r / below;
                    r %= below;
                    chosen = Some((sg.lo + idx as u32, ns));
                    break;
                }
                r -= weight;
            }
            let (c, ns) = chosen.ok_or(ErrorCode::X001)?;
            s_str.push(c);
            s = ns;
        }
        out.push(s_str);
    }
    Ok(out)
}

/// A pair of strings one edit apart where exactly one of them matches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NearMiss {
    /// The string to show.
    pub input: Vec<u32>,
    /// Its one-edit neighbour of the opposite status.
    pub base: Vec<u32>,
    /// True when `base` matches (so `input` is a rejected near miss); false
    /// when `input` matches and `base` is the rejected neighbour.
    pub base_matches: bool,
}

/// Up to `n` near misses, derived from the shortest matching strings by one
/// insertion, deletion or substitution. With `rejected_inputs` the shown
/// string is the rejected one (a non-match one edit from a match); otherwise
/// the shown string is the match whose edit makes it fail.
pub fn near_miss(
    m: &MinDfa,
    n: usize,
    rejected_inputs: bool,
    limits: &Limits,
) -> Result<Vec<NearMiss>, ErrorCode> {
    let reps: Vec<u32> = m.classes().iter().filter_map(|c| c.smallest()).collect();
    let matches = k_shortest(m, true, 64, limits)?;
    let mut out: Vec<NearMiss> = Vec::new();
    let mut seen: Vec<Vec<u32>> = Vec::new();
    for good in matches {
        let mut cands: Vec<Vec<u32>> = Vec::new();
        for i in 0..=good.len() {
            for &c in &reps {
                let mut ins = good.clone();
                ins.insert(i, c);
                cands.push(ins);
            }
            if i < good.len() {
                let mut del = good.clone();
                del.remove(i);
                cands.push(del);
                for &c in &reps {
                    let mut sub = good.clone();
                    sub[i] = c;
                    cands.push(sub);
                }
            }
        }
        for bad in cands {
            if bad == good || m.accepts(&bad) {
                continue;
            }
            let (input, base) = if rejected_inputs {
                (bad.clone(), good.clone())
            } else {
                (good.clone(), bad.clone())
            };
            if seen.contains(&input) {
                continue;
            }
            seen.push(input.clone());
            out.push(NearMiss {
                input,
                base,
                base_matches: rejected_inputs,
            });
            if out.len() >= n {
                return Ok(out);
            }
        }
    }
    Ok(out)
}
