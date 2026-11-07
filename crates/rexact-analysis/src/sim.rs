//! Step-counting backtracking matcher (FR-B09, FR-D06).
//!
//! Models the control flow of ECMAScript / Python / PCRE2 style engines:
//! alternatives are tried left to right, greedy repetition prefers more
//! iterations, lazy prefers fewer, and failure backtracks to the most recent
//! choice. Every executed instruction counts as one step.
//!
//! Contract: the *result* (matched span) follows leftmost-first semantics and
//! is validated against real engines; the *step count* is a prediction for a
//! naive backtracker — real engines apply optimisations (literal prefix
//! scans, auto-possessification, memoisation in some versions) that can make
//! them faster or slower, so counts are always labelled as predicted (RULE-06).
//!
//! Invariants: counted repetition is expanded (bounded by the repeat limit);
//! an iteration of a loop that consumed nothing fails (ECMAScript rule), so
//! loops over nullable bodies terminate. Recursion depth is proportional to the
//! length of one path, so callers run it on a large stack ([`simulate`] does).

use rexact_core::charset::CharSet;
use rexact_core::resolved::{RKind, RNode};
use rexact_core::term::{TermId, TermStore, NO_CTX};
use rexact_syntax::error::ErrorCode;

/// Matching mode for the simulation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimMode {
    /// The whole input must match.
    Full,
    /// The pattern may match anywhere; start positions are tried left to right.
    Search,
}

#[derive(Debug, Clone)]
enum Ins {
    Set(CharSet),
    Split(usize, usize),
    Jmp(usize),
    Assert(TermId),
    /// Remember the position in a loop register.
    Mark(usize),
    /// Fail if no input was consumed since the matching `Mark`.
    NonEmpty(usize),
    Look {
        neg: bool,
        behind: bool,
        prog: usize,
    },
    Match,
}

/// A compiled program with its sub-programs for lookaround.
pub struct Program {
    main: Vec<Ins>,
    subs: Vec<Vec<Ins>>,
    regs: usize,
}

/// Result of a simulation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimResult {
    /// Matched span (start, end) in symbols, if any.
    pub matched: Option<(usize, usize)>,
    /// Instructions executed.
    pub steps: u64,
    /// True when the step budget stopped the run (then `matched` is `None` and unreliable).
    pub capped: bool,
}

fn nullable_node(n: &RNode) -> bool {
    match &n.kind {
        RKind::Empty | RKind::Assert(_) | RKind::LookAhead { .. } | RKind::LookBehind { .. } => {
            true
        }
        RKind::Set(_) => false,
        RKind::Cat(v) => v.iter().all(nullable_node),
        RKind::Alt(v) => v.iter().any(nullable_node),
        RKind::Repeat { node, min, .. } => *min == 0 || nullable_node(node),
    }
}

struct Compiler {
    subs: Vec<Vec<Ins>>,
    regs: usize,
    budget: usize,
}

impl Compiler {
    fn emit(&mut self, out: &mut Vec<Ins>, i: Ins) -> Result<usize, ErrorCode> {
        if out.len() >= self.budget {
            return Err(ErrorCode::L004);
        }
        out.push(i);
        Ok(out.len() - 1)
    }

    fn compile(&mut self, n: &RNode, out: &mut Vec<Ins>) -> Result<(), ErrorCode> {
        match &n.kind {
            RKind::Empty => {}
            RKind::Set(s) => {
                self.emit(out, Ins::Set(s.clone()))?;
            }
            RKind::Cat(v) => {
                for x in v {
                    self.compile(x, out)?;
                }
            }
            RKind::Alt(v) => {
                let mut jumps = Vec::new();
                for (i, x) in v.iter().enumerate() {
                    if i + 1 < v.len() {
                        let split = self.emit(out, Ins::Split(0, 0))?;
                        self.compile(x, out)?;
                        jumps.push(self.emit(out, Ins::Jmp(0))?);
                        let next = out.len();
                        out[split] = Ins::Split(split + 1, next);
                    } else {
                        self.compile(x, out)?;
                    }
                }
                let end = out.len();
                for j in jumps {
                    out[j] = Ins::Jmp(end);
                }
            }
            RKind::Repeat {
                node,
                min,
                max,
                greedy,
            } => {
                for _ in 0..*min {
                    self.compile(node, out)?;
                }
                match max {
                    None => self.star(node, *greedy, out)?,
                    Some(m) => {
                        // (x (x (...)?)?)? : each optional copy nests inside the previous.
                        let mut splits = Vec::new();
                        for _ in 0..(m - min) {
                            let split = self.emit(out, Ins::Split(0, 0))?;
                            splits.push(split);
                            self.compile(node, out)?;
                        }
                        let end = out.len();
                        for s in splits {
                            out[s] = if *greedy {
                                Ins::Split(s + 1, end)
                            } else {
                                Ins::Split(end, s + 1)
                            };
                        }
                    }
                }
            }
            RKind::Assert(t) => {
                self.emit(out, Ins::Assert(*t))?;
            }
            RKind::LookAhead { neg, node } | RKind::LookBehind { neg, node } => {
                let behind = matches!(n.kind, RKind::LookBehind { .. });
                let mut sub = Vec::new();
                self.compile(node, &mut sub)?;
                sub.push(Ins::Match);
                self.subs.push(sub);
                let prog = self.subs.len() - 1;
                self.emit(
                    out,
                    Ins::Look {
                        neg: *neg,
                        behind,
                        prog,
                    },
                )?;
            }
        }
        Ok(())
    }

    fn star(&mut self, node: &RNode, greedy: bool, out: &mut Vec<Ins>) -> Result<(), ErrorCode> {
        let nullable = nullable_node(node);
        let head = self.emit(out, Ins::Split(0, 0))?;
        let reg = if nullable {
            let r = self.regs;
            self.regs += 1;
            self.emit(out, Ins::Mark(r))?;
            Some(r)
        } else {
            None
        };
        self.compile(node, out)?;
        if let Some(r) = reg {
            self.emit(out, Ins::NonEmpty(r))?;
        }
        self.emit(out, Ins::Jmp(head))?;
        let end = out.len();
        out[head] = if greedy {
            Ins::Split(head + 1, end)
        } else {
            Ins::Split(end, head + 1)
        };
        Ok(())
    }
}

/// Compile a resolved pattern. `max_instructions` bounds the expansion.
pub fn compile(root: &RNode, max_instructions: usize) -> Result<Program, ErrorCode> {
    let mut c = Compiler {
        subs: Vec::new(),
        regs: 0,
        budget: max_instructions,
    };
    let mut main = Vec::new();
    c.compile(root, &mut main)?;
    main.push(Ins::Match);
    Ok(Program {
        main,
        subs: c.subs,
        regs: c.regs,
    })
}

struct Machine<'a> {
    prog: &'a Program,
    store: &'a TermStore,
    input: &'a [u32],
    ctxs: &'a [u32],
    steps: u64,
    limit: u64,
    capped: bool,
    /// Leftmost-longest: keep backtracking at the top-level match and remember the furthest end.
    longest: bool,
    best: Option<usize>,
}

impl Machine<'_> {
    /// Run `code` from `pc` at `pos`. `want_end`: the match must end exactly there.
    fn run(
        &mut self,
        code: &[Ins],
        mut pc: usize,
        mut pos: usize,
        regs: &mut Vec<usize>,
        want_end: Option<usize>,
        full: bool,
    ) -> Option<usize> {
        loop {
            if self.steps >= self.limit {
                self.capped = true;
                return None;
            }
            self.steps += 1;
            match &code[pc] {
                Ins::Set(s) => {
                    if pos < self.input.len() && s.contains(self.input[pos]) {
                        pos += 1;
                        pc += 1;
                    } else {
                        return None;
                    }
                }
                Ins::Jmp(t) => pc = *t,
                Ins::Split(a, b) => {
                    let saved = regs.clone();
                    if let Some(e) = self.run(code, *a, pos, regs, want_end, full) {
                        return Some(e);
                    }
                    if self.capped {
                        return None;
                    }
                    *regs = saved;
                    pc = *b;
                }
                Ins::Mark(r) => {
                    regs[*r] = pos;
                    pc += 1;
                }
                Ins::NonEmpty(r) => {
                    if regs[*r] == pos {
                        return None;
                    }
                    pc += 1;
                }
                Ins::Assert(t) => {
                    let ctx = self.ctxs.get(pos).copied().unwrap_or(NO_CTX);
                    let next = self.input.get(pos).copied();
                    if self.store.nullable_in(*t, self.store.ctx(ctx), next) {
                        pc += 1;
                    } else {
                        return None;
                    }
                }
                Ins::Look { neg, behind, prog } => {
                    let sub = &self.prog.subs[*prog];
                    let mut found = false;
                    if *behind {
                        for start in (0..=pos).rev() {
                            let mut r = vec![0; self.prog.regs];
                            if self.run(sub, 0, start, &mut r, Some(pos), false).is_some() {
                                found = true;
                                break;
                            }
                            if self.capped {
                                return None;
                            }
                        }
                    } else {
                        let mut r = vec![0; self.prog.regs];
                        found = self.run(sub, 0, pos, &mut r, None, false).is_some();
                    }
                    if self.capped {
                        return None;
                    }
                    if found == *neg {
                        return None;
                    }
                    pc += 1;
                }
                Ins::Match => {
                    let ok = match want_end {
                        Some(e) => pos == e,
                        None => !full || pos == self.input.len(),
                    };
                    if ok
                        && self.longest
                        && want_end.is_none()
                        && std::ptr::eq(code, &self.prog.main[..])
                    {
                        self.best = Some(self.best.map_or(pos, |b| b.max(pos)));
                        return None;
                    }
                    return if ok { Some(pos) } else { None };
                }
            }
        }
    }
}

/// Simulate matching `input` with at most `step_limit` steps.
pub fn simulate_on_stack(
    prog: &Program,
    store: &TermStore,
    ctxs: &[u32],
    input: &[u32],
    mode: SimMode,
    step_limit: u64,
) -> SimResult {
    simulate_with(prog, store, ctxs, input, mode, step_limit, false)
}

/// Like [`simulate_on_stack`], optionally with leftmost-*longest* semantics (POSIX style):
/// the leftmost start that matches at all, with the longest end reachable from it.
pub fn simulate_with(
    prog: &Program,
    store: &TermStore,
    ctxs: &[u32],
    input: &[u32],
    mode: SimMode,
    step_limit: u64,
    longest: bool,
) -> SimResult {
    let mut m = Machine {
        prog,
        store,
        input,
        ctxs,
        steps: 0,
        limit: step_limit,
        capped: false,
        longest,
        best: None,
    };
    let starts: Box<dyn Iterator<Item = usize>> = match mode {
        SimMode::Full => Box::new(0..=0),
        SimMode::Search => Box::new(0..=input.len()),
    };
    for start in starts {
        let mut regs = vec![0; prog.regs];
        let first = m.run(&prog.main, 0, start, &mut regs, None, mode == SimMode::Full);
        if m.capped {
            return SimResult {
                matched: None,
                steps: m.steps,
                capped: true,
            };
        }
        if let Some(end) = first.or(m.best.take()) {
            return SimResult {
                matched: Some((start, end)),
                steps: m.steps,
                capped: false,
            };
        }
        if m.capped {
            return SimResult {
                matched: None,
                steps: m.steps,
                capped: true,
            };
        }
    }
    SimResult {
        matched: None,
        steps: m.steps,
        capped: false,
    }
}

/// Precompute the zero-width context before every position of `input`.
pub fn contexts(store: &mut TermStore, input: &[u32]) -> Vec<u32> {
    let mut out = Vec::with_capacity(input.len() + 1);
    let mut c = store.ctx_start();
    out.push(c);
    for &s in input {
        c = store.advance_ctx(c, s);
        out.push(c);
    }
    out
}

/// Simulate on a thread with a large stack, so deep backtracking cannot overflow.
#[cfg(target_arch = "wasm32")]
pub fn simulate(
    prog: &Program,
    store: &mut TermStore,
    input: &[u32],
    mode: SimMode,
    step_limit: u64,
) -> SimResult {
    let ctxs = contexts(store, input);
    simulate_on_stack(prog, store, &ctxs, input, mode, step_limit)
}

/// Simulate on a thread with a large stack, so deep backtracking cannot overflow.
#[cfg(not(target_arch = "wasm32"))]
pub fn simulate(
    prog: &Program,
    store: &mut TermStore,
    input: &[u32],
    mode: SimMode,
    step_limit: u64,
) -> SimResult {
    let ctxs = contexts(store, input);
    let store: &TermStore = store;
    std::thread::scope(|sc| {
        std::thread::Builder::new()
            .stack_size(512 * 1024 * 1024)
            .spawn_scoped(sc, || {
                simulate_on_stack(prog, store, &ctxs, input, mode, step_limit)
            })
            .map(|h| h.join())
            .map_err(|_| ())
            .and_then(|r| r.map_err(|_| ()))
            .unwrap_or(SimResult {
                matched: None,
                steps: step_limit,
                capped: true,
            })
    })
}
