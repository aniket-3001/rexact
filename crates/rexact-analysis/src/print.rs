//! Pattern synthesis: automaton to pattern text by state elimination, printed
//! in a chosen dialect (FR-C05, FR-C06).
//!
//! Contract: the result denotes exactly the language of the automaton in
//! *full* matching mode (callers re-parse and prove it, so a printing defect
//! can never produce an unproven claim). Output uses only syntax shared by
//! all five dialects: literals, escapes `\xHH`, `\n`, `\r`, `\t`, character
//! classes, groups `(?:...)`, `|`, `*`, `+`, `?`. The size is capped; reaching
//! the cap is `RX-L008`.

use rexact_core::charset::CharSet;
use rexact_core::dfa::MinDfa;
use rexact_core::Alphabet;
use rexact_syntax::error::ErrorCode;
use rexact_syntax::Dialect;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, PartialEq, Eq, Debug)]
enum R {
    Empty,
    Eps,
    Set(CharSet),
    Cat(Vec<R>),
    Alt(Vec<R>),
    Star(Box<R>),
    Plus(Box<R>),
    Opt(Box<R>),
}

fn cat(a: R, b: R) -> R {
    match (a, b) {
        (R::Empty, _) | (_, R::Empty) => R::Empty,
        (R::Eps, x) | (x, R::Eps) => x,
        (R::Cat(mut v), R::Cat(w)) => {
            v.extend(w);
            fix_cat(v)
        }
        (R::Cat(mut v), x) => {
            v.push(x);
            fix_cat(v)
        }
        (x, R::Cat(mut v)) => {
            v.insert(0, x);
            fix_cat(v)
        }
        (x, y) => fix_cat(vec![x, y]),
    }
}

/// `x x*` becomes `x+`.
fn fix_cat(v: Vec<R>) -> R {
    let mut out: Vec<R> = Vec::new();
    for item in v {
        if let (Some(last), R::Star(inner)) = (out.last(), &item) {
            if last == &**inner {
                let x = out.pop().unwrap_or(R::Eps);
                out.push(R::Plus(Box::new(x)));
                continue;
            }
        }
        out.push(item);
    }
    if out.len() == 1 {
        out.remove(0)
    } else {
        R::Cat(out)
    }
}

fn alt(a: R, b: R) -> R {
    let mut items: Vec<R> = Vec::new();
    for x in [a, b] {
        match x {
            R::Empty => {}
            R::Alt(v) => items.extend(v),
            other => items.push(other),
        }
    }
    let mut merged = CharSet::empty();
    let mut rest: Vec<R> = Vec::new();
    let mut has_eps = false;
    for x in items {
        match x {
            R::Set(s) => merged = merged.union(&s),
            R::Eps => has_eps = true,
            R::Opt(inner) => {
                has_eps = true;
                rest.push(*inner);
            }
            other => rest.push(other),
        }
    }
    if !merged.is_empty() {
        rest.insert(0, R::Set(merged));
    }
    rest.dedup();
    let core = match rest.len() {
        0 => return if has_eps { R::Eps } else { R::Empty },
        1 => rest.remove(0),
        _ => R::Alt(rest),
    };
    if has_eps {
        opt(core)
    } else {
        core
    }
}

fn opt(x: R) -> R {
    match x {
        R::Empty | R::Eps => R::Eps,
        R::Star(_) | R::Opt(_) => x,
        R::Plus(inner) => R::Star(inner),
        other => R::Opt(Box::new(other)),
    }
}

fn star(x: R) -> R {
    match x {
        R::Empty | R::Eps => R::Eps,
        R::Star(_) => x,
        R::Plus(inner) | R::Opt(inner) => R::Star(inner),
        other => R::Star(Box::new(other)),
    }
}

// ------------------------------------------------------------ elimination

fn live_states(m: &MinDfa) -> Vec<bool> {
    let n = m.num_states();
    let mut live: Vec<bool> = (0..n).map(|s| m.is_accepting(s)).collect();
    loop {
        let mut changed = false;
        for s in 0..n {
            if !live[s] && (0..m.num_classes()).any(|c| live[m.next(s, c)]) {
                live[s] = true;
                changed = true;
            }
        }
        if !changed {
            return live;
        }
    }
}

fn size(r: &R) -> usize {
    match r {
        R::Empty | R::Eps => 1,
        R::Set(s) => 1 + s.ranges().len(),
        R::Cat(v) | R::Alt(v) => 1 + v.iter().map(size).sum::<usize>(),
        R::Star(x) | R::Plus(x) | R::Opt(x) => 1 + size(x),
    }
}

fn eliminate(m: &MinDfa, cap: usize) -> Result<R, ErrorCode> {
    let n = m.num_states();
    let live = live_states(m);
    let (start, fin) = (n, n + 1);
    let mut edges: BTreeMap<(usize, usize), R> = BTreeMap::new();
    let add = |edges: &mut BTreeMap<(usize, usize), R>, p: usize, q: usize, r: R| {
        let e = edges.remove(&(p, q)).unwrap_or(R::Empty);
        edges.insert((p, q), alt(e, r));
    };
    if !live[0] {
        return Ok(R::Empty);
    }
    add(&mut edges, start, 0, R::Eps);
    for s in (0..n).filter(|&s| live[s]) {
        for (c, set) in m.classes().iter().enumerate() {
            let t = m.next(s, c);
            if live[t] {
                add(&mut edges, s, t, R::Set(set.clone()));
            }
        }
        if m.is_accepting(s) {
            add(&mut edges, s, fin, R::Eps);
        }
    }
    let mut remaining: BTreeSet<usize> = (0..n).filter(|&s| live[s]).collect();
    while !remaining.is_empty() {
        // Eliminate the state with the fewest (in x out) edges first.
        let q = *remaining
            .iter()
            .min_by_key(|&&q| {
                let ins = edges.keys().filter(|(p, r)| *r == q && *p != q).count();
                let outs = edges.keys().filter(|(p, r)| *p == q && *r != q).count();
                ins * outs
            })
            .unwrap_or(&0);
        remaining.remove(&q);
        let looped = edges.remove(&(q, q)).map(star).unwrap_or(R::Eps);
        let ins: Vec<(usize, R)> = edges
            .iter()
            .filter(|((_, r), _)| *r == q)
            .map(|((p, _), e)| (*p, e.clone()))
            .collect();
        let outs: Vec<(usize, R)> = edges
            .iter()
            .filter(|((p, _), _)| *p == q)
            .map(|((_, r), e)| (*r, e.clone()))
            .collect();
        edges.retain(|(p, r), _| *p != q && *r != q);
        for (p, ein) in &ins {
            for (r, eout) in &outs {
                let via = cat(cat(ein.clone(), looped.clone()), eout.clone());
                if size(&via) > cap {
                    return Err(ErrorCode::L008);
                }
                add(&mut edges, *p, *r, via);
            }
        }
    }
    let r = edges.remove(&(start, fin)).unwrap_or(R::Empty);
    if size(&r) > cap {
        return Err(ErrorCode::L008);
    }
    Ok(r)
}

// --------------------------------------------------------------- printing

fn wide(c: u32, d: Dialect) -> String {
    match d {
        Dialect::Ecma if c <= 0xFFFF => format!("\\u{c:04X}"),
        Dialect::Ecma => format!("\\u{{{c:X}}}"),
        Dialect::Python if c <= 0xFFFF => format!("\\u{c:04X}"),
        Dialect::Python => format!("\\U{c:08X}"),
        _ => format!("\\x{{{c:X}}}"),
    }
}

fn lit(c: u32, alphabet: Alphabet, in_class: bool, d: Dialect) -> String {
    let ch = char::from_u32(c);
    match c {
        0x0A => "\\n".into(),
        0x0D => "\\r".into(),
        0x09 => "\\t".into(),
        _ if c < 0x20 || c == 0x7F => format!("\\x{c:02X}"),
        _ => match ch {
            Some(ch) if alphabet == Alphabet::Bytes && c >= 0x80 => format!("\\x{:02X}", ch as u32),
            Some(ch) if c >= 0x80 => {
                if alphabet == Alphabet::Utf16 && (0xD800..0xE000).contains(&c) {
                    wide(c, d)
                } else if (0x80..0xA0).contains(&c)
                    || c == 0x2028
                    || c == 0x2029
                    || c == 0xFEFF
                    || c == 0xA0
                {
                    // Invisible or line-terminator characters stay visible and portable.
                    if c <= 0xFF {
                        format!("\\x{c:02X}")
                    } else {
                        wide(c, d)
                    }
                } else {
                    ch.to_string()
                }
            }
            Some(ch) if "\\^$.|?*+()[]{}/".contains(ch) || (in_class && "-&~".contains(ch)) => {
                format!("\\{ch}")
            }
            Some(ch) => ch.to_string(),
            None => format!("\\x{{{c:X}}}"),
        },
    }
}

fn class_text(s: &CharSet, universe: &CharSet, alphabet: Alphabet, d: Dialect) -> String {
    if s == universe {
        return "[\\s\\S]".to_string();
    }
    let render = |set: &CharSet, neg: bool| {
        let mut out = String::from(if neg { "[^" } else { "[" });
        for &(lo, hi) in set.ranges() {
            if lo == hi {
                out.push_str(&lit(lo, alphabet, true, d));
            } else if hi == lo + 1 {
                out.push_str(&lit(lo, alphabet, true, d));
                out.push_str(&lit(hi, alphabet, true, d));
            } else {
                out.push_str(&lit(lo, alphabet, true, d));
                out.push('-');
                out.push_str(&lit(hi, alphabet, true, d));
            }
        }
        out.push(']');
        out
    };
    let positive = render(s, false);
    let negative = render(&universe.difference(s), true);
    if negative.len() < positive.len() {
        negative
    } else {
        positive
    }
}

fn print(r: &R, ctx: u8, universe: &CharSet, alphabet: Alphabet, d: Dialect) -> String {
    // ctx: 0 = alternation level, 1 = inside a sequence, 2 = operand of a quantifier
    let wrap = |s: String, need: bool| if need { format!("(?:{s})") } else { s };
    match r {
        R::Empty => "[^\\s\\S]".to_string(),
        R::Eps => {
            if ctx == 2 {
                "(?:)".to_string()
            } else {
                String::new()
            }
        }
        R::Set(s) => {
            if s.count() == 1 {
                lit(s.smallest().unwrap_or(0), alphabet, false, d)
            } else {
                class_text(s, universe, alphabet, d)
            }
        }
        R::Cat(v) => wrap(
            v.iter()
                .map(|x| print(x, 1, universe, alphabet, d))
                .collect::<String>(),
            ctx == 2,
        ),
        R::Alt(v) => wrap(
            v.iter()
                .map(|x| print(x, 0, universe, alphabet, d))
                .collect::<Vec<_>>()
                .join("|"),
            ctx >= 1,
        ),
        R::Star(x) => format!("{}*", print(x, 2, universe, alphabet, d)),
        R::Plus(x) => format!("{}+", print(x, 2, universe, alphabet, d)),
        R::Opt(x) => format!("{}?", print(x, 2, universe, alphabet, d)),
    }
}

/// Synthesise a pattern for the language of `m` (full mode), at most `cap`
/// internal size units. The dialect only affects nothing today (the shared
/// syntax is valid in all five) but is part of the contract for future
/// dialect-specific idioms.
pub fn synthesize(
    m: &MinDfa,
    universe: &CharSet,
    alphabet: Alphabet,
    dialect: Dialect,
    cap: usize,
) -> Result<String, ErrorCode> {
    let r = eliminate(m, cap)?;
    Ok(print(&r, 0, universe, alphabet, dialect))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peephole_rules() {
        let a = R::Set(CharSet::single(97));
        assert_eq!(
            cat(a.clone(), star(a.clone())),
            R::Plus(Box::new(a.clone()))
        );
        assert_eq!(
            opt(R::Plus(Box::new(a.clone()))),
            R::Star(Box::new(a.clone()))
        );
        assert_eq!(
            alt(R::Set(CharSet::single(97)), R::Set(CharSet::single(98))),
            R::Set(CharSet::from_ranges([(97, 98)]))
        );
        assert_eq!(alt(R::Eps, a.clone()), R::Opt(Box::new(a)));
    }

    #[test]
    fn literal_escaping() {
        assert_eq!(lit(0x2E, Alphabet::Unicode, false, Dialect::Ecma), "\\.");
        assert_eq!(lit(0x0A, Alphabet::Unicode, false, Dialect::Ecma), "\\n");
        assert_eq!(lit(0x00, Alphabet::Unicode, false, Dialect::Ecma), "\\x00");
        assert_eq!(lit(0xE9, Alphabet::Unicode, false, Dialect::Ecma), "é");
        assert_eq!(lit(0xE9, Alphabet::Bytes, false, Dialect::Ecma), "\\xE9");
        assert_eq!(lit(0x2D, Alphabet::Unicode, true, Dialect::Ecma), "\\-");
        assert_eq!(
            lit(0x2028, Alphabet::Unicode, false, Dialect::Go),
            "\\x{2028}"
        );
        assert_eq!(
            lit(0x2028, Alphabet::Unicode, false, Dialect::Python),
            "\\u2028"
        );
    }
}
