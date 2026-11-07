//! Dialect parsers, flags, support-matrix data and the error catalogue.
//!
//! Design note: depends on no other project crate. Failure modes are expressed
//! only through [`error::ErrorCode`], one variant per catalogue entry.

pub mod ast;
pub mod dialect;
pub mod error;
pub mod flags;
mod java;
pub mod locate;
pub mod matrix;
pub mod parser;
mod parser_pcre;
mod parser_re2;

pub use dialect::Dialect;
pub use flags::Flags;
pub use parser::{ParseLimits, Pattern};
