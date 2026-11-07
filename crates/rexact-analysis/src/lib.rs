//! Analyses over compiled patterns: equivalence and the other decision
//! queries with evidence, and witness generation.
//!
//! Design note: depends on `rexact-core` for the engine and on `rexact-check`
//! only to re-verify evidence before returning it (RULE-03). Every function
//! returns typed results; nothing prints.
//!
//! ```
//! use rexact_analysis::{equiv, EquivOutcome, Options};
//! use rexact_syntax::{Dialect, Flags, Pattern};
//!
//! let a = Pattern::parse("(a|b)*", Dialect::Ecma, Flags::none()).unwrap();
//! let b = Pattern::parse("(a*b*)*", Dialect::Ecma, Flags::none()).unwrap();
//! let r = equiv(&a, &b, &Options::default()).unwrap();
//! assert!(matches!(r.outcome, EquivOutcome::Equivalent(_)));
//!
//! let c = Pattern::parse("(ab|a)(c|bc)", Dialect::Ecma, Flags::none()).unwrap();
//! let d = Pattern::parse("a(bc|c)", Dialect::Ecma, Flags::none()).unwrap();
//! let r = equiv(&c, &d, &Options::default()).unwrap();
//! assert!(matches!(r.outcome, EquivOutcome::NotEquivalent { .. }));
//! ```

pub mod decide;
pub mod dialects;
pub mod display;
pub mod explain;
pub mod lint;
pub mod matchdiff;
pub mod print;
pub mod redos;
pub mod repair;
pub mod setexpr;
pub mod sim;
pub mod synth;
pub mod witness;

pub use decide::{
    compare, disjoint, empty, equiv, equiv_terms, prepare, subset, universal, verify_outcome,
    Certificate, Comparison, Decision, DecisionResult, EquivOutcome, EquivResult, Options,
    Prepared, Relation, Side,
};
pub use display::Witness;
pub use setexpr::{parse_set_expr, Expr, Source};
