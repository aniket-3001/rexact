//! Tests added after cargo-mutants showed these behaviours were not asserted.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use rexact_analysis::matchdiff::Semantics;
use rexact_analysis::witness;
use rexact_core::{Language, Limits, Mode};
use rexact_syntax::{Dialect, Flags, Pattern};

fn min(p: &str) -> rexact_core::dfa::MinDfa {
    let pat = Pattern::parse(p, Dialect::Ecma, Flags::none()).unwrap();
    Language::compile(&pat, None, Mode::Full, &Limits::default())
        .unwrap()
        .minimal()
        .unwrap()
}

fn text(v: &[Vec<u32>]) -> Vec<String> {
    v.iter()
        .map(|s| s.iter().map(|&c| char::from_u32(c).unwrap()).collect())
        .collect()
}

#[test]
fn semantics_names_and_parsing() {
    assert_eq!(Semantics::parse("first"), Some(Semantics::First));
    assert_eq!(Semantics::parse("leftmost-first"), Some(Semantics::First));
    assert_eq!(Semantics::parse("longest"), Some(Semantics::Longest));
    assert_eq!(
        Semantics::parse("leftmost-longest"),
        Some(Semantics::Longest)
    );
    assert_eq!(Semantics::parse("shortest"), None);
    assert_eq!(Semantics::First.name(), "leftmost-first");
    assert_eq!(Semantics::Longest.name(), "leftmost-longest");
}

#[test]
fn k_shortest_on_finite_and_infinite_languages() {
    let l = Limits::default();
    // Finite: exactly the members, in shortlex order, then no more.
    let m = min("a|ab|b");
    let v = witness::k_shortest(&m, true, 10, &l).unwrap();
    assert_eq!(text(&v), vec!["a", "b", "ab"]);
    // Infinite: as many as asked, shortlex.
    let m = min("a+");
    let v = witness::k_shortest(&m, true, 4, &l).unwrap();
    assert_eq!(text(&v), vec!["a", "aa", "aaa", "aaaa"]);
    // Non-matching strings of an infinite complement.
    let v = witness::k_shortest(&m, false, 3, &l).unwrap();
    assert_eq!(v[0], Vec::<u32>::new());
    assert_eq!(v.len(), 3);
    // A language with a finite loop-free part followed by a cycle through a rejecting state.
    let m = min("ab*c");
    assert_eq!(
        text(&witness::k_shortest(&m, true, 3, &l).unwrap()),
        vec!["ac", "abc", "abbc"]
    );
    // Nothing to enumerate.
    let m = min("[^\\s\\S]");
    assert!(witness::k_shortest(&m, true, 5, &l).unwrap().is_empty());
    assert!(witness::k_shortest(&min("a"), true, 0, &l)
        .unwrap()
        .is_empty());
}

#[test]
fn seeded_random_witnesses_are_reproducible_and_valid() {
    let m = min("[ab]{3}");
    let a = witness::random(&m, true, 3, 6, 42).unwrap();
    let b = witness::random(&m, true, 3, 6, 42).unwrap();
    let c = witness::random(&m, true, 3, 6, 43).unwrap();
    assert_eq!(a, b, "same seed, same strings");
    assert_ne!(a, c, "different seed, different strings");
    assert_eq!(a.len(), 6);
    for s in &a {
        assert_eq!(s.len(), 3);
        assert!(m.accepts(s));
    }
    // Over many draws both symbols and all positions occur: the generator is not stuck.
    let big = witness::random(&m, true, 3, 200, 7).unwrap();
    for pos in 0..3 {
        for ch in ['a', 'b'] {
            assert!(
                big.iter().any(|s| s[pos] == ch as u32),
                "pos {pos} never {ch}"
            );
        }
    }
    // Uniformity (loose): each of the 8 strings appears.
    let mut seen: Vec<String> = text(&big);
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), 8, "{seen:?}");
    // Non-matching random strings are rejected ones.
    for s in witness::random(&m, false, 2, 10, 5).unwrap() {
        assert!(!m.accepts(&s));
    }
    // A length with no members yields nothing.
    assert!(witness::random(&m, true, 5, 3, 1).unwrap().is_empty());
}

#[test]
fn near_misses_are_rejected_one_edit_from_a_match() {
    let m = min("abc");
    let v = witness::near_miss(&m, 5, true, &Limits::default()).unwrap();
    assert!(!v.is_empty());
    for x in &v {
        assert!(!m.accepts(&x.input), "{:?}", x.input);
        // Within one edit of "abc": length 2, 3 or 4.
        assert!((2..=4).contains(&x.input.len()), "{:?}", x.input);
    }
    // Enough distinct ones when asked for many.
    let many = witness::near_miss(&m, 20, true, &Limits::default()).unwrap();
    assert!(many.len() > v.len() || many.len() >= 5);
}
