//! Set expressions over patterns (FR-C12) and the [`Source`] abstraction that
//! lets every analysis accept either a single pattern or an expression.
//!
//! Grammar (whitespace between tokens is ignored):
//!
//! ```text
//! expr  := inter (('|' | '-') inter)*      union / difference, left-associative
//! inter := unary ('&' unary)*              intersection
//! unary := '!' unary | atom                complement
//! atom  := '(' expr ')' | '/' regex '/' flags? | WORD
//! ```
//!
//! An operand is a `/regex/flags` literal, or a bare word of letters, digits and
//! underscores read as a literal pattern (so `(a&!a)` is the empty set).
//! Contract: operands are lowered in the same store and alphabet as every
//! other pattern; complement is relative to all strings over the alphabet.

use crate::decide::Options;
use rexact_core::term::{TermId, TermStore};
use rexact_core::{lower_into, Alphabet, Limits, Mode};
use rexact_syntax::error::{ErrorCode, RexactError};
use rexact_syntax::{Dialect, Flags, Pattern};

/// Anything that can be lowered to a term in a shared store.
pub trait Source {
    /// Default alphabet of each pattern involved.
    fn alphabets(&self) -> Vec<Alphabet>;
    /// Lower into `store` (created with `alphabet.universe()`).
    fn lower(
        &self,
        store: &mut TermStore,
        alphabet: Alphabet,
        mode: Mode,
        limits: &Limits,
    ) -> Result<TermId, RexactError>;
    /// Notes to show with results (ignored flags and similar).
    fn notes(&self) -> Vec<String>;
}

impl Source for Pattern {
    fn alphabets(&self) -> Vec<Alphabet> {
        vec![Alphabet::default_for(self.dialect, self.flags)]
    }
    fn lower(
        &self,
        store: &mut TermStore,
        alphabet: Alphabet,
        mode: Mode,
        limits: &Limits,
    ) -> Result<TermId, RexactError> {
        lower_into(store, self, alphabet, mode, limits)
    }
    fn notes(&self) -> Vec<String> {
        self.notes.clone()
    }
}

/// A parsed set expression.
#[derive(Debug, Clone)]
pub enum Expr {
    /// One pattern.
    Pat(Box<Pattern>),
    /// Complement.
    Not(Box<Expr>),
    /// Intersection.
    And(Box<Expr>, Box<Expr>),
    /// Union.
    Or(Box<Expr>, Box<Expr>),
    /// Difference `A - B` = `A & !B`.
    Diff(Box<Expr>, Box<Expr>),
}

impl Source for Expr {
    fn alphabets(&self) -> Vec<Alphabet> {
        match self {
            Expr::Pat(p) => p.alphabets(),
            Expr::Not(x) => x.alphabets(),
            Expr::And(a, b) | Expr::Or(a, b) | Expr::Diff(a, b) => {
                let mut v = a.alphabets();
                v.extend(b.alphabets());
                v
            }
        }
    }
    fn lower(
        &self,
        store: &mut TermStore,
        alphabet: Alphabet,
        mode: Mode,
        limits: &Limits,
    ) -> Result<TermId, RexactError> {
        Ok(match self {
            Expr::Pat(p) => lower_into(store, p, alphabet, mode, limits)?,
            Expr::Not(x) => {
                let t = x.lower(store, alphabet, mode, limits)?;
                store.not(t)
            }
            Expr::And(a, b) => {
                let (x, y) = (
                    a.lower(store, alphabet, mode, limits)?,
                    b.lower(store, alphabet, mode, limits)?,
                );
                store.inter(&[x, y])
            }
            Expr::Or(a, b) => {
                let (x, y) = (
                    a.lower(store, alphabet, mode, limits)?,
                    b.lower(store, alphabet, mode, limits)?,
                );
                store.union(&[x, y])
            }
            Expr::Diff(a, b) => {
                let (x, y) = (
                    a.lower(store, alphabet, mode, limits)?,
                    b.lower(store, alphabet, mode, limits)?,
                );
                let ny = store.not(y);
                store.inter(&[x, ny])
            }
        })
    }
    fn notes(&self) -> Vec<String> {
        match self {
            Expr::Pat(p) => p.notes(),
            Expr::Not(x) => x.notes(),
            Expr::And(a, b) | Expr::Or(a, b) | Expr::Diff(a, b) => {
                let mut v = a.notes();
                v.extend(b.notes());
                v
            }
        }
    }
}

struct P<'a> {
    c: Vec<char>,
    i: usize,
    dialect: Dialect,
    flags: Flags,
    depth: u32,
    _src: &'a str,
}

fn err(code: ErrorCode, c: &[char], at: usize, why: &str) -> RexactError {
    let mut e = RexactError::new(code);
    e.detail = Some(format!("set expression: {why}"));
    e.position = Some(rexact_syntax::locate::locate(c, at));
    e
}

/// Parse a set expression. Each operand uses `dialect` and `flags`.
pub fn parse_set_expr(text: &str, dialect: Dialect, flags: Flags) -> Result<Expr, RexactError> {
    let mut p = P {
        c: text.chars().collect(),
        i: 0,
        dialect,
        flags,
        depth: 0,
        _src: text,
    };
    let e = p.union()?;
    p.ws();
    if p.i < p.c.len() {
        return Err(err(ErrorCode::P001, &p.c, p.i, "unexpected character"));
    }
    Ok(e)
}

impl P<'_> {
    fn ws(&mut self) {
        while self.c.get(self.i).is_some_and(|c| c.is_whitespace()) {
            self.i += 1;
        }
    }
    fn peek(&mut self) -> Option<char> {
        self.ws();
        self.c.get(self.i).copied()
    }
    fn union(&mut self) -> Result<Expr, RexactError> {
        let mut left = self.inter()?;
        loop {
            match self.peek() {
                Some('|') => {
                    self.i += 1;
                    let r = self.inter()?;
                    left = Expr::Or(Box::new(left), Box::new(r));
                }
                Some('-') => {
                    self.i += 1;
                    let r = self.inter()?;
                    left = Expr::Diff(Box::new(left), Box::new(r));
                }
                _ => return Ok(left),
            }
        }
    }
    fn inter(&mut self) -> Result<Expr, RexactError> {
        let mut left = self.unary()?;
        while self.peek() == Some('&') {
            self.i += 1;
            let r = self.unary()?;
            left = Expr::And(Box::new(left), Box::new(r));
        }
        Ok(left)
    }
    fn unary(&mut self) -> Result<Expr, RexactError> {
        self.depth += 1;
        if self.depth > 100 {
            return Err(err(ErrorCode::L006, &self.c, self.i, "nesting too deep"));
        }
        let r = match self.peek() {
            Some('!') => {
                self.i += 1;
                Ok(Expr::Not(Box::new(self.unary()?)))
            }
            Some('(') => {
                let open = self.i;
                self.i += 1;
                let e = self.union()?;
                if self.peek() != Some(')') {
                    return Err(err(ErrorCode::P007, &self.c, open, "unclosed '('"));
                }
                self.i += 1;
                Ok(e)
            }
            Some('/') => self.literal(),
            Some(c) if c.is_alphanumeric() || c == '_' => {
                let start = self.i;
                while self
                    .c
                    .get(self.i)
                    .is_some_and(|c| c.is_alphanumeric() || *c == '_')
                {
                    self.i += 1;
                }
                let word: String = self.c[start..self.i].iter().collect();
                self.operand(&word, start)
            }
            _ => Err(err(
                ErrorCode::P001,
                &self.c,
                self.i,
                "expected an operand: /regex/, a bare word, '(' or '!'",
            )),
        };
        self.depth -= 1;
        r
    }
    fn literal(&mut self) -> Result<Expr, RexactError> {
        let start = self.i;
        self.i += 1; // opening '/'
        let mut in_class = false;
        loop {
            match self.c.get(self.i) {
                None => {
                    return Err(err(
                        ErrorCode::P010,
                        &self.c,
                        start,
                        "unterminated /regex/ literal",
                    ))
                }
                Some('\\') => self.i += 2,
                Some('[') => {
                    in_class = true;
                    self.i += 1;
                }
                Some(']') => {
                    in_class = false;
                    self.i += 1;
                }
                Some('/') if !in_class => break,
                Some(_) => self.i += 1,
            }
        }
        self.i += 1; // closing '/'
        while self.c.get(self.i).is_some_and(|c| c.is_ascii_alphabetic()) {
            self.i += 1;
        }
        let text: String = self.c[start..self.i].iter().collect();
        let mut pat = Pattern::parse_literal(&text, self.dialect).map_err(|mut e| {
            if e.position.is_some() {
                e.detail = Some(format!(
                    "{} (in operand starting at column {})",
                    e.detail.unwrap_or_default(),
                    start + 1
                ));
            }
            e
        })?;
        // Flags given with -f apply to every operand as well.
        if self.flags != Flags::none() {
            pat = Pattern::parse(&pat.source, self.dialect, pat.flags.union(self.flags))?;
        }
        Ok(Expr::Pat(Box::new(pat)))
    }
    fn operand(&mut self, word: &str, _at: usize) -> Result<Expr, RexactError> {
        Ok(Expr::Pat(Box::new(Pattern::parse(
            word,
            self.dialect,
            self.flags,
        )?)))
    }
}

/// Convenience: options-aware parse used by the command line.
pub fn expr_or_pattern(
    text: &str,
    as_expr: bool,
    dialect: Dialect,
    flags: Flags,
) -> Result<Box<dyn Source>, RexactError> {
    if as_expr {
        Ok(Box::new(parse_set_expr(text, dialect, flags)?))
    } else {
        Ok(Box::new(Pattern::parse(text, dialect, flags)?))
    }
}

#[allow(dead_code)]
fn _uses(_: &Options) {}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    fn shape(e: &Expr) -> String {
        match e {
            Expr::Pat(p) => p.source.clone(),
            Expr::Not(x) => format!("!{}", shape(x)),
            Expr::And(a, b) => format!("({} & {})", shape(a), shape(b)),
            Expr::Or(a, b) => format!("({} | {})", shape(a), shape(b)),
            Expr::Diff(a, b) => format!("({} - {})", shape(a), shape(b)),
        }
    }
    fn parse(t: &str) -> Result<Expr, RexactError> {
        parse_set_expr(t, Dialect::Ecma, Flags::none())
    }

    #[test]
    fn precedence_and_associativity() {
        assert_eq!(shape(&parse("a | b & c").unwrap()), "(a | (b & c))");
        assert_eq!(shape(&parse("a - b - c").unwrap()), "((a - b) - c)");
        assert_eq!(shape(&parse("!a & b").unwrap()), "(!a & b)");
        assert_eq!(shape(&parse("(a | b) & !c").unwrap()), "((a | b) & !c)");
    }

    #[test]
    fn regex_literals_may_contain_operators_and_slashes_in_classes() {
        assert_eq!(shape(&parse("/a|b/ & /[/]x/").unwrap()), "(a|b & [/]x)");
        assert_eq!(shape(&parse(r"/a\/b/ - /c/i").unwrap()), r"(a\/b - c)");
    }

    #[test]
    fn errors_have_codes_and_positions() {
        assert_eq!(parse("(a & b").unwrap_err().kind, ErrorCode::P007);
        assert_eq!(parse("a &").unwrap_err().kind, ErrorCode::P001);
        assert_eq!(parse("/a").unwrap_err().kind, ErrorCode::P010);
        assert_eq!(parse("a b").unwrap_err().kind, ErrorCode::P001);
        assert_eq!(parse("/(/").unwrap_err().kind, ErrorCode::P007);
        let e = parse("a & )").unwrap_err();
        assert_eq!(e.position, Some((1, 5)));
    }

    #[test]
    fn deep_nesting_is_limited() {
        let t = format!("{}a{}", "(".repeat(5000), ")".repeat(5000));
        assert_eq!(parse(&t).unwrap_err().kind, ErrorCode::L006);
        let t = "!".repeat(5000) + "a";
        assert_eq!(parse(&t).unwrap_err().kind, ErrorCode::L006);
    }
}
