//! The checker's own term type, normaliser, derivative and spec parser.
//!
//! Written independently of `rexact-core` on purpose: plain reference-counted
//! trees, string keys, no interning, no caches. Normalisation applies the same
//! documented laws as the engine (flatten/sort/dedup union and intersection,
//! absorb empty and epsilon, right-nest concatenation, `(x*)* = x*`,
//! `!!x = x`) so that a certificate's pairs can be compared by key.

use crate::{malformed, CheckError};
use std::rc::Rc;

pub type Ranges = Vec<(u32, u32)>;

pub enum K {
    Empty,
    Eps,
    Set(Ranges),
    Cat(T, T),
    Alt(Vec<T>),
    Star(T),
    And(Vec<T>),
    Not(T),
}

pub struct N {
    pub k: K,
    /// Canonical text of the term; equal keys mean equal normalised terms.
    pub key: String,
    pub nullable: bool,
}

pub type T = Rc<N>;

fn mk(k: K, key: String, nullable: bool) -> T {
    Rc::new(N { k, key, nullable })
}

pub fn empty() -> T {
    mk(K::Empty, "0".into(), false)
}
pub fn eps() -> T {
    mk(K::Eps, "e".into(), true)
}
pub fn is_empty(t: &T) -> bool {
    matches!(t.k, K::Empty)
}
pub fn is_universal(t: &T) -> bool {
    matches!(&t.k, K::Not(x) if is_empty(x))
}

// ------------------------------------------------------------ range sets

pub fn norm_ranges(mut v: Ranges) -> Ranges {
    v.retain(|r| r.0 <= r.1);
    v.sort_unstable();
    let mut out: Ranges = Vec::new();
    for (lo, hi) in v {
        match out.last_mut() {
            Some(last) if lo <= last.1.saturating_add(1) => last.1 = last.1.max(hi),
            _ => out.push((lo, hi)),
        }
    }
    out
}

pub fn ranges_intersect(a: &Ranges, b: &Ranges) -> Ranges {
    let mut out = Vec::new();
    for &(al, ah) in a {
        for &(bl, bh) in b {
            let (lo, hi) = (al.max(bl), ah.min(bh));
            if lo <= hi {
                out.push((lo, hi));
            }
        }
    }
    norm_ranges(out)
}

pub fn contains(r: &Ranges, c: u32) -> bool {
    r.iter().any(|&(lo, hi)| lo <= c && c <= hi)
}

fn ranges_key(r: &Ranges) -> String {
    let parts: Vec<String> = r
        .iter()
        .map(|&(lo, hi)| {
            if lo == hi {
                format!("{lo:X}")
            } else {
                format!("{lo:X}-{hi:X}")
            }
        })
        .collect();
    format!("[{}]", parts.join(","))
}

// ---------------------------------------------------------- constructors

pub fn set(r: Ranges) -> T {
    let r = norm_ranges(r);
    if r.is_empty() {
        return empty();
    }
    let key = ranges_key(&r);
    mk(K::Set(r), key, false)
}

pub fn cat(a: T, b: T) -> T {
    if is_empty(&a) || is_empty(&b) {
        return empty();
    }
    if matches!(a.k, K::Eps) {
        return b;
    }
    if matches!(b.k, K::Eps) {
        return a;
    }
    if let K::Cat(x, y) = &a.k {
        return cat(x.clone(), cat(y.clone(), b));
    }
    let key = format!("(. {} {})", a.key, b.key);
    let nullable = a.nullable && b.nullable;
    mk(K::Cat(a, b), key, nullable)
}

fn join(tag: &str, items: &[T]) -> String {
    let mut s = format!("({tag}");
    for i in items {
        s.push(' ');
        s.push_str(&i.key);
    }
    s.push(')');
    s
}

pub fn alt(items: Vec<T>) -> T {
    let mut flat: Vec<T> = Vec::new();
    let mut merged: Ranges = Vec::new();
    let mut stack: Vec<T> = items;
    stack.reverse();
    while let Some(t) = stack.pop() {
        match &t.k {
            K::Empty => {}
            K::Alt(v) => stack.extend(v.iter().rev().cloned()),
            K::Set(r) => merged.extend(r.iter().copied()),
            _ => flat.push(t),
        }
    }
    if flat.iter().any(is_universal) {
        return not(empty());
    }
    if !merged.is_empty() {
        flat.push(set(merged));
    }
    flat.sort_by(|a, b| a.key.cmp(&b.key));
    flat.dedup_by(|a, b| a.key == b.key);
    match flat.len() {
        0 => empty(),
        1 => flat.remove(0),
        _ => {
            let key = join("|", &flat);
            let nullable = flat.iter().any(|t| t.nullable);
            mk(K::Alt(flat), key, nullable)
        }
    }
}

pub fn and(items: Vec<T>) -> T {
    let mut flat: Vec<T> = Vec::new();
    let mut merged: Option<Ranges> = None;
    let mut stack: Vec<T> = items;
    stack.reverse();
    while let Some(t) = stack.pop() {
        match &t.k {
            K::Empty => return empty(),
            K::And(v) => stack.extend(v.iter().rev().cloned()),
            K::Set(r) => {
                merged = Some(match merged.take() {
                    Some(m) => ranges_intersect(&m, r),
                    None => r.clone(),
                })
            }
            _ if is_universal(&t) => {}
            _ => flat.push(t),
        }
    }
    if let Some(m) = merged {
        if m.is_empty() {
            return empty();
        }
        flat.push(set(m));
    }
    flat.sort_by(|a, b| a.key.cmp(&b.key));
    flat.dedup_by(|a, b| a.key == b.key);
    for t in &flat {
        if let K::Not(y) = &t.k {
            if flat.iter().any(|z| z.key == y.key) {
                return empty();
            }
        }
    }
    match flat.len() {
        0 => not(empty()),
        1 => flat.remove(0),
        _ => {
            let key = join("&", &flat);
            let nullable = flat.iter().all(|t| t.nullable);
            mk(K::And(flat), key, nullable)
        }
    }
}

pub fn star(a: T) -> T {
    match &a.k {
        K::Empty | K::Eps => eps(),
        K::Star(_) => a,
        K::Alt(v) if v.iter().any(|x| matches!(x.k, K::Eps)) => {
            let rest: Vec<T> = v
                .iter()
                .filter(|x| !matches!(x.k, K::Eps))
                .cloned()
                .collect();
            star(alt(rest))
        }
        _ => {
            let key = format!("(* {})", a.key);
            mk(K::Star(a), key, true)
        }
    }
}

pub fn not(a: T) -> T {
    if let K::Not(x) = &a.k {
        return x.clone();
    }
    let key = format!("(! {})", a.key);
    let nullable = !a.nullable;
    mk(K::Not(a), key, nullable)
}

// ------------------------------------------------------------ derivative

/// Brzozowski derivative by the textbook equations, normalised.
pub fn deriv(t: &T, c: u32) -> T {
    match &t.k {
        K::Empty | K::Eps => empty(),
        K::Set(r) => {
            if contains(r, c) {
                eps()
            } else {
                empty()
            }
        }
        K::Cat(a, b) => {
            let left = cat(deriv(a, c), b.clone());
            if a.nullable {
                alt(vec![left, deriv(b, c)])
            } else {
                left
            }
        }
        K::Alt(v) => alt(v.iter().map(|x| deriv(x, c)).collect()),
        K::And(v) => and(v.iter().map(|x| deriv(x, c)).collect()),
        K::Star(x) => cat(deriv(x, c), t.clone()),
        K::Not(x) => not(deriv(x, c)),
    }
}

/// Collect every symbol set mentioned in a term.
pub fn leaf_sets(t: &T, out: &mut Vec<Ranges>) {
    match &t.k {
        K::Empty | K::Eps => {}
        K::Set(r) => out.push(r.clone()),
        K::Cat(a, b) => {
            leaf_sets(a, out);
            leaf_sets(b, out);
        }
        K::Alt(v) | K::And(v) => v.iter().for_each(|x| leaf_sets(x, out)),
        K::Star(x) | K::Not(x) => leaf_sets(x, out),
    }
}

// ----------------------------------------------------------- spec parser

struct Parser<'a> {
    b: &'a [u8],
    i: usize,
}

/// Parse a term spec (see `TermStore::to_spec`), normalising as it builds.
pub fn parse_spec(s: &str) -> Result<T, CheckError> {
    let mut p = Parser {
        b: s.as_bytes(),
        i: 0,
    };
    let t = p.term()?;
    if p.i != p.b.len() {
        return Err(malformed("trailing characters after term"));
    }
    Ok(t)
}

impl Parser<'_> {
    fn ws(&mut self) {
        while self.b.get(self.i) == Some(&b' ') {
            self.i += 1;
        }
    }
    fn hex(&mut self) -> Result<u32, CheckError> {
        let start = self.i;
        let mut v: u32 = 0;
        while let Some(d) = self.b.get(self.i).and_then(|&c| (c as char).to_digit(16)) {
            v = v
                .checked_mul(16)
                .and_then(|x| x.checked_add(d))
                .ok_or_else(|| malformed("code point too large"))?;
            self.i += 1;
        }
        if self.i == start || v > 0x10FFFF {
            return Err(malformed("bad code point in set"));
        }
        Ok(v)
    }
    fn term(&mut self) -> Result<T, CheckError> {
        self.ws();
        match self.b.get(self.i).copied() {
            Some(b'0') => {
                self.i += 1;
                Ok(empty())
            }
            Some(b'e') => {
                self.i += 1;
                Ok(eps())
            }
            Some(b'[') => {
                self.i += 1;
                let mut r = Vec::new();
                loop {
                    let lo = self.hex()?;
                    let hi = if self.b.get(self.i) == Some(&b'-') {
                        self.i += 1;
                        self.hex()?
                    } else {
                        lo
                    };
                    if lo > hi {
                        return Err(malformed("reversed range in set"));
                    }
                    r.push((lo, hi));
                    match self.b.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(b']') => {
                            self.i += 1;
                            break;
                        }
                        _ => return Err(malformed("unterminated set")),
                    }
                }
                Ok(set(r))
            }
            Some(b'(') => {
                self.i += 1;
                let op = self
                    .b
                    .get(self.i)
                    .copied()
                    .ok_or_else(|| malformed("truncated term"))?;
                self.i += 1;
                let mut args = Vec::new();
                loop {
                    self.ws();
                    match self.b.get(self.i) {
                        Some(b')') => {
                            self.i += 1;
                            break;
                        }
                        None => return Err(malformed("unterminated term")),
                        _ => args.push(self.term()?),
                    }
                }
                match (op, args.len()) {
                    (b'.', 2) => {
                        let b = args.pop().ok_or_else(|| malformed("arity"))?;
                        let a = args.pop().ok_or_else(|| malformed("arity"))?;
                        Ok(cat(a, b))
                    }
                    (b'|', n) if n >= 2 => Ok(alt(args)),
                    (b'&', n) if n >= 2 => Ok(and(args)),
                    (b'*', 1) => Ok(star(args.remove(0))),
                    (b'!', 1) => Ok(not(args.remove(0))),
                    _ => Err(malformed("unknown operator or wrong arity")),
                }
            }
            _ => Err(malformed("unexpected character in term")),
        }
    }
}
