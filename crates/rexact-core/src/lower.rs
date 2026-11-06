//! Lowering from the syntax tree to terms.
//!
//! Contract: produces a term whose language is exactly the pattern's language
//! under the dialect's rules, or fails. Anything not yet modelled exactly is
//! rejected with `RX-U007` (RULE-05): anchors and lookaround (M6) and any
//! character the chosen alphabet cannot represent. Counted repetition is
//! expanded under a cost limit (`RX-L004`): `cost` is the number of leaf
//! symbols after expansion.
//!
//! Dialect rules live in small functions (`shorthand`, `case_model`, `any`)
//! and are never unified across dialects (RULE-10).

use crate::alphabet::Alphabet;
use crate::casefold::{CaseFold, CaseModel};
use crate::charset::CharSet;
use crate::limits::Budget;
use crate::term::{TermId, TermStore};
use rexact_syntax::ast::{Class, ClassItem, Node, NodeKind, PropKind, PropertyRef, Shorthand};
use rexact_syntax::error::{ErrorCode, RexactError};
use rexact_syntax::locate::locate;
use rexact_syntax::{Dialect, Flags, Pattern};
use rexact_unicode as uni;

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

fn ascii_word() -> CharSet {
    CharSet::from_ranges([(0x30, 0x39), (0x41, 0x5A), (0x5F, 0x5F), (0x61, 0x7A)])
}

fn ranges(r: Vec<(u32, u32)>) -> CharSet {
    CharSet::from_ranges(r)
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

    /// Fit a set to the alphabet: surrogates are dropped from the Unicode
    /// universe; any other member outside the universe cannot be represented.
    fn fit(&self, set: CharSet, n: &Node) -> Result<CharSet, RexactError> {
        let fitted = set.intersect(self.store.universe());
        if self.alphabet != Alphabet::Unicode && fitted != set {
            return Err(self.fail(
                ErrorCode::U007,
                n,
                "a class member is not representable in the chosen alphabet mode",
            ));
        }
        Ok(fitted)
    }

    fn case_model(&self, f: Flags) -> CaseModel {
        match self.dialect {
            Dialect::Ecma if f.u => CaseModel::SimpleFold,
            Dialect::Ecma => CaseModel::EsLegacy,
            Dialect::Python if f.a => CaseModel::PythonAscii,
            Dialect::Python => CaseModel::Python,
            _ => CaseModel::SimpleFold,
        }
    }

    fn lower(&mut self, n: &Node, f: Flags) -> R {
        match &n.kind {
            NodeKind::Empty => Ok((self.store.epsilon(), 0)),
            NodeKind::Literal(c) => self.literal(*c, n, f),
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

    fn literal(&mut self, c: u32, n: &Node, f: Flags) -> R {
        // ECMAScript without `u` works on UTF-16 units: an astral literal is two
        // surrogate units, which have no case.
        let units_only = self.alphabet == Alphabet::Utf16 && c > 0xFFFF;
        if f.i && !units_only {
            let fold = CaseFold::new(self.case_model(f));
            let single = CharSet::single(c);
            let closed = match self.dialect {
                Dialect::Python => fold.close_python_class(&single, &CharSet::empty()),
                _ => fold.close(&single),
            };
            if closed != single {
                let set = self.fit(closed, n)?;
                return Ok((self.store.class(&set), 1));
            }
        }
        self.symbol(c, n)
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

    /// Does `\d \w \s` mean the Unicode sets in this dialect and mode?
    fn unicode_classes(&self, f: Flags) -> bool {
        match self.dialect {
            Dialect::Python => !f.a,
            Dialect::Rust => f.u,
            Dialect::Pcre2 => f.u,
            Dialect::Ecma | Dialect::Go => false,
        }
    }

    /// The positive set of a shorthand letter.
    fn positive(&self, s: Shorthand, f: Flags) -> CharSet {
        let uni_classes = self.unicode_classes(f);
        match s {
            Shorthand::Digit | Shorthand::NotDigit => {
                if !uni_classes {
                    CharSet::range(0x30, 0x39)
                } else if self.dialect == Dialect::Python {
                    ranges(uni::py_digit())
                } else {
                    ranges(uni::general_category("Nd").unwrap_or_default())
                }
            }
            Shorthand::Word | Shorthand::NotWord => {
                if !uni_classes {
                    ascii_word()
                } else if self.dialect == Dialect::Python {
                    ranges(uni::py_word())
                } else {
                    // Rust / PCRE2-UCP: alphabetic, marks, decimal digits, connector punctuation, join control.
                    let parts = [
                        uni::binary("Alphabetic"),
                        uni::general_category("M"),
                        uni::general_category("Nd"),
                        uni::general_category("Pc"),
                        uni::binary("Join_Control"),
                    ];
                    ranges(parts.into_iter().flatten().flatten().collect())
                }
            }
            Shorthand::Space | Shorthand::NotSpace => {
                if self.dialect == Dialect::Ecma {
                    es_space()
                } else if !uni_classes {
                    match self.dialect {
                        // RE2 / Go: [\t\n\f\r ]; PCRE2 non-UCP adds vertical tab.
                        Dialect::Go => CharSet::from_ranges([(9, 10), (12, 13), (32, 32)]),
                        _ => ascii_space(),
                    }
                } else if self.dialect == Dialect::Python {
                    ranges(uni::py_space())
                } else {
                    ranges(uni::binary("White_Space").unwrap_or_default())
                }
            }
        }
    }

    fn shorthand(&self, s: Shorthand, f: Flags) -> CharSet {
        let mut base = self.positive(s, f);
        // ECMAScript /iu: \w and \W use WordCharacters, which adds characters
        // whose simple case folding is a basic word character (U+017F, U+212A).
        if self.dialect == Dialect::Ecma
            && f.u
            && f.i
            && matches!(s, Shorthand::Word | Shorthand::NotWord)
        {
            base = CaseFold::new(CaseModel::SimpleFold).close(&base);
        }
        match s {
            Shorthand::Digit | Shorthand::Word | Shorthand::Space => base,
            _ => self.store.universe().difference(&base),
        }
    }

    fn property(&self, p: &PropertyRef, n: &Node) -> Result<CharSet, RexactError> {
        let members = match p.kind {
            PropKind::GeneralCategory => uni::general_category(p.name),
            PropKind::Script => uni::script(p.name, false),
            PropKind::ScriptExtensions => uni::script(p.name, true),
            PropKind::Binary => uni::binary(p.name),
        }
        .ok_or_else(|| self.fail(ErrorCode::X001, n, "validated property has no data"))?;
        let set = ranges(members);
        let set = self.fit(set, n)?;
        Ok(if p.negated {
            self.store.universe().difference(&set)
        } else {
            set
        })
    }

    fn class(&mut self, c: &Class, n: &Node, f: Flags) -> R {
        // Split members: literal characters/ranges versus category-like sets.
        let mut members = CharSet::empty();
        let mut categories = CharSet::empty();
        for item in &c.items {
            match *item {
                ClassItem::Shorthand(s) => {
                    let set = self.shorthand(s, f);
                    categories = categories.union(&self.fit(set, n)?);
                }
                ClassItem::Property(p) => categories = categories.union(&self.property(&p, n)?),
                ClassItem::Range(lo, hi) => {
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
                    members = members.union(&CharSet::range(lo, hi));
                }
            }
        }
        let mut set = if f.i {
            let fold = CaseFold::new(self.case_model(f));
            if self.dialect == Dialect::Python {
                fold.close_python_class(&members, &categories)
            } else {
                fold.close(&members.union(&categories))
            }
        } else {
            members.union(&categories)
        };
        set = set.intersect(self.store.universe());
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
        let mut parts = vec![x; min as usize];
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
