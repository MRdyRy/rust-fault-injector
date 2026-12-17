//! Transport-agnostic domain for the Rust Fault Injector sidecar.
//!
//! This crate owns the rule schema, validation, deterministic evaluation,
//! randomness seam, statistics contracts, and rule-snapshot publication.
//! It must not depend on any HTTP framework or transport type.

pub mod eval;
pub mod rng;
pub mod rule;
pub mod stats;
pub mod store;

pub use eval::{Decision, MatchContext, RngSource};
pub use rng::SeededRng;
pub use rule::{
    Action, HeaderPredicate, MAX_ABORT_BODY_BYTES, MAX_DELAY_MS, MAX_RULES, Rule, RuleMatch,
    RuleSetInput, ValidatedRuleset,
};
pub use stats::{StatsRegistry, StatsSnapshot};
pub use store::RuleStore;
