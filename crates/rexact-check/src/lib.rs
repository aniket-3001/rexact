//! Independent checker for certificates and witnesses.
//!
//! Contract: consumes the documented serialisation only. INVARIANT (NFR-M01,
//! architecture "Independence rule"): this crate must never depend on another
//! project crate, so a bug in the engine cannot be mirrored here. Enforced by
//! `scripts/check_independence.py` in `make test`.
