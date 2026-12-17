//! Aggregate and per-rule counters with documented semantics.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::Serialize;

/// Serializable view returned by `GET /stats`.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct StatsSnapshot {
    pub total: u64,
    pub passed: u64,
    pub delayed: u64,
    pub aborted: u64,
    /// Lifetime hit counts keyed by stable rule id; entries survive rule-set
    /// replacement and rule removal (decision D-009).
    pub per_rule_hits: HashMap<String, u64>,
}

/// Process-wide counter registry shared by the data and control planes.
///
/// Counter semantics (confirmed decisions D-004..D-006):
/// - `total`: incremented when the proxy accepts a request, including
///   requests later cancelled by the client;
/// - `passed`: incremented when a request is forwarded to upstream,
///   including requests forwarded after a delay fault;
/// - `delayed`: incremented when a delay fault executes;
/// - `aborted`: incremented when an abort response is returned;
/// - `record_rule_hit`: incremented only when a rule is selected and its
///   action executes.
///
/// All critical sections are synchronous integer operations; no lock is ever
/// held across an await point.
#[derive(Debug, Default)]
pub struct StatsRegistry {
    total: AtomicU64,
    passed: AtomicU64,
    delayed: AtomicU64,
    aborted: AtomicU64,
    per_rule_hits: Mutex<HashMap<String, u64>>,
}

impl StatsRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record_total(&self) {
        self.total.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_passed(&self) {
        self.passed.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_delayed(&self) {
        self.delayed.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_aborted(&self) {
        self.aborted.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_rule_hit(&self, rule_id: &str) {
        let mut hits = self.per_rule_hits.lock().unwrap_or_else(|e| e.into_inner());
        *hits.entry(rule_id.to_string()).or_insert(0) += 1;
    }

    pub fn snapshot(&self) -> StatsSnapshot {
        StatsSnapshot {
            total: self.total.load(Ordering::Relaxed),
            passed: self.passed.load(Ordering::Relaxed),
            delayed: self.delayed.load(Ordering::Relaxed),
            aborted: self.aborted.load(Ordering::Relaxed),
            per_rule_hits: self
                .per_rule_hits
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counters_are_mutually_exclusive_outcomes_plus_total() {
        let stats = StatsRegistry::new();
        // Two requests: one aborted, one delayed then passed.
        stats.record_total();
        stats.record_aborted();
        stats.record_total();
        stats.record_rule_hit("abort-rule");
        stats.record_delayed();
        stats.record_rule_hit("delay-rule");
        stats.record_passed();
        let snap = stats.snapshot();
        assert_eq!(snap.total, 2);
        assert_eq!(snap.aborted, 1);
        assert_eq!(snap.delayed, 1);
        assert_eq!(snap.passed, 1); // delayed request also counts as passed
        assert_eq!(snap.per_rule_hits.get("abort-rule"), Some(&1));
        assert_eq!(snap.per_rule_hits.get("delay-rule"), Some(&1));
    }

    #[test]
    fn hits_survive_ruleset_replacement() {
        let stats = StatsRegistry::new();
        stats.record_rule_hit("old-rule");
        // Simulate ruleset swap: counters are not tied to rule lifetime.
        stats.record_rule_hit("new-rule");
        let snap = stats.snapshot();
        assert_eq!(snap.per_rule_hits.get("old-rule"), Some(&1));
        assert_eq!(snap.per_rule_hits.get("new-rule"), Some(&1));
    }

    #[test]
    fn concurrent_counters_do_not_lose_updates() {
        let stats = std::sync::Arc::new(StatsRegistry::new());
        let handles: Vec<_> = (0..8)
            .map(|_| {
                let stats = stats.clone();
                std::thread::spawn(move || {
                    for _ in 0..1_000 {
                        stats.record_total();
                        stats.record_passed();
                        stats.record_rule_hit("shared");
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().expect("worker thread");
        }
        let snap = stats.snapshot();
        assert_eq!(snap.total, 8_000);
        assert_eq!(snap.passed, 8_000);
        assert_eq!(snap.per_rule_hits.get("shared"), Some(&8_000));
    }
}
