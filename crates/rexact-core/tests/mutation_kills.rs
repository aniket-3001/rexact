//! Tests added after mutation testing (cargo-mutants) showed that these behaviours were not asserted.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use rexact_core::casefold::{CaseFold, CaseModel};
use rexact_core::charset::CharSet;
use rexact_core::limits::{Budget, Limits};
use rexact_core::{Alphabet, Language, Mode};
use rexact_syntax::{Dialect, Flags, Pattern};
use std::time::Duration;

fn lang(p: &str) -> Language {
    let pat = Pattern::parse(p, Dialect::Ecma, Flags::none()).unwrap();
    Language::compile(&pat, None, Mode::Full, &Limits::default()).unwrap()
}

#[test]
fn alphabet_names_are_stable() {
    assert_eq!(Alphabet::Unicode.name(), "unicode");
    assert_eq!(Alphabet::Utf16.name(), "utf16");
    assert_eq!(Alphabet::Bytes.name(), "bytes");
}

#[test]
fn automaton_sizes_are_reported() {
    let mut l = lang("ab*");
    let m = l.minimal().unwrap();
    // States: start, after a (accepting loop on b), dead. Classes: a, b, other.
    assert_eq!(m.num_states(), 3);
    assert_eq!(m.num_classes(), 3);
    let (states, classes) = l.stats();
    assert!(states >= 3 && classes == 3, "{states} {classes}");
    // Layout: header (3 lines), one line per class, "states n", the accepting bits, then one row of
    // `classes` transition targets per state.
    let form = m.canonical_form();
    let lines: Vec<&str> = form.lines().collect();
    assert_eq!(lines[2], "classes 3");
    assert_eq!(lines[6], "states 3");
    assert_eq!(lines[7].len(), 3);
    let rows = &lines[8..];
    assert_eq!(rows.len(), 3, "{form}");
    for r in rows {
        let cells: Vec<usize> = r.split(' ').map(|c| c.parse().unwrap()).collect();
        assert_eq!(cells.len(), 3, "{form}");
        assert!(cells.iter().all(|&t| t < 3), "{form}");
    }
}

#[test]
fn canonical_form_of_equal_languages_is_identical() {
    let (mut a, mut b) = (lang("(a|b)*"), lang("(a*b*)*"));
    assert_eq!(
        a.minimal().unwrap().canonical_form(),
        b.minimal().unwrap().canonical_form()
    );
    assert_ne!(
        a.minimal().unwrap().canonical_form(),
        lang("(a|b)+").minimal().unwrap().canonical_form()
    );
}

#[test]
fn case_folding_canon_and_has_case() {
    let f = CaseFold::new(CaseModel::SimpleFold);
    assert_eq!(f.canon('A' as u32), f.canon('a' as u32));
    assert_ne!(f.canon('a' as u32), f.canon('b' as u32));
    assert_eq!(
        f.canon('1' as u32),
        '1' as u32,
        "uncased characters map to themselves"
    );
    assert_ne!(f.canon('a' as u32), 0);
    assert_ne!(f.canon('a' as u32), 1);
    assert!(f.has_case(&CharSet::single('a' as u32)));
    assert!(f.has_case(&CharSet::single('K' as u32)));
    assert!(!f.has_case(&CharSet::single('1' as u32)));
    assert!(!f.has_case(&CharSet::range(0x30, 0x39)));
    let ascii = CaseFold::new(CaseModel::PythonAscii);
    assert!(ascii.has_case(&CharSet::single('z' as u32)));
    assert!(!ascii.has_case(&CharSet::single(0xE9)));
}

#[test]
fn time_limit_is_strictly_greater() {
    // A zero limit trips as soon as any time has passed, and never before.
    let mut b = Budget::new(Limits {
        time: Duration::from_secs(3600),
        ..Limits::default()
    });
    assert!(b.check_time().is_ok());
    let mut b = Budget::new(Limits {
        time: Duration::ZERO,
        ..Limits::default()
    });
    std::thread::sleep(Duration::from_millis(5));
    assert!(b.check_time().is_err());
    assert_eq!(b.limits().time, Duration::ZERO);
}

#[test]
fn budget_reports_its_limits() {
    let b = Budget::new(Limits {
        states: 7,
        ..Limits::default()
    });
    assert_eq!(b.limits().states, 7);
}

#[test]
fn memory_is_accounted_while_building_an_automaton() {
    // compile() is lazy; minimal() explores every state, so a tiny budget stops it.
    let build = |p: &str, bytes: u64| {
        let pat = Pattern::parse(p, Dialect::Ecma, Flags::none()).unwrap();
        let l = Limits {
            memory_bytes: bytes,
            ..Limits::default()
        };
        Language::compile(&pat, None, Mode::Full, &l)
            .and_then(|mut l| l.minimal().map(|m| m.num_states()))
    };
    let err = build("[a-c]{40}", 2_000)
        .err()
        .expect("2 KB must not be enough");
    assert_eq!(err.code(), "RX-L003");
    assert_eq!(build("[a-c]{40}", 1 << 30).unwrap(), 42);
    // The charge grows with the number of symbol classes: find the smallest passing budget for a
    // narrow and a wide pattern with the same number of states; the wide one needs more.
    let need = |p: &str| {
        (6..40)
            .map(|k| 1u64 << k)
            .find(|&b| build(p, b).is_ok())
            .unwrap()
    };
    let narrow = need("a{12}");
    let wide = need("[a-c]{6}|[d-f]{6}|[g-i]{6}|[j-l]{6}|[m-o]{6}|[p-r]{6}");
    assert!(wide >= narrow, "{narrow} {wide}");
    assert!(narrow > 64, "memory use must be charged at all: {narrow}");
}
