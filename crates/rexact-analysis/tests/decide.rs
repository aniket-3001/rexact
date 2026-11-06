//! Decision procedures, evidence and witnesses (layers L1, L2, L5).
//! Expected values are hand-derived or come from the mathematical definition
//! of the operators (RULE-13).

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::needless_range_loop
)]

use rexact_analysis::witness::{k_shortest, near_miss, random, shortest};
use rexact_analysis::{
    compare, disjoint, empty, equiv, equiv_terms, subset, universal, verify_outcome, Decision,
    EquivOutcome, Options, Relation, Side,
};
use rexact_core::charset::CharSet;
use rexact_core::term::{TermId, TermStore};
use rexact_core::{Alphabet, Language, Limits, Mode};
use rexact_syntax::{Dialect, Flags, Pattern};

fn pat(d: Dialect, flags: &str, p: &str) -> Pattern {
    Pattern::parse(p, d, Flags::from_letters(d, flags).unwrap().0).unwrap()
}
fn es(p: &str) -> Pattern {
    pat(Dialect::Ecma, "", p)
}
fn opts() -> Options {
    Options::default()
}
fn text(w: &rexact_analysis::Witness) -> String {
    w.symbols
        .iter()
        .map(|&c| char::from_u32(c).unwrap())
        .collect()
}

// ------------------------------------------------------------ AC-01 .. AC-09

#[test]
fn ac01_classic_equivalence_has_a_checkable_certificate() {
    let r = equiv(&es("(a|b)*"), &es("(a*b*)*"), &opts()).unwrap();
    let EquivOutcome::Equivalent(cert) = r.outcome else {
        panic!("expected EQUIVALENT")
    };
    let info = rexact_check::check_certificate(&cert.json).unwrap();
    assert_eq!(info.pairs, cert.pairs);
    assert_eq!(info.alphabet, "utf16");
}

#[test]
fn ac02_shortest_counterexample_is_abbc_accepted_by_the_first_only() {
    let r = equiv(&es("(ab|a)(c|bc)"), &es("a(bc|c)"), &opts()).unwrap();
    let EquivOutcome::NotEquivalent {
        witness,
        accepted_by,
    } = r.outcome
    else {
        panic!("expected NOT EQUIVALENT")
    };
    assert_eq!(text(&witness), "abbc");
    assert_eq!(accepted_by, Side::A);
    assert_eq!(witness.escaped(), "\"abbc\"");
    assert_eq!(witness.code_points(), "U+0061 U+0062 U+0062 U+0063");
}

#[test]
fn ac03_ac04_more_equivalences() {
    for (a, b) in [
        ("(a+)+", "a+"),
        ("[ab]{2,3}", "[ab][ab][ab]?"),
        ("a|b|c", "[a-c]"),
        ("(ab)*a", "a(ba)*"),
    ] {
        let r = equiv(&es(a), &es(b), &opts()).unwrap();
        assert!(
            matches!(r.outcome, EquivOutcome::Equivalent(_)),
            "{a} vs {b}"
        );
    }
}

#[test]
fn ac05_compare_a_star_and_a_plus() {
    let c = compare(&es("a*"), &es("a+"), &opts()).unwrap();
    assert_eq!(c.relation, Relation::BSubsetOfA);
    assert!(matches!(&c.a_only, Decision::Fails(w) if w.is_empty())); // the empty string
    assert!(matches!(c.b_only, Decision::Holds(_)));
    assert!(matches!(&c.both, Decision::Fails(w) if text(w) == "a"));
}

#[test]
fn compare_covers_every_relation() {
    let rel = |a: &str, b: &str| compare(&es(a), &es(b), &opts()).unwrap().relation;
    assert_eq!(rel("a|b", "b|a"), Relation::Equal);
    assert_eq!(rel("a", "a|b"), Relation::ASubsetOfB);
    assert_eq!(rel("a|b", "a"), Relation::BSubsetOfA);
    assert_eq!(rel("a|b", "b|c"), Relation::Overlapping);
    assert_eq!(rel("a", "b"), Relation::Disjoint);
    assert_eq!(rel("[]", "[]"), Relation::Equal); // two empty languages
}

#[test]
fn ac08_state_limit_gives_unknown_not_a_guess() {
    let o = Options {
        limits: Limits {
            states: 10,
            ..Limits::default()
        },
        ..opts()
    };
    let r = equiv(&es("(a|b)*a[ab]{8}"), &es("(a*b*)*a[ab]{8}"), &o).unwrap();
    // The two patterns are equal as languages; with a tiny state budget the
    // answer must be UNKNOWN (RX-L001), never EQUIVALENT.
    assert_eq!(
        r.outcome,
        EquivOutcome::Unknown(rexact_syntax::error::ErrorCode::L001)
    );
}

#[test]
fn ac09_corrupted_certificates_are_rejected() {
    let r = equiv(&es("(a|b)*"), &es("(a*b*)*"), &opts()).unwrap();
    let EquivOutcome::Equivalent(cert) = r.outcome else {
        panic!()
    };
    assert!(cert.pairs >= 1);
    let json = cert.json;
    let code = |j: &str| rexact_check::check_certificate(j).unwrap_err().code;

    // Drop every pair.
    let start = json.find("\"pairs\":[").unwrap() + 9;
    let dropped = format!("{}]}}", &json[..start]);
    assert_eq!(code(&dropped), "RX-E001");

    // Alter the start term.
    let altered =
        json.replacen("\"a\":\"", "\"a\":\"(. [61] ", 1)
            .replacen("\",\"b\":", ")\",\"b\":", 1);
    assert_eq!(code(&altered), "RX-E001");

    // Add a pair whose terms disagree on the empty string.
    let flipped = json.replacen("\"pairs\":[", "\"pairs\":[[\"e\",\"0\",null],", 1);
    assert_eq!(code(&flipped), "RX-E001");

    // Merge all symbol classes into one: the partition is too coarse.
    let cls_start = json.find("\"classes\":[").unwrap();
    let cls_end = json.find("\"aux\":").unwrap();
    let uni_start = json.find("\"universe\":").unwrap() + 11;
    let uni = &json[uni_start..json.find(",\"classes\"").unwrap()];
    let merged = format!(
        "{}\"classes\":[{}],{}",
        &json[..cls_start],
        uni,
        &json[cls_end..]
    );
    assert_eq!(code(&merged), "RX-E001");

    // Garbage and wrong versions are E004.
    assert_eq!(code("not json"), "RX-E004");
    assert_eq!(
        code(&json.replace("\"version\":1", "\"version\":2")),
        "RX-E004"
    );
}

#[test]
fn corrupted_witnesses_are_rejected() {
    let a = es("(ab|a)(c|bc)");
    let b = es("a(bc|c)");
    let mut prep = rexact_analysis::prepare(&[&a, &b], &opts()).unwrap();
    let (x, y) = (prep.roots[0], prep.roots[1]);
    let out = equiv_terms(&mut prep.store, x, y, prep.alphabet, &Limits::default());
    let EquivOutcome::NotEquivalent {
        witness,
        accepted_by,
    } = out.clone()
    else {
        panic!()
    };
    assert!(verify_outcome(&prep.store, x, y, &out, true).is_ok());
    // Change one code point: "abbc" -> "abac" is accepted by neither.
    let mut bad = witness.clone();
    bad.symbols[2] = 'a' as u32;
    let forged = EquivOutcome::NotEquivalent {
        witness: bad,
        accepted_by,
    };
    assert_eq!(
        verify_outcome(&prep.store, x, y, &forged, true)
            .unwrap_err()
            .code(),
        "RX-E002"
    );
    // Claim the wrong side.
    let wrong_side = EquivOutcome::NotEquivalent {
        witness,
        accepted_by: Side::B,
    };
    assert_eq!(
        verify_outcome(&prep.store, x, y, &wrong_side, true)
            .unwrap_err()
            .code(),
        "RX-E002"
    );
}

// ------------------------------------------------------------ decision queries

fn witness_of(d: &Decision) -> Option<String> {
    if let Decision::Fails(w) = d {
        Some(text(w))
    } else {
        None
    }
}

#[test]
fn subset_disjoint_empty_universal() {
    let o = opts();
    assert!(matches!(
        subset(&es("a"), &es("a|b"), &o).unwrap().decision,
        Decision::Holds(_)
    ));
    assert_eq!(
        witness_of(&subset(&es("a|b"), &es("a"), &o).unwrap().decision).as_deref(),
        Some("b")
    );
    assert!(matches!(
        disjoint(&es("a"), &es("b"), &o).unwrap().decision,
        Decision::Holds(_)
    ));
    assert_eq!(
        witness_of(&disjoint(&es("[ab]"), &es("[bc]"), &o).unwrap().decision).as_deref(),
        Some("b")
    );
    assert!(matches!(
        empty(&es("[]"), &o).unwrap().decision,
        Decision::Holds(_)
    ));
    assert_eq!(
        witness_of(&empty(&es("a{2,3}"), &o).unwrap().decision).as_deref(),
        Some("aa")
    );
    assert!(matches!(
        universal(&es("[\\s\\S]*"), &o).unwrap().decision,
        Decision::Holds(_)
    ));
    // Shortest non-member of a*: the smallest code point outside {a}.
    let d = universal(&es("a*"), &o).unwrap().decision;
    assert!(matches!(&d, Decision::Fails(w) if w.symbols == vec![0]));
}

#[test]
fn mixed_alphabets_are_reported_and_use_unicode() {
    let r = equiv(&es("a"), &pat(Dialect::Python, "", "a"), &opts()).unwrap();
    assert_eq!(r.alphabet, Alphabet::Unicode);
    assert!(r
        .notes
        .iter()
        .any(|n| n.contains("different default alphabets")));
}

#[test]
fn search_mode_mentions_the_span_caveat() {
    let o = Options {
        mode: Mode::Search,
        ..opts()
    };
    let r = equiv(&es("ab"), &es("a(b)"), &o).unwrap();
    assert!(matches!(r.outcome, EquivOutcome::Equivalent(_)));
    assert!(r.notes.iter().any(|n| n.contains("spans")));
}

#[test]
fn utf16_vs_unicode_dot_differs_with_a_surrogate_witness() {
    // AC-19 shape: `^.$`-style behaviour on an astral character.
    let o = Options {
        alphabet: Some(Alphabet::Utf16),
        ..opts()
    };
    let r = equiv(&es(".."), &es("[\\s\\S]{2}"), &o).unwrap();
    assert!(matches!(r.outcome, EquivOutcome::NotEquivalent { .. }));
    let r = equiv(&es("[\\s\\S]{2}"), &es("[^]{2}"), &o).unwrap();
    assert!(matches!(r.outcome, EquivOutcome::Equivalent(_)));
}

// ------------------------------------------------------------------ witnesses

fn min(p: &str) -> rexact_core::dfa::MinDfa {
    let pat = es(p);
    Language::compile(
        &pat,
        Some(Alphabet::Unicode),
        Mode::Full,
        &Limits::default(),
    )
    .unwrap()
    .minimal()
    .unwrap()
}
fn strs(v: &[Vec<u32>]) -> Vec<String> {
    v.iter()
        .map(|s| s.iter().map(|&c| char::from_u32(c).unwrap()).collect())
        .collect()
}

#[test]
fn ac10_ac11_shortest_and_k_shortest_are_shortlex() {
    let m = min("[a-c]{2}x");
    assert_eq!(strs(&[shortest(&m, true).unwrap()]), vec!["aax"]);
    let five = k_shortest(&m, true, 5, &Limits::default()).unwrap();
    assert_eq!(strs(&five), vec!["aax", "abx", "acx", "bax", "bbx"]);
    // Exhaustion: the language has exactly 9 strings.
    let all = k_shortest(&m, true, 100, &Limits::default()).unwrap();
    assert_eq!(all.len(), 9);
    assert!(all.windows(2).all(|w| w[0] < w[1]));
    // Strictly shortlex over a language with several lengths.
    let m = min("a|bb|c");
    assert_eq!(
        strs(&k_shortest(&m, true, 10, &Limits::default()).unwrap()),
        vec!["a", "c", "bb"]
    );
}

#[test]
fn shortest_matches_brute_force_on_random_languages() {
    // For small languages over {a,b}, compare against enumeration by length.
    for p in [
        "(a|b)*abb",
        "a*b+a*",
        "(ab|ba)+",
        "b*(ab*a)*b*",
        "a{3}b?",
        "(a|bb)*b",
    ] {
        let m = min(p);
        let mut brute: Vec<Vec<u32>> = Vec::new();
        for len in 0..=7usize {
            for bits in 0..(1u32 << len) {
                let s: Vec<u32> = (0..len)
                    .map(|i| {
                        if bits >> (len - 1 - i) & 1 == 1 {
                            98
                        } else {
                            97
                        }
                    })
                    .collect();
                if m.accepts(&s) {
                    brute.push(s);
                }
            }
        }
        let got = k_shortest(&m, true, brute.len().min(40), &Limits::default()).unwrap();
        // The first strings over {a, b} must appear in the same order within the full list.
        let filtered: Vec<Vec<u32>> = got
            .into_iter()
            .filter(|s| s.iter().all(|&c| c == 97 || c == 98))
            .collect();
        assert_eq!(
            filtered[..filtered.len().min(brute.len())],
            brute[..filtered.len().min(brute.len())],
            "{p}"
        );
    }
}

#[test]
fn shortest_non_matching() {
    let m = min("a*");
    assert_eq!(shortest(&m, false).unwrap(), vec![0]);
    let m = min("[\\s\\S]*");
    assert!(shortest(&m, false).is_none());
}

#[test]
fn ac13_random_is_seeded_accepted_and_uniform() {
    let m = min("[a-z]{8}");
    let a = random(&m, true, 8, 3, 7).unwrap();
    let b = random(&m, true, 8, 3, 7).unwrap();
    assert_eq!(a, b);
    assert_ne!(a, random(&m, true, 8, 3, 8).unwrap());
    assert!(a.iter().all(|s| m.accepts(s) && s.len() == 8));
    // Uniformity (chi-squared) over the 9 strings of [a-c]{2}.
    let m = min("[a-c]{2}");
    let sample = random(&m, true, 2, 9000, 12345).unwrap();
    let mut counts = std::collections::HashMap::new();
    for s in &sample {
        *counts.entry(s.clone()).or_insert(0u32) += 1;
    }
    assert_eq!(counts.len(), 9);
    let expected = 1000.0f64;
    let chi: f64 = counts
        .values()
        .map(|&c| (f64::from(c) - expected).powi(2) / expected)
        .sum();
    assert!(
        chi < 26.1,
        "chi-squared {chi} exceeds the 0.001 critical value for 8 dof"
    );
    // Nothing of the requested length.
    assert!(random(&m, true, 3, 5, 1).unwrap().is_empty());
}

#[test]
fn random_refuses_to_bias_on_count_overflow() {
    let m = min(".{40}");
    let e = random(&m, true, 40, 1, 1).unwrap_err();
    assert_eq!(e, rexact_syntax::error::ErrorCode::L007);
}

#[test]
fn ac12_near_misses_are_one_edit_from_a_match_and_rejected() {
    let m = min("[a-c]{2}x");
    let near = near_miss(&m, 5, true, &Limits::default()).unwrap();
    assert_eq!(near.len(), 5);
    for n in &near {
        assert!(!m.accepts(&n.input), "{:?} should be rejected", n.input);
        assert!(m.accepts(&n.base));
        assert!(
            edit_distance_is_one(&n.base, &n.input),
            "{:?} -> {:?}",
            n.base,
            n.input
        );
    }
    // The reverse direction: rejected strings one edit from a match.
    let rev = near_miss(&m, 3, false, &Limits::default()).unwrap();
    assert!(rev.iter().all(|n| m.accepts(&n.input)
        && !m.accepts(&n.base)
        && edit_distance_is_one(&n.base, &n.input)));
    assert!(!rev.is_empty());
}

fn edit_distance_is_one(a: &[u32], b: &[u32]) -> bool {
    let (n, m) = (a.len(), b.len());
    let mut d = vec![vec![0usize; m + 1]; n + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for j in 0..=m {
        d[0][j] = j;
    }
    for i in 1..=n {
        for j in 1..=m {
            let sub = usize::from(a[i - 1] != b[j - 1]);
            d[i][j] = (d[i - 1][j] + 1)
                .min(d[i][j - 1] + 1)
                .min(d[i - 1][j - 1] + sub);
        }
    }
    d[n][m] == 1
}

// ------------------------------------------------- random differential (L2)

#[derive(Clone, Debug)]
enum E {
    Empty,
    Eps,
    Set(Vec<u32>),
    Cat(Box<E>, Box<E>),
    Alt(Box<E>, Box<E>),
    Star(Box<E>),
    And(Box<E>, Box<E>),
    Not(Box<E>),
}

fn member(e: &E, w: &[u32]) -> bool {
    match e {
        E::Empty => false,
        E::Eps => w.is_empty(),
        E::Set(s) => w.len() == 1 && s.contains(&w[0]),
        E::Cat(a, b) => (0..=w.len()).any(|i| member(a, &w[..i]) && member(b, &w[i..])),
        E::Alt(a, b) => member(a, w) || member(b, w),
        E::And(a, b) => member(a, w) && member(b, w),
        E::Not(a) => !member(a, w),
        E::Star(a) => {
            w.is_empty() || (1..=w.len()).any(|i| member(a, &w[..i]) && member(e, &w[i..]))
        }
    }
}

fn build(st: &mut TermStore, e: &E) -> TermId {
    match e {
        E::Empty => st.empty(),
        E::Eps => st.epsilon(),
        E::Set(s) => st.class(&CharSet::from_ranges(s.iter().map(|&c| (c, c)))),
        E::Cat(a, b) => {
            let (x, y) = (build(st, a), build(st, b));
            st.concat(x, y)
        }
        E::Alt(a, b) => {
            let (x, y) = (build(st, a), build(st, b));
            st.union(&[x, y])
        }
        E::And(a, b) => {
            let (x, y) = (build(st, a), build(st, b));
            st.inter(&[x, y])
        }
        E::Star(a) => {
            let x = build(st, a);
            st.star(x)
        }
        E::Not(a) => {
            let x = build(st, a);
            st.not(x)
        }
    }
}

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

const SYM: [u32; 4] = [97, 98, 99, 100];

fn gen(r: &mut Rng, depth: u32) -> E {
    let pick = if depth == 0 { r.below(4) } else { r.below(13) };
    let sub = |r: &mut Rng| Box::new(gen(r, depth - 1));
    match pick {
        0 => E::Empty,
        1 => E::Eps,
        2 | 3 => {
            let mut s: Vec<u32> = SYM.iter().copied().filter(|_| r.below(2) == 0).collect();
            if s.is_empty() {
                s.push(97);
            }
            E::Set(s)
        }
        4..=6 => E::Cat(sub(r), sub(r)),
        7 | 8 => E::Alt(sub(r), sub(r)),
        9 | 10 => E::Star(sub(r)),
        11 => E::And(sub(r), sub(r)),
        _ => E::Not(sub(r)),
    }
}

fn all_strings(max: usize) -> Vec<Vec<u32>> {
    let mut out = vec![vec![]];
    let mut layer = vec![vec![]];
    for _ in 0..max {
        let mut next = Vec::new();
        for s in &layer {
            for &c in &SYM {
                let mut t = s.clone();
                t.push(c);
                next.push(t);
            }
        }
        out.extend(next.iter().cloned());
        layer = next;
    }
    out
}

#[test]
fn random_pairs_agree_with_exhaustive_enumeration_and_evidence_verifies() {
    let mut r = Rng(0xA5A5_1234_DEAD_BEEF);
    let strs = all_strings(5);
    let (mut equal, mut differ_short, mut differ_long) = (0, 0, 0);
    for _ in 0..500 {
        let (ea, eb) = (gen(&mut r, 3), gen(&mut r, 3));
        let mut st = TermStore::new(Alphabet::Bytes.universe());
        let (a, b) = (build(&mut st, &ea), build(&mut st, &eb));
        let out = equiv_terms(&mut st, a, b, Alphabet::Bytes, &Limits::default());
        // Every verdict must pass the independent checker (RULE-03).
        verify_outcome(&st, a, b, &out, true).unwrap_or_else(|e| panic!("{ea:?} vs {eb:?}: {e}"));
        let first_diff = strs.iter().find(|w| member(&ea, w) != member(&eb, w));
        match (&out, first_diff) {
            (EquivOutcome::Equivalent(_), None) => equal += 1,
            (EquivOutcome::Equivalent(_), Some(w)) => {
                panic!("{ea:?} vs {eb:?} reported equal but differ on {w:?}")
            }
            (
                EquivOutcome::NotEquivalent {
                    witness,
                    accepted_by,
                },
                Some(w),
            ) => {
                // The reported counterexample is shortlex-smallest over ALL strings,
                // so it can never be later than the first difference found among {a,b,c,d}.
                assert!(
                    (witness.symbols.len(), &witness.symbols) <= (w.len(), w),
                    "{ea:?} vs {eb:?}: counterexample {:?} is not shortest (enumeration found {w:?})",
                    witness.symbols
                );
                assert_eq!(member(&ea, &witness.symbols), *accepted_by == Side::A);
                assert_ne!(member(&ea, &witness.symbols), member(&eb, &witness.symbols));
                differ_short += 1;
            }
            (EquivOutcome::NotEquivalent { witness, .. }, None) => {
                // Differs only on longer strings or other symbols: the checker already
                // confirmed it; confirm with the definition too.
                assert_ne!(member(&ea, &witness.symbols), member(&eb, &witness.symbols));
                differ_long += 1;
            }
            (EquivOutcome::Unknown(c), _) => panic!("unexpected UNKNOWN {c:?}"),
        }
    }
    assert!(
        equal > 15 && differ_short > 150,
        "weak coverage: {equal} equal, {differ_short} short, {differ_long} long"
    );
}
