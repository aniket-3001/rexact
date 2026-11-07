//! Differential fuzzing (NFR-C03, RULE-13): random pattern pairs, every verdict checked against the
//! real engine. Equivalent pairs must agree with Node on all strings up to length 6 over {a, b, c};
//! a counterexample must be accepted by exactly the side Rexact says. Seeded and reproducible:
//! `REXACT_FUZZ_SEED=<n> REXACT_FUZZ_PAIRS=<n>` (CI runs a larger, daily-seeded batch).

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use rexact_analysis::{equiv, EquivOutcome, Options};
use rexact_engines::{match_many, Batch, Engine};
use rexact_syntax::{Dialect, Flags, Pattern};
use std::time::Duration;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// A random pattern over {a, b, c} using concatenation, alternation, groups, classes and repeats.
fn gen(r: &mut Rng, depth: u32) -> String {
    let atom = |r: &mut Rng, depth: u32| -> String {
        match r.below(if depth == 0 { 4 } else { 7 }) {
            0 => "a".into(),
            1 => "b".into(),
            2 => "c".into(),
            3 => ["[ab]", "[bc]", "[^a]", ".", "[a-c]"][r.below(5) as usize].into(),
            4 | 5 => format!("({})", gen(r, depth - 1)),
            _ => format!("(?:{})", gen(r, depth - 1)),
        }
    };
    let n = 1 + r.below(3);
    let mut alts = Vec::new();
    for _ in 0..(1 + r.below(2)) {
        let mut cat = String::new();
        for _ in 0..n {
            cat.push_str(&atom(r, depth));
            match r.below(8) {
                0 => cat.push('*'),
                1 => cat.push('+'),
                2 => cat.push('?'),
                3 => cat.push_str("{1,2}"),
                _ => {}
            }
        }
        alts.push(cat);
    }
    alts.join("|")
}

fn strings() -> Vec<Vec<u32>> {
    let mut all: Vec<Vec<u32>> = vec![vec![]];
    let mut layer: Vec<Vec<u32>> = vec![vec![]];
    for _ in 0..6 {
        let mut next = Vec::new();
        for s in &layer {
            for c in ['a', 'b', 'c'] {
                let mut t = s.clone();
                t.push(c as u32);
                next.push(t);
            }
        }
        all.extend(next.iter().cloned());
        layer = next;
    }
    all
}

#[test]
fn random_pairs_agree_with_node() {
    std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(body)
        .unwrap()
        .join()
        .unwrap();
}

fn body() {
    let required = std::env::var_os("REXACT_REQUIRE_ENGINES").is_some();
    if rexact_engines::version(Engine::Node).is_none() {
        assert!(!required, "node required");
        eprintln!("skipped: node not installed");
        return;
    }
    let seed: u64 = std::env::var("REXACT_FUZZ_SEED")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(20260101);
    let pairs: usize = std::env::var("REXACT_FUZZ_PAIRS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(60);
    let mut rng = Rng(seed | 1);
    let strs = strings();
    let o = Options::default();
    let (mut eq, mut ne, mut unknown) = (0, 0, 0);
    for i in 0..pairs {
        let a = gen(&mut rng, 2);
        // Half the time B is a small mutation of A, so equivalent pairs actually occur.
        let b = if rng.below(2) == 0 {
            format!("(?:{a})")
        } else if rng.below(2) == 0 {
            format!("{a}|{a}")
        } else {
            gen(&mut rng, 2)
        };
        let (pa, pb) = match (
            Pattern::parse(&a, Dialect::Ecma, Flags::none()),
            Pattern::parse(&b, Dialect::Ecma, Flags::none()),
        ) {
            (Ok(x), Ok(y)) => (x, y),
            _ => continue,
        };
        let r = equiv(&pa, &pb, &o).unwrap();
        let ctx = format!("pair {i} (seed {seed}): {a:?} vs {b:?}");
        let timeout = Duration::from_secs(30);
        let run = |p: &str, inputs: &[Vec<u32>]| match match_many(
            Engine::Node,
            p,
            "",
            inputs,
            false,
            timeout,
        )
        .unwrap()
        {
            Batch::Done { matched, .. } => matched,
            other => panic!("{ctx}: node gave {other:?}"),
        };
        match r.outcome {
            EquivOutcome::Equivalent(_) => {
                eq += 1;
                assert_eq!(
                    run(&a, &strs),
                    run(&b, &strs),
                    "{ctx}: Rexact says equivalent, Node disagrees"
                );
            }
            EquivOutcome::NotEquivalent {
                witness,
                accepted_by,
            } => {
                ne += 1;
                let w = [witness.symbols.clone()];
                let (ma, mb) = (run(&a, &w)[0], run(&b, &w)[0]);
                assert!(
                    ma != mb,
                    "{ctx}: counterexample {:?} is not distinguishing in Node",
                    witness.escaped()
                );
                assert_eq!(
                    ma,
                    accepted_by == rexact_analysis::Side::A,
                    "{ctx}: wrong side for {:?}",
                    witness.escaped()
                );
            }
            EquivOutcome::Unknown(_) => unknown += 1,
        }
    }
    eprintln!("diff-fuzz seed {seed}: {eq} equivalent, {ne} not equivalent, {unknown} unknown");
    assert!(
        eq + ne >= pairs / 2,
        "too few decided pairs: {eq}+{ne} of {pairs}"
    );
    assert!(
        eq > 0 && ne > 0,
        "generator should produce both outcomes (eq {eq}, ne {ne})"
    );
}
