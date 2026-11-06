//! Lowering from the syntax tree to terms.
//!
//! Contract: produces a term whose language is exactly the pattern's language
//! under the dialect's rules, or fails. Anything not yet modelled exactly is
//! rejected with `RX-U007` (RULE-05): anchors and lookaround (M6), case
//! folding and Unicode property-based classes (M5), characters the chosen
//! alphabet cannot represent. Counted repetition is expanded under a cost
//! limit (`RX-L004`): `cost` is the number of leaf symbols after expansion.

use crate::alphabet::Alphabet;
use crate::charset::CharSet;
use crate::limits::Budget;
use crate::term::{TermId, TermStore};
use rexact_syntax::ast::{Class, ClassItem, Node, NodeKind, Shorthand};
use rexact_syntax::error::{ErrorCode, RexactError};
use rexact_syntax::locate::locate;
use rexact_syntax::{Dialect, Flags, Pattern};

pub(crate) struct Lower<'a> {
    pub store: &'a mut TermStore,
    pub alphabet: Alphabet,
    pub dialect: Dialect,
    pub chars: Vec<char>,
    pub budget: &'a mut Budget,
}

type R = Result<(TermId, u64), RexactError>;

fn ascii_space() -> CharSet {
    CharSet::from_ranges([(9, 13), (32, 32)])
}

/// ECMAScript WhiteSpace and LineTerminator (ECMA-262 12.2, 12.3).
fn es_space() -> CharSet {
    CharSet::from_ranges([
        (9, 13),
        (32, 32),
        (0xA0, 0xA0),
        (0x1680, 0x1680),
        (0x2000, 0x200A),
        (0x2028, 0x2029),
        (0x202F, 0x202F),
        (0x205F, 0x205F),
        (0x3000, 0x3000),
        (0xFEFF, 0xFEFF),
    ])
}

impl Lower<'_> {
    fn fail(&self, code: ErrorCode, n: &Node, why: &str) -> RexactError {
        let mut e = RexactError::new(code);
        e.detail = Some(why.to_string());
        e.position = Some(locate(&self.chars, n.span.start));
        e
    }

    pub fn pattern(&mut self, p: &Pattern) -> R {
        self.lower(&p.ast, p.flags)
    }

    fn lower(&mut self, n: &Node, f: Flags) -> R {
        match &n.kind {
            NodeKind::Empty => Ok((self.store.epsilon(), 0)),
            NodeKind::Literal(c) => {
                if f.i {
                    return Err(self.fail(
                        ErrorCode::U007,
                        n,
                        "case-insensitive matching needs case-folding tables (milestone M5)",
                    ));
                }
                self.symbol(*c, n)
            }
            NodeKind::Any => {
                let u = self.store.universe().clone();
                let set = if f.s {
                    u
                } else if self.dialect == Dialect::Ecma {
                    u.difference(&CharSet::from_ranges([
                        (10, 10),
                        (13, 13),
                        (0x2028, 0x2029),
                    ]))
                } else {
                    u.difference(&CharSet::single(10))
                };
                Ok((self.store.class(&set), 1))
            }
            NodeKind::Class(c) => self.class(c, n, f),
            NodeKind::Concat(v) => {
                let (mut ids, mut cost) = (Vec::with_capacity(v.len()), 0u64);
                for x in v {
                    let (t, c) = self.lower(x, f)?;
                    ids.push(t);
                    cost = cost.saturating_add(c);
                }
                Ok((self.store.concat_all(&ids), cost))
            }
            NodeKind::Alt(v) => {
                let (mut ids, mut cost) = (Vec::with_capacity(v.len()), 0u64);
                for x in v {
                    let (t, c) = self.lower(x, f)?;
                    ids.push(t);
                    cost = cost.saturating_add(c);
                }
                Ok((self.store.union(&ids), cost))
            }
            NodeKind::Group { node, .. } => self.lower(node, f),
            NodeKind::FlagGroup { delta, node } => {
                self.lower(node, f.union(delta.on).minus(delta.off))
            }
            NodeKind::Repeat { node, min, max, .. } => self.repeat(n, node, *min, *max, f),
            NodeKind::Assert(_) => Err(self.fail(
                ErrorCode::U007,
                n,
                "anchors and word boundaries are not yet supported (milestone M6)",
            )),
            NodeKind::Look { .. } => Err(self.fail(
                ErrorCode::U007,
                n,
                "lookaround is not yet supported (milestone M6)",
            )),
        }
    }

    fn symbol(&mut self, c: u32, n: &Node) -> R {
        let surrogate = (0xD800..0xE000).contains(&c);
        match self.alphabet {
            Alphabet::Unicode if surrogate => Err(self.fail(
                ErrorCode::U007,
                n,
                "lone surrogate cannot be a Unicode scalar value",
            )),
            Alphabet::Bytes if c >= 0x80 => Err(self.fail(
                ErrorCode::U007,
                n,
                "non-ASCII literal in byte mode is not yet supported",
            )),
            Alphabet::Utf16 if c > 0xFFFF => {
                let v = c - 0x10000;
                let hi = self.store.class(&CharSet::single(0xD800 + (v >> 10)));
                let lo = self.store.class(&CharSet::single(0xDC00 + (v & 0x3FF)));
                Ok((self.store.concat(hi, lo), 2))
            }
            _ => Ok((self.store.class(&CharSet::single(c)), 1)),
        }
    }

    fn shorthand(&self, s: Shorthand, f: Flags, n: &Node) -> Result<CharSet, RexactError> {
        if self.dialect == Dialect::Python && !f.a {
            return Err(self.fail(
                ErrorCode::U007,
                n,
                "Unicode \\d, \\w and \\s need Unicode tables (milestone M5); use the ASCII flag 'a'",
            ));
        }
        let ascii_word =
            CharSet::from_ranges([(0x30, 0x39), (0x41, 0x5A), (0x5F, 0x5F), (0x61, 0x7A)]);
        let space = if self.dialect == Dialect::Ecma {
            es_space()
        } else {
            ascii_space()
        };
        let u = self.store.universe();
        Ok(match s {
            Shorthand::Digit => CharSet::range(0x30, 0x39),
            Shorthand::NotDigit => u.difference(&CharSet::range(0x30, 0x39)),
            Shorthand::Word => ascii_word,
            Shorthand::NotWord => u.difference(&ascii_word),
            Shorthand::Space => space,
            Shorthand::NotSpace => u.difference(&space),
        })
    }

    fn class(&mut self, c: &Class, n: &Node, f: Flags) -> R {
        let mut set = CharSet::empty();
        for item in &c.items {
            match *item {
                ClassItem::Shorthand(s) => set = set.union(&self.shorthand(s, f, n)?),
                ClassItem::Range(lo, hi) => {
                    if f.i {
                        return Err(self.fail(
                            ErrorCode::U007,
                            n,
                            "case-insensitive matching needs case-folding tables (milestone M5)",
                        ));
                    }
                    let ok = match self.alphabet {
                        Alphabet::Utf16 => hi <= 0xFFFF,
                        Alphabet::Bytes => hi < 0x80,
                        Alphabet::Unicode => !(0xD800..0xE000).contains(&lo) || hi >= 0xE000,
                    };
                    if !ok {
                        return Err(self.fail(
                            ErrorCode::U007,
                            n,
                            "class member not representable in the chosen alphabet mode",
                        ));
                    }
                    set = set.union(&CharSet::range(lo, hi));
                }
            }
        }
        if c.negated {
            set = self.store.universe().difference(&set);
        }
        Ok((self.store.class(&set), 1))
    }

    fn repeat(&mut self, n: &Node, body: &Node, min: u64, max: Option<u64>, f: Flags) -> R {
        let (x, cost) = self.lower(body, f)?;
        let cost = cost.max(1);
        let copies = max.unwrap_or(min).max(min);
        let total = cost.saturating_mul(copies.saturating_add(u64::from(max.is_none())));
        if let Err(code) = self.budget.check_repeat(total) {
            return Err(self.fail(code, n, "repetition expansion exceeds the limit"));
        }
        let required = vec![x; min as usize];
        let mut parts = required;
        match max {
            None => parts.push(self.store.star(x)),
            Some(m) => {
                // x{n,m} = x^n (x (x (...)?)?)?  -- nested, so it stays linear in m.
                let mut acc = self.store.epsilon();
                for _ in 0..(m - min) {
                    let step = self.store.concat(x, acc);
                    acc = self.store.opt(step);
                }
                parts.push(acc);
            }
        }
        Ok((self.store.concat_all(&parts), total))
    }
}
