//! Extended regular-expression terms with Brzozowski derivatives
//! (architecture section 3, FR-B01, FR-B02).
//!
//! Contract: terms live in a [`TermStore`] that interns them, so equal terms
//! share one [`TermId`]. Smart constructors keep terms normalised: unions and
//! intersections are flattened, sorted and de-duplicated, concatenation is
//! right-nested, `Empty`/`Epsilon` are absorbed, and `Star(Star(x)) = Star(x)`,
//! `Not(Not(x)) = x`. Derivatives of normalised terms stay inside a finite set,
//! which is what makes the automaton construction terminate.
//!
//! Invariants: every `Class` set is non-empty and a subset of the universe;
//! `Not` complements relative to `universe*`. Assertions (anchors, word
//! boundaries) are deliberately absent until milestone M6.
//!
//! Failure modes: constructors are total and never panic. Their cost is
//! bounded by the inputs; callers bound the *number* of terms through the
//! limits manager.

use crate::charset::{refine_all, CharSet};
use std::collections::HashMap;
use std::sync::Arc;

/// Handle to an interned term.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct TermId(u32);

impl TermId {
    /// Dense index, for tables keyed by term.
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// Shape of a term.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum TermKind {
    /// The empty language.
    Empty,
    /// Only the empty string.
    Epsilon,
    /// One symbol from a non-empty set.
    Class(CharSet),
    /// Concatenation; the left side is never itself a `Concat`.
    Concat(TermId, TermId),
    /// Union of at least two distinct, sorted, non-`Union` terms.
    Union(Arc<[TermId]>),
    /// Kleene star.
    Star(TermId),
    /// Intersection of at least two distinct, sorted, non-`Inter` terms.
    Inter(Arc<[TermId]>),
    /// Complement relative to all strings over the universe.
    Not(TermId),
}

struct Node {
    kind: TermKind,
    nullable: bool,
}

/// Interning store and derivative engine.
pub struct TermStore {
    nodes: Vec<Node>,
    index: HashMap<TermKind, TermId>,
    universe: CharSet,
    empty: TermId,
    epsilon: TermId,
    universal: TermId,
    deriv_cache: HashMap<(TermId, u32), TermId>,
    part_cache: HashMap<TermId, Arc<Vec<CharSet>>>,
}

impl TermStore {
    /// New store over the given universe of symbols.
    pub fn new(universe: CharSet) -> Self {
        let mut s = TermStore {
            nodes: Vec::new(),
            index: HashMap::new(),
            universe,
            empty: TermId(0),
            epsilon: TermId(0),
            universal: TermId(0),
            deriv_cache: HashMap::new(),
            part_cache: HashMap::new(),
        };
        s.empty = s.intern(TermKind::Empty);
        s.epsilon = s.intern(TermKind::Epsilon);
        s.universal = s.intern(TermKind::Not(s.empty));
        s
    }

    /// The universe of symbols.
    pub fn universe(&self) -> &CharSet {
        &self.universe
    }
    /// Number of interned terms (used for memory estimates).
    pub fn len(&self) -> usize {
        self.nodes.len()
    }
    /// True when only the three built-in terms exist.
    pub fn is_empty(&self) -> bool {
        self.nodes.len() <= 3
    }
    /// The empty language.
    pub fn empty(&self) -> TermId {
        self.empty
    }
    /// The language containing only the empty string.
    pub fn epsilon(&self) -> TermId {
        self.epsilon
    }
    /// All strings over the universe.
    pub fn universal(&self) -> TermId {
        self.universal
    }
    /// Shape of a term.
    pub fn kind(&self, t: TermId) -> &TermKind {
        &self.nodes[t.index()].kind
    }
    /// Does the term accept the empty string?
    pub fn nullable(&self, t: TermId) -> bool {
        self.nodes[t.index()].nullable
    }

    fn intern(&mut self, kind: TermKind) -> TermId {
        if let Some(&id) = self.index.get(&kind) {
            return id;
        }
        let nullable = match &kind {
            TermKind::Empty | TermKind::Class(_) => false,
            TermKind::Epsilon | TermKind::Star(_) => true,
            TermKind::Concat(a, b) => self.nullable(*a) && self.nullable(*b),
            TermKind::Union(v) => v.iter().any(|&x| self.nullable(x)),
            TermKind::Inter(v) => v.iter().all(|&x| self.nullable(x)),
            TermKind::Not(x) => !self.nullable(*x),
        };
        let id = TermId(self.nodes.len() as u32);
        self.nodes.push(Node {
            kind: kind.clone(),
            nullable,
        });
        self.index.insert(kind, id);
        id
    }

    // ------------------------------------------------------- constructors

    /// One symbol from `set` (restricted to the universe).
    pub fn class(&mut self, set: &CharSet) -> TermId {
        let s = set.intersect(&self.universe);
        if s.is_empty() {
            self.empty
        } else {
            self.intern(TermKind::Class(s))
        }
    }

    /// Any one symbol of the universe.
    pub fn any_symbol(&mut self) -> TermId {
        let u = self.universe.clone();
        self.class(&u)
    }

    /// Concatenation of `factors`, right-nested and normalised. Iterative, so
    /// long chains cannot overflow the stack.
    pub fn concat_all(&mut self, factors: &[TermId]) -> TermId {
        let mut flat: Vec<TermId> = Vec::new();
        for &f in factors {
            if f == self.empty {
                return self.empty;
            }
            let mut cur = f;
            loop {
                match self.kind(cur).clone() {
                    TermKind::Concat(a, b) => {
                        flat.push(a);
                        cur = b;
                    }
                    TermKind::Epsilon => break,
                    _ => {
                        flat.push(cur);
                        break;
                    }
                }
            }
        }
        let mut acc = self.epsilon;
        for &f in flat.iter().rev() {
            acc = if acc == self.epsilon {
                f
            } else {
                self.intern(TermKind::Concat(f, acc))
            };
        }
        acc
    }

    /// Binary concatenation.
    pub fn concat(&mut self, a: TermId, b: TermId) -> TermId {
        self.concat_all(&[a, b])
    }

    /// Union, flattened, sorted and de-duplicated; classes are merged.
    pub fn union(&mut self, items: &[TermId]) -> TermId {
        let mut flat: Vec<TermId> = Vec::new();
        let mut merged = CharSet::empty();
        for &t in items {
            self.collect_union(t, &mut flat, &mut merged);
        }
        if flat.contains(&self.universal) {
            return self.universal;
        }
        if !merged.is_empty() {
            let c = self.class(&merged);
            flat.push(c);
        }
        flat.sort_unstable();
        flat.dedup();
        match flat.len() {
            0 => self.empty,
            1 => flat[0],
            _ => self.intern(TermKind::Union(flat.into())),
        }
    }

    fn collect_union(&self, t: TermId, flat: &mut Vec<TermId>, merged: &mut CharSet) {
        match self.kind(t) {
            TermKind::Empty => {}
            TermKind::Union(v) => {
                for &x in v.iter() {
                    self.collect_union(x, flat, merged);
                }
            }
            TermKind::Class(s) => *merged = merged.union(s),
            _ => flat.push(t),
        }
    }

    /// Intersection, flattened, sorted and de-duplicated; classes are merged.
    pub fn inter(&mut self, items: &[TermId]) -> TermId {
        let mut flat: Vec<TermId> = Vec::new();
        let mut merged: Option<CharSet> = None;
        for &t in items {
            if !self.collect_inter(t, &mut flat, &mut merged) {
                return self.empty;
            }
        }
        if let Some(m) = merged {
            let c = self.class(&m);
            if c == self.empty {
                return self.empty;
            }
            flat.push(c);
        }
        flat.sort_unstable();
        flat.dedup();
        // x & !x is empty.
        for &t in &flat {
            if let TermKind::Not(y) = self.kind(t) {
                if flat.contains(y) {
                    return self.empty;
                }
            }
        }
        match flat.len() {
            0 => self.universal,
            1 => flat[0],
            _ => self.intern(TermKind::Inter(flat.into())),
        }
    }

    /// Returns false when the intersection is certainly empty.
    fn collect_inter(
        &self,
        t: TermId,
        flat: &mut Vec<TermId>,
        merged: &mut Option<CharSet>,
    ) -> bool {
        match self.kind(t) {
            TermKind::Empty => return false,
            TermKind::Inter(v) => {
                for &x in v.iter() {
                    if !self.collect_inter(x, flat, merged) {
                        return false;
                    }
                }
            }
            TermKind::Class(s) => {
                *merged = Some(match merged.take() {
                    Some(m) => m.intersect(s),
                    None => s.clone(),
                });
            }
            _ if t == self.universal => {}
            _ => flat.push(t),
        }
        true
    }

    /// Kleene star.
    pub fn star(&mut self, t: TermId) -> TermId {
        match self.kind(t).clone() {
            TermKind::Empty | TermKind::Epsilon => self.epsilon,
            TermKind::Star(_) => t,
            // (e|x)* = x*: drop epsilon from a union body.
            TermKind::Union(v) if v.contains(&self.epsilon) => {
                let rest: Vec<TermId> = v.iter().copied().filter(|&x| x != self.epsilon).collect();
                let u = self.union(&rest);
                self.star(u)
            }
            _ => self.intern(TermKind::Star(t)),
        }
    }

    /// Complement.
    pub fn not(&mut self, t: TermId) -> TermId {
        match self.kind(t) {
            TermKind::Not(x) => *x,
            _ => self.intern(TermKind::Not(t)),
        }
    }

    /// `x?`
    pub fn opt(&mut self, t: TermId) -> TermId {
        let e = self.epsilon;
        self.union(&[e, t])
    }

    // --------------------------------------------------------- derivatives

    /// Brzozowski derivative of `t` with respect to the symbol `c`.
    ///
    /// Iterative (explicit work stack): terms from counted repetition are
    /// thousands of levels deep, and recursion would overflow the stack
    /// (NFR-R01).
    pub fn deriv(&mut self, t: TermId, c: u32) -> TermId {
        enum Step {
            Enter(TermId),
            Exit(TermId),
        }
        let mut stack = vec![Step::Enter(t)];
        while let Some(step) = stack.pop() {
            match step {
                Step::Enter(x) => {
                    if self.deriv_cache.contains_key(&(x, c)) {
                        continue;
                    }
                    match self.kind(x).clone() {
                        TermKind::Empty | TermKind::Epsilon => {
                            self.deriv_cache.insert((x, c), self.empty);
                        }
                        TermKind::Class(s) => {
                            let r = if s.contains(c) {
                                self.epsilon
                            } else {
                                self.empty
                            };
                            self.deriv_cache.insert((x, c), r);
                        }
                        TermKind::Concat(a, b) => {
                            stack.push(Step::Exit(x));
                            stack.push(Step::Enter(a));
                            if self.nullable(a) {
                                stack.push(Step::Enter(b));
                            }
                        }
                        TermKind::Union(v) | TermKind::Inter(v) => {
                            stack.push(Step::Exit(x));
                            stack.extend(v.iter().map(|&y| Step::Enter(y)));
                        }
                        TermKind::Star(y) | TermKind::Not(y) => {
                            stack.push(Step::Exit(x));
                            stack.push(Step::Enter(y));
                        }
                    }
                }
                Step::Exit(x) => {
                    // Every child was resolved before this frame ran.
                    let d = |s: &Self, y: TermId| s.deriv_cache[&(y, c)];
                    let r = match self.kind(x).clone() {
                        TermKind::Concat(a, b) => {
                            let left = self.concat(d(self, a), b);
                            if self.nullable(a) {
                                let db = d(self, b);
                                self.union(&[left, db])
                            } else {
                                left
                            }
                        }
                        TermKind::Union(v) => {
                            let ds: Vec<TermId> = v.iter().map(|&y| d(self, y)).collect();
                            self.union(&ds)
                        }
                        TermKind::Inter(v) => {
                            let ds: Vec<TermId> = v.iter().map(|&y| d(self, y)).collect();
                            self.inter(&ds)
                        }
                        TermKind::Star(y) => self.concat(d(self, y), x),
                        TermKind::Not(y) => self.not(d(self, y)),
                        // Leaves never push an Exit frame.
                        TermKind::Empty | TermKind::Epsilon | TermKind::Class(_) => self.empty,
                    };
                    self.deriv_cache.insert((x, c), r);
                }
            }
        }
        self.deriv_cache[&(t, c)]
    }

    // ------------------------------------------------------- serialisation

    /// Serialise a term in the documented interchange format shared with the
    /// independent checker: `0` empty, `e` epsilon, `[lo-hi,lo]` hex ranges,
    /// `(. a b)` concatenation, `(| ...)` union, `(& ...)` intersection,
    /// `(* a)` star, `(! a)` complement. Iterative, so deep terms are fine.
    pub fn to_spec(&self, t: TermId) -> String {
        enum Item {
            T(TermId),
            S(&'static str),
        }
        let mut out = String::new();
        let mut stack = vec![Item::T(t)];
        while let Some(item) = stack.pop() {
            match item {
                Item::S(s) => out.push_str(s),
                Item::T(x) => match self.kind(x) {
                    TermKind::Empty => out.push('0'),
                    TermKind::Epsilon => out.push('e'),
                    TermKind::Class(s) => {
                        out.push('[');
                        for (i, &(lo, hi)) in s.ranges().iter().enumerate() {
                            if i > 0 {
                                out.push(',');
                            }
                            if lo == hi {
                                out.push_str(&format!("{lo:X}"));
                            } else {
                                out.push_str(&format!("{lo:X}-{hi:X}"));
                            }
                        }
                        out.push(']');
                    }
                    TermKind::Concat(a, b) => {
                        out.push_str("(. ");
                        stack.push(Item::S(")"));
                        stack.push(Item::T(*b));
                        stack.push(Item::S(" "));
                        stack.push(Item::T(*a));
                    }
                    TermKind::Union(v) | TermKind::Inter(v) => {
                        out.push_str(if matches!(self.kind(x), TermKind::Union(_)) {
                            "(|"
                        } else {
                            "(&"
                        });
                        stack.push(Item::S(")"));
                        for &y in v.iter().rev() {
                            stack.push(Item::T(y));
                            stack.push(Item::S(" "));
                        }
                    }
                    TermKind::Star(y) => {
                        out.push_str("(* ");
                        stack.push(Item::S(")"));
                        stack.push(Item::T(*y));
                    }
                    TermKind::Not(y) => {
                        out.push_str("(! ");
                        stack.push(Item::S(")"));
                        stack.push(Item::T(*y));
                    }
                },
            }
        }
        out
    }

    // ----------------------------------------------------------- partition

    /// Coarsest partition of the universe such that every class set occurring
    /// in `t` is a union of blocks (the term's symbol classes, FR-B02). Blocks
    /// are ordered by smallest member. Derivatives never introduce new sets, so
    /// the partition of the start term serves for the whole automaton.
    /// Iterative for the same reason as [`TermStore::deriv`].
    pub fn partition(&mut self, t: TermId) -> Arc<Vec<CharSet>> {
        enum Step {
            Enter(TermId),
            Exit(TermId),
        }
        let mut stack = vec![Step::Enter(t)];
        while let Some(step) = stack.pop() {
            match step {
                Step::Enter(x) => {
                    if self.part_cache.contains_key(&x) {
                        continue;
                    }
                    match self.kind(x).clone() {
                        TermKind::Empty | TermKind::Epsilon => {
                            let whole = Arc::new(vec![self.universe.clone()]);
                            self.part_cache.insert(x, whole);
                        }
                        TermKind::Class(s) => {
                            let rest = self.universe.difference(&s);
                            let mut v = vec![s];
                            if !rest.is_empty() {
                                v.push(rest);
                            }
                            v.sort_by_key(|b| b.smallest());
                            self.part_cache.insert(x, Arc::new(v));
                        }
                        TermKind::Concat(a, b) => {
                            stack.push(Step::Exit(x));
                            stack.push(Step::Enter(a));
                            stack.push(Step::Enter(b));
                        }
                        TermKind::Union(v) | TermKind::Inter(v) => {
                            stack.push(Step::Exit(x));
                            stack.extend(v.iter().map(|&y| Step::Enter(y)));
                        }
                        TermKind::Star(y) | TermKind::Not(y) => {
                            stack.push(Step::Exit(x));
                            stack.push(Step::Enter(y));
                        }
                    }
                }
                Step::Exit(x) => {
                    let p: Vec<CharSet> = match self.kind(x).clone() {
                        TermKind::Concat(a, b) => {
                            refine_all(&self.part_cache[&a], &self.part_cache[&b])
                        }
                        TermKind::Union(v) | TermKind::Inter(v) => {
                            let mut acc = vec![self.universe.clone()];
                            for y in v.iter() {
                                acc = refine_all(&acc, &self.part_cache[y]);
                            }
                            acc
                        }
                        TermKind::Star(y) | TermKind::Not(y) => (*self.part_cache[&y]).clone(),
                        TermKind::Empty | TermKind::Epsilon | TermKind::Class(_) => {
                            vec![self.universe.clone()]
                        }
                    };
                    self.part_cache.insert(x, Arc::new(p));
                }
            }
        }
        self.part_cache[&t].clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> TermStore {
        TermStore::new(CharSet::range(0, 0x7F))
    }
    fn ch(s: &mut TermStore, c: char) -> TermId {
        s.class(&CharSet::single(c as u32))
    }

    #[test]
    fn interning_gives_one_id_per_term() {
        let mut s = store();
        let (a1, a2) = (ch(&mut s, 'a'), ch(&mut s, 'a'));
        assert_eq!(a1, a2);
    }

    #[test]
    fn normalisation_laws() {
        let mut s = store();
        let (a, b, c) = (ch(&mut s, 'a'), ch(&mut s, 'b'), ch(&mut s, 'c'));
        let (e, z) = (s.epsilon(), s.empty());
        // union: idempotent, commutative, associative, absorbs Empty
        assert_eq!(s.union(&[a, a]), a);
        assert_eq!(s.union(&[a, b]), s.union(&[b, a]));
        let ab = s.union(&[a, b]);
        let bc = s.union(&[b, c]);
        assert_eq!(s.union(&[ab, c]), s.union(&[a, bc]));
        assert_eq!(s.union(&[a, z]), a);
        // concat: identity, annihilator, associativity
        assert_eq!(s.concat(a, e), a);
        assert_eq!(s.concat(e, a), a);
        assert_eq!(s.concat(a, z), z);
        let (x, y) = (s.concat(a, b), s.concat(b, c));
        assert_eq!(s.concat(x, c), s.concat(a, y));
        // star, not
        let sa = s.star(a);
        assert_eq!(s.star(sa), sa);
        assert_eq!(s.star(z), e);
        let na = s.not(a);
        assert_eq!(s.not(na), a);
        let u = s.universal();
        assert_eq!(s.union(&[a, u]), u);
        assert_eq!(s.inter(&[a, u]), a);
        assert_eq!(s.inter(&[a, na]), z);
        // classes merge: a|b is the single class [ab]
        assert!(matches!(s.kind(ab), TermKind::Class(set) if set.count() == 2));
    }

    #[test]
    fn nullable_follows_the_definitions() {
        let mut s = store();
        let a = ch(&mut s, 'a');
        let (e, z) = (s.epsilon(), s.empty());
        let sa = s.star(a);
        let na = s.not(a);
        assert!(!s.nullable(a) && s.nullable(e) && !s.nullable(z) && s.nullable(sa));
        assert!(s.nullable(na)); // "" is not 'a'
        let u = s.universal();
        assert!(s.nullable(u));
    }

    #[test]
    fn derivative_of_a_star_b() {
        let mut s = store();
        let (a, b) = (ch(&mut s, 'a'), ch(&mut s, 'b'));
        let sa = s.star(a);
        let t = s.concat(sa, b); // a*b
        assert_eq!(s.deriv(t, 'a' as u32), t);
        assert_eq!(s.deriv(t, 'b' as u32), s.epsilon());
        assert_eq!(s.deriv(t, 'c' as u32), s.empty());
    }

    #[test]
    fn partition_separates_exactly_what_the_term_distinguishes() {
        let mut s = store();
        let (a, b) = (ch(&mut s, 'a'), ch(&mut s, 'b'));
        let t = s.concat(a, b);
        let p = s.partition(t);
        // {a}, {b}, everything else
        assert_eq!(p.len(), 3);
        assert_eq!(p.iter().map(|x| x.count()).sum::<u64>(), 128);
    }

    #[test]
    fn long_concat_chain_does_not_recurse() {
        let mut s = store();
        let a = ch(&mut s, 'a');
        let t = s.concat_all(&vec![a; 100_000]);
        assert!(!s.nullable(t));
    }
}
