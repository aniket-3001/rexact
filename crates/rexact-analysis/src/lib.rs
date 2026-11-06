//! Analyses over compiled patterns: equivalence and the other decision
//! queries with evidence, and witness generation.
//!
//! Design note: depends on `rexact-core` for the engine and on `rexact-check`
//! only to re-verify evidence before returning it (RULE-03). Every function
//! returns typed results; nothing prints.

pub mod decide;
pub mod dialects;
pub mod display;
pub mod explain;
pub mod lint;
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
