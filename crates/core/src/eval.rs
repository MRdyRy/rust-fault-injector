//! Deterministic rule evaluation.

use crate::rule::{Action, Rule, ValidatedRuleset};

/// Read-only view of a request as seen by the domain. Implemented by the
/// transport adapter (the proxy), keeping core free of HTTP types.
pub trait MatchContext {
    /// Request method, e.g. `GET`.
    fn method(&self) -> &str;
    /// Request path without query, e.g. `/api/users`.
    fn path(&self) -> &str;
    /// True when the request has a header `name` (case-insensitive) whose
    /// value is exactly `value`.
    fn header_equals(&self, name: &str, value: &str) -> bool;
}

/// Randomness seam. Production uses [`crate::rng::SeededRng`]; tests may
/// provide fixed sequences.
pub trait RngSource {
    /// Uniform in `[0.0, 1.0)`.
    fn next_unit(&mut self) -> f64;
    /// Uniform integer in `[0, bound_exclusive)`; callers pass `jitter_ms + 1`
    /// for the inclusive jitter range.
    fn below(&mut self, bound_exclusive: u64) -> u64;
}

/// The outcome of rule evaluation for one request.
#[derive(Debug, Clone, PartialEq)]
pub enum Decision {
    PassThrough,
    Delay {
        rule_id: String,
        delay_ms: u64,
    },
    Abort {
        rule_id: String,
        status: u16,
        body: Option<String>,
    },
}

fn rule_matches(rule: &Rule, ctx: &dyn MatchContext) -> bool {
    let m = &rule.r#match;
    if let Some(method) = &m.method
        && !ctx.method().eq_ignore_ascii_case(method)
    {
        return false;
    }
    if let Some(exact) = &m.path_exact
        && ctx.path() != exact
    {
        return false;
    }
    if let Some(prefix) = &m.path_prefix {
        // An empty prefix matches every path.
        if !prefix.is_empty() && !ctx.path().starts_with(prefix.as_str()) {
            return false;
        }
    }
    for predicate in &m.headers {
        if !ctx.header_equals(&predicate.name, &predicate.value) {
            return false;
        }
    }
    true
}

/// Evaluate the ordered ruleset against one request.
///
/// Semantics (confirmed decisions D-001..D-003):
/// - rules are visited in priority-descending order with declaration
///   tie-break;
/// - disabled rules are skipped;
/// - the first rule whose predicates match and whose probability draw
///   succeeds is selected; probability misses fall through to the next rule;
/// - at most one fault applies per request.
pub fn evaluate(
    ruleset: &ValidatedRuleset,
    ctx: &dyn MatchContext,
    rng: &mut dyn RngSource,
) -> Decision {
    for rule in ruleset.ordered() {
        if !rule.enabled {
            continue;
        }
        if !rule_matches(rule, ctx) {
            continue;
        }
        if rng.next_unit() >= rule.probability {
            continue;
        }
        return match &rule.action {
            Action::Delay {
                fixed_ms,
                jitter_ms,
            } => Decision::Delay {
                rule_id: rule.id.clone(),
                delay_ms: fixed_ms.saturating_add(rng.below(jitter_ms.saturating_add(1))),
            },
            Action::AbortHttp { status, body } => Decision::Abort {
                rule_id: rule.id.clone(),
                status: *status,
                body: body.clone(),
            },
        };
    }
    Decision::PassThrough
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::SeededRng;
    use crate::rule::{HeaderPredicate, RuleMatch, RuleSetInput};
    use std::collections::HashMap;

    struct Ctx {
        method: &'static str,
        path: &'static str,
        headers: HashMap<&'static str, &'static str>,
    }

    impl MatchContext for Ctx {
        fn method(&self) -> &str {
            self.method
        }
        fn path(&self) -> &str {
            self.path
        }
        fn header_equals(&self, name: &str, value: &str) -> bool {
            self.headers
                .iter()
                .any(|(k, v)| k.eq_ignore_ascii_case(name) && *v == value)
        }
    }

    fn ctx(method: &'static str, path: &'static str) -> Ctx {
        Ctx {
            method,
            path,
            headers: HashMap::new(),
        }
    }

    fn ruleset(rules: Vec<Rule>) -> ValidatedRuleset {
        ValidatedRuleset::validate(&RuleSetInput { rules }).unwrap()
    }

    fn delay_rule(id: &str, priority: i64, probability: f64, m: RuleMatch) -> Rule {
        Rule {
            id: id.to_string(),
            name: None,
            enabled: true,
            priority,
            probability,
            r#match: m,
            action: Action::Delay {
                fixed_ms: 100,
                jitter_ms: 0,
            },
            decl_index: 0,
        }
    }

    fn abort_rule(id: &str, priority: i64, probability: f64, m: RuleMatch) -> Rule {
        Rule {
            id: id.to_string(),
            name: None,
            enabled: true,
            priority,
            probability,
            r#match: m,
            action: Action::AbortHttp {
                status: 503,
                body: Some("no".into()),
            },
            decl_index: 0,
        }
    }

    #[test]
    fn passthrough_without_rules() {
        let set = ruleset(vec![]);
        let mut rng = SeededRng::new(1);
        assert_eq!(
            evaluate(&set, &ctx("GET", "/"), &mut rng),
            Decision::PassThrough
        );
    }

    #[test]
    fn selects_first_matching_rule_in_priority_order() {
        let set = ruleset(vec![
            abort_rule("low", 1, 1.0, RuleMatch::default()),
            delay_rule("high", 9, 1.0, RuleMatch::default()),
        ]);
        let mut rng = SeededRng::new(1);
        match evaluate(&set, &ctx("GET", "/x"), &mut rng) {
            Decision::Delay { rule_id, delay_ms } => {
                assert_eq!(rule_id, "high");
                assert_eq!(delay_ms, 100);
            }
            other => panic!("unexpected decision: {other:?}"),
        }
    }

    #[test]
    fn skips_disabled_rules() {
        let mut disabled = abort_rule("off", 9, 1.0, RuleMatch::default());
        disabled.enabled = false;
        let set = ruleset(vec![
            disabled,
            delay_rule("on", 1, 1.0, RuleMatch::default()),
        ]);
        let mut rng = SeededRng::new(1);
        match evaluate(&set, &ctx("GET", "/"), &mut rng) {
            Decision::Delay { rule_id, .. } => assert_eq!(rule_id, "on"),
            other => panic!("unexpected decision: {other:?}"),
        }
    }

    #[test]
    fn method_predicate_holds_case_insensitively() {
        let m = RuleMatch {
            method: Some("get".into()),
            ..Default::default()
        };
        let set = ruleset(vec![delay_rule("m", 1, 1.0, m)]);
        let mut rng = SeededRng::new(1);
        assert!(matches!(
            evaluate(&set, &ctx("GET", "/"), &mut rng),
            Decision::Delay { .. }
        ));
    }

    #[test]
    fn path_exact_excludes_query() {
        let m = RuleMatch {
            path_exact: Some("/api".into()),
            ..Default::default()
        };
        let set = ruleset(vec![delay_rule("p", 1, 1.0, m)]);
        let mut rng = SeededRng::new(1);
        assert!(matches!(
            evaluate(&set, &ctx("GET", "/api"), &mut rng),
            Decision::Delay { .. }
        ));
        let mut rng = SeededRng::new(1);
        assert_eq!(
            evaluate(&set, &ctx("GET", "/api?x=1"), &mut rng),
            Decision::PassThrough
        );
    }

    #[test]
    fn path_prefix_matches_prefix_and_empty_prefix_matches_all() {
        let m = RuleMatch {
            path_prefix: Some("/api/".into()),
            ..Default::default()
        };
        let set = ruleset(vec![delay_rule("pp", 1, 1.0, m)]);
        let mut rng = SeededRng::new(1);
        assert!(matches!(
            evaluate(&set, &ctx("GET", "/api/users"), &mut rng),
            Decision::Delay { .. }
        ));
        let mut rng = SeededRng::new(1);
        assert_eq!(
            evaluate(&set, &ctx("GET", "/other"), &mut rng),
            Decision::PassThrough
        );

        let all = RuleMatch {
            path_prefix: Some(String::new()),
            ..Default::default()
        };
        let set_all = ruleset(vec![delay_rule("all", 1, 1.0, all)]);
        let mut rng = SeededRng::new(1);
        assert!(matches!(
            evaluate(&set_all, &ctx("POST", "/anything"), &mut rng),
            Decision::Delay { .. }
        ));
    }

    #[test]
    fn header_predicate_is_case_insensitive_name_exact_value() {
        let mut rule = delay_rule("h", 1, 1.0, RuleMatch::default());
        rule.r#match.headers = vec![HeaderPredicate {
            name: "X-TRACE-ID".into(),
            value: "abc".into(),
        }];
        let set = ruleset(vec![rule]);

        let mut c = ctx("GET", "/");
        c.headers.insert("x-trace-id", "abc");
        let mut rng = SeededRng::new(1);
        assert!(matches!(
            evaluate(&set, &c, &mut rng),
            Decision::Delay { .. }
        ));

        // Wrong value must not match.
        let mut c = ctx("GET", "/");
        c.headers.insert("X-Trace-Id", "abd");
        let mut rng = SeededRng::new(1);
        assert_eq!(evaluate(&set, &c, &mut rng), Decision::PassThrough);

        // Missing header must not match.
        let mut rng = SeededRng::new(1);
        assert_eq!(
            evaluate(&set, &ctx("GET", "/"), &mut rng),
            Decision::PassThrough
        );
    }

    #[test]
    fn probability_zero_never_selects_and_one_always_selects() {
        let zero = ruleset(vec![delay_rule("z", 1, 0.0, RuleMatch::default())]);
        let mut rng = SeededRng::new(7);
        for _ in 0..100 {
            assert_eq!(
                evaluate(&zero, &ctx("GET", "/"), &mut rng),
                Decision::PassThrough
            );
        }

        let one = ruleset(vec![delay_rule("o", 1, 1.0, RuleMatch::default())]);
        let mut rng = SeededRng::new(7);
        for _ in 0..100 {
            assert!(matches!(
                evaluate(&one, &ctx("GET", "/"), &mut rng),
                Decision::Delay { .. }
            ));
        }
    }

    #[test]
    fn probability_miss_falls_through_to_next_rule() {
        let set = ruleset(vec![
            delay_rule("misses", 9, 0.0, RuleMatch::default()),
            abort_rule("fallback", 1, 1.0, RuleMatch::default()),
        ]);
        let mut rng = SeededRng::new(3);
        match evaluate(&set, &ctx("GET", "/"), &mut rng) {
            Decision::Abort {
                rule_id, status, ..
            } => {
                assert_eq!(rule_id, "fallback");
                assert_eq!(status, 503);
            }
            other => panic!("unexpected decision: {other:?}"),
        }
    }

    #[test]
    fn delay_jitter_stays_within_fixed_plus_jitter() {
        let mut rule = delay_rule("j", 1, 1.0, RuleMatch::default());
        rule.action = Action::Delay {
            fixed_ms: 10,
            jitter_ms: 20,
        };
        let set = ruleset(vec![rule]);
        let mut rng = SeededRng::new(11);
        for _ in 0..1_000 {
            match evaluate(&set, &ctx("GET", "/"), &mut rng) {
                Decision::Delay { delay_ms, .. } => assert!((10..=30).contains(&delay_ms)),
                other => panic!("unexpected decision: {other:?}"),
            }
        }
    }

    #[test]
    fn fixed_seed_probability_half_is_within_band() {
        let set = ruleset(vec![delay_rule("s", 1, 0.5, RuleMatch::default())]);
        let mut rng = SeededRng::new(0);
        let mut hits = 0u32;
        for _ in 0..1_000 {
            if matches!(
                evaluate(&set, &ctx("GET", "/"), &mut rng),
                Decision::Delay { .. }
            ) {
                hits += 1;
            }
        }
        assert!(
            (450..=550).contains(&hits),
            "selection count {hits} outside 45%-55% band"
        );

        let mut rng = SeededRng::new(987_654_321);
        let mut hits = 0u32;
        for _ in 0..1_000 {
            if matches!(
                evaluate(&set, &ctx("GET", "/"), &mut rng),
                Decision::Delay { .. }
            ) {
                hits += 1;
            }
        }
        assert!(
            (400..=600).contains(&hits),
            "second seed outside sanity band"
        );
    }
}
