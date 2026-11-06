//! Language engine: symbol classes, terms, derivatives, automata, matching.
//!
//! Design note: pattern syntax trees are lowered to normalised extended
//! regular-expression terms ([`term`]); a lazily explored derivative automaton
//! ([`dfa`]) answers matching in linear time and minimises to a canonical form
//! whose hash is the language fingerprint. Everything is bounded by
//! [`limits`].

pub mod alphabet;
pub mod casefold;
pub mod charset;
pub mod dfa;
pub mod language;
pub mod limits;
mod lower;
pub mod resolved;
pub mod sha256;
pub mod term;

pub use alphabet::Alphabet;
pub use language::{
    fingerprint_term, lower_into, minimal_of_term, resolve, Language, Mode, Resolved,
};
pub use limits::{Budget, Limits};
