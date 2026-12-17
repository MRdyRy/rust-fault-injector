//! Snapshot publication for live rule updates.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

use crate::rng::SeededRng;
use crate::rule::{RuleSetInput, ValidatedRuleset};

/// Holds the active rule snapshot and per-request RNG seeds.
///
/// Publication contract: readers clone one `Arc<ValidatedRuleset>` under a
/// short read lock and release it before any await point, so every request
/// observes one coherent snapshot and updates apply atomically. Validation of
/// a replacement happens fully before the swap; a failed update leaves the
/// previous snapshot active.
#[derive(Debug)]
pub struct RuleStore {
    inner: RwLock<Arc<ValidatedRuleset>>,
    seed: AtomicU64,
}

impl RuleStore {
    pub fn new(initial: ValidatedRuleset, rng_seed: u64) -> Self {
        Self {
            inner: RwLock::new(Arc::new(initial)),
            seed: AtomicU64::new(rng_seed),
        }
    }

    /// The active snapshot. Clone the `Arc` and drop the guard immediately.
    pub fn snapshot(&self) -> Arc<ValidatedRuleset> {
        self.inner.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Replace the active snapshot wholesale. Returns the retired snapshot.
    pub fn replace(&self, next: ValidatedRuleset) -> Arc<ValidatedRuleset> {
        let mut guard = self.inner.write().unwrap_or_else(|e| e.into_inner());
        std::mem::replace(&mut *guard, Arc::new(next))
    }

    /// Validate a full candidate set without publishing it.
    pub fn validate(
        input: &RuleSetInput,
    ) -> Result<ValidatedRuleset, Vec<crate::rule::RuleProblem>> {
        ValidatedRuleset::validate(input)
    }

    /// A fresh RNG for one request evaluation, seeded from a monotonic
    /// counter so runs are reproducible from a fixed base seed.
    pub fn next_rng(&self) -> SeededRng {
        let seed = self.seed.fetch_add(1, Ordering::Relaxed);
        SeededRng::new(seed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eval::RngSource;
    use crate::rule::{Action, Rule};

    fn one_rule(id: &str, priority: i64) -> Rule {
        Rule {
            id: id.to_string(),
            name: None,
            enabled: true,
            priority,
            probability: 1.0,
            r#match: Default::default(),
            action: Action::Delay {
                fixed_ms: 1,
                jitter_ms: 0,
            },
            decl_index: 0,
        }
    }

    fn ruleset(ids: &[&str]) -> ValidatedRuleset {
        let rules: Vec<Rule> = ids.iter().map(|id| one_rule(id, 1)).collect();
        ValidatedRuleset::validate(&RuleSetInput { rules }).unwrap()
    }

    #[test]
    fn replace_swaps_the_whole_set_atomically() {
        let store = RuleStore::new(ruleset(&["a", "b"]), 0);
        let before = store.snapshot();
        store.replace(ruleset(&["c"]));
        let after = store.snapshot();
        assert_eq!(before.ordered().len(), 2);
        assert_eq!(after.ordered().len(), 1);
        assert_eq!(after.ordered()[0].id, "c");
        // The retired snapshot stays coherent for anyone still holding it.
        assert_eq!(
            before
                .ordered()
                .iter()
                .map(|r| r.id.clone())
                .collect::<Vec<_>>(),
            vec!["a", "b"]
        );
    }

    #[test]
    fn validation_failure_keeps_prior_set() {
        let store = RuleStore::new(ruleset(&["a"]), 0);
        let bad = RuleSetInput {
            rules: vec![one_rule("a", 1), one_rule("a", 2)],
        };
        assert!(RuleStore::validate(&bad).is_err());
        assert_eq!(store.snapshot().ordered().len(), 1);
    }

    #[test]
    fn per_request_rng_seeds_are_monotonic_from_base() {
        let store = RuleStore::new(ruleset(&[]), 100);
        let mut seen = Vec::new();
        for _ in 0..3 {
            // Distinct seeds are observable through distinct first draws.
            let mut rng = store.next_rng();
            seen.push(rng.next_unit());
        }
        assert!(seen.windows(2).all(|w| w[0] != w[1]));
    }
}
