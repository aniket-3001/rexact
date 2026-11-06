//! Dialect parsers, flags, support-matrix data and the error catalogue.
//!
//! Design note: depends on no other project crate. Failure modes are expressed
//! only through [`error::ErrorCode`], one variant per catalogue entry.

pub mod error;
