//! Rule schema, validation, and the validated (ordered) ruleset.

use std::collections::HashSet;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

/// Upper bound for a single delay component and for the total delay (1 hour).
pub const MAX_DELAY_MS: u64 = 3_600_000;
/// Upper bound for a configured abort body.
pub const MAX_ABORT_BODY_BYTES: usize = 64 * 1024;
/// Maximum number of rules in one ruleset (bounded cardinality).
pub const MAX_RULES: usize = 1_000;

/// A single header predicate: name (matched case-insensitively) and exact value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeaderPredicate {
    pub name: String,
    pub value: String,
}

/// Match block of a rule. Every predicate that is present must hold.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RuleMatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path_exact: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path_prefix: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub headers: Vec<HeaderPredicate>,
}

/// Fault action executed when a rule is selected.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    /// Wait `fixed_ms + uniform_integer(0..=jitter_ms)` before forwarding.
    Delay { fixed_ms: u64, jitter_ms: u64 },
    /// Return the configured status and body without contacting upstream.
    AbortHttp {
        status: u16,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        body: Option<String>,
    },
}

/// A single fault-injection rule.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub priority: i64,
    pub probability: f64,
    #[serde(default)]
    pub r#match: RuleMatch,
    pub action: Action,
    /// Declaration position, rewritten during validation and used only as
    /// the stable tie-break for equal priorities. Validation always assigns
    /// it, so client-supplied values are ignored; it is not serialized.
    #[serde(default, skip_serializing)]
    pub decl_index: u32,
}

fn default_true() -> bool {
    true
}

/// Wire format for a full rule set: API payloads and config files share it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RuleSetInput {
    #[serde(default)]
    pub rules: Vec<Rule>,
}

/// Validation problems reported to the control plane.
#[derive(Debug, Clone, thiserror::Error, serde::Serialize)]
#[error("{field}: {problem}")]
pub struct RuleProblem {
    pub field: String,
    pub problem: String,
}

/// A validated rule set pre-sorted by priority descending with a stable
/// declaration-order tie-break, published as an immutable snapshot.
#[derive(Debug, Clone)]
pub struct ValidatedRuleset {
    rules: Vec<Arc<Rule>>,
}

impl ValidatedRuleset {
    /// Validate the whole input set. On any problem, no snapshot is produced.
    pub fn validate(input: &RuleSetInput) -> Result<Self, Vec<RuleProblem>> {
        if input.rules.len() > MAX_RULES {
            return Err(vec![RuleProblem {
                field: "rules".to_string(),
                problem: format!("rule set exceeds the maximum of {MAX_RULES} rules"),
            }]);
        }

        let mut problems = Vec::new();
        let mut seen_ids: HashSet<&str> = HashSet::new();

        for (index, rule) in input.rules.iter().enumerate() {
            let field = format!("rules[{index}]");
            if rule.id.trim().is_empty() {
                problems.push(RuleProblem {
                    field: format!("{field}.id"),
                    problem: "rule id must be non-empty".to_string(),
                });
            } else if !seen_ids.insert(rule.id.as_str()) {
                problems.push(RuleProblem {
                    field: format!("{field}.id"),
                    problem: format!("duplicate rule id '{}'", rule.id),
                });
            }
            if !(0.0..=1.0).contains(&rule.probability) || !rule.probability.is_finite() {
                problems.push(RuleProblem {
                    field: format!("{field}.probability"),
                    problem: "probability must be a finite number in [0.0, 1.0]".to_string(),
                });
            }
            match &rule.action {
                Action::Delay {
                    fixed_ms,
                    jitter_ms,
                } => {
                    if *fixed_ms > MAX_DELAY_MS || *jitter_ms > MAX_DELAY_MS {
                        problems.push(RuleProblem {
                            field: format!("{field}.action.fixed_ms|jitter_ms"),
                            problem: format!("delay components must each be <= {MAX_DELAY_MS} ms"),
                        });
                    }
                    if fixed_ms.saturating_add(*jitter_ms) > MAX_DELAY_MS {
                        problems.push(RuleProblem {
                            field: format!("{field}.action.fixed_ms+jitter_ms"),
                            problem: format!("total delay must be <= {MAX_DELAY_MS} ms"),
                        });
                    }
                }
                Action::AbortHttp { status, body } => {
                    if !(200..=599).contains(status) {
                        problems.push(RuleProblem {
                            field: format!("{field}.action.status"),
                            problem: "abort status must be in 200..=599".to_string(),
                        });
                    }
                    if let Some(body) = body
                        && body.len() > MAX_ABORT_BODY_BYTES
                    {
                        problems.push(RuleProblem {
                            field: format!("{field}.action.body"),
                            problem: format!("abort body must be <= {MAX_ABORT_BODY_BYTES} bytes"),
                        });
                    }
                }
            }
            for (h_index, predicate) in rule.r#match.headers.iter().enumerate() {
                if predicate.name.trim().is_empty() {
                    problems.push(RuleProblem {
                        field: format!("{field}.match.headers[{h_index}].name"),
                        problem: "header predicate name must be non-empty".to_string(),
                    });
                }
            }
        }

        if problems.is_empty() {
            let mut rules: Vec<Arc<Rule>> = input
                .rules
                .iter()
                .enumerate()
                .map(|(index, rule)| {
                    let mut cloned = rule.clone();
                    cloned.decl_index = index as u32;
                    Arc::new(cloned)
                })
                .collect();
            rules.sort_by(|a, b| {
                b.priority
                    .cmp(&a.priority)
                    .then(a.decl_index.cmp(&b.decl_index))
            });
            Ok(Self { rules })
        } else {
            Err(problems)
        }
    }

    /// Rules in evaluation order (priority descending, declaration tie-break).
    pub fn ordered(&self) -> &[Arc<Rule>] {
        &self.rules
    }

    /// Rules in their original declaration order for API responses.
    pub fn declaration_order(&self) -> Vec<Arc<Rule>> {
        let mut rules = self.rules.clone();
        rules.sort_by_key(|a| a.decl_index);
        rules
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(id: &str, priority: i64, probability: f64, action: Action) -> Rule {
        Rule {
            id: id.to_string(),
            name: None,
            enabled: true,
            priority,
            probability,
            r#match: RuleMatch::default(),
            action,
            decl_index: 0,
        }
    }

    fn input(rules: Vec<Rule>) -> RuleSetInput {
        RuleSetInput { rules }
    }

    #[test]
    fn validates_minimal_delay_rule() {
        let set = input(vec![rule(
            "a",
            1,
            1.0,
            Action::Delay {
                fixed_ms: 10,
                jitter_ms: 5,
            },
        )]);
        assert!(ValidatedRuleset::validate(&set).is_ok());
    }

    #[test]
    fn rejects_out_of_range_probability() {
        let set = input(vec![rule(
            "a",
            1,
            1.5,
            Action::Delay {
                fixed_ms: 0,
                jitter_ms: 0,
            },
        )]);
        let problems = ValidatedRuleset::validate(&set).unwrap_err();
        assert!(problems.iter().any(|p| p.field.contains("probability")));
    }

    #[test]
    fn rejects_nan_probability() {
        let set = input(vec![rule(
            "a",
            1,
            f64::NAN,
            Action::Delay {
                fixed_ms: 0,
                jitter_ms: 0,
            },
        )]);
        assert!(ValidatedRuleset::validate(&set).is_err());
    }

    #[test]
    fn rejects_duplicate_ids() {
        let set = input(vec![
            rule(
                "dup",
                1,
                1.0,
                Action::Delay {
                    fixed_ms: 0,
                    jitter_ms: 0,
                },
            ),
            rule(
                "dup",
                2,
                1.0,
                Action::Delay {
                    fixed_ms: 0,
                    jitter_ms: 0,
                },
            ),
        ]);
        let problems = ValidatedRuleset::validate(&set).unwrap_err();
        assert!(problems.iter().any(|p| p.problem.contains("duplicate")));
    }

    #[test]
    fn rejects_empty_id() {
        let set = input(vec![rule(
            " ",
            1,
            1.0,
            Action::Delay {
                fixed_ms: 0,
                jitter_ms: 0,
            },
        )]);
        assert!(ValidatedRuleset::validate(&set).is_err());
    }

    #[test]
    fn rejects_invalid_abort_status() {
        let set = input(vec![rule(
            "a",
            1,
            1.0,
            Action::AbortHttp {
                status: 199,
                body: None,
            },
        )]);
        let problems = ValidatedRuleset::validate(&set).unwrap_err();
        assert!(problems.iter().any(|p| p.field.contains("status")));
    }

    #[test]
    fn accepts_valid_abort_status_and_body() {
        let set = input(vec![rule(
            "a",
            1,
            1.0,
            Action::AbortHttp {
                status: 503,
                body: Some("down".into()),
            },
        )]);
        assert!(ValidatedRuleset::validate(&set).is_ok());
    }

    #[test]
    fn rejects_oversized_abort_body() {
        let body = "x".repeat(MAX_ABORT_BODY_BYTES + 1);
        let set = input(vec![rule(
            "a",
            1,
            1.0,
            Action::AbortHttp {
                status: 503,
                body: Some(body),
            },
        )]);
        let problems = ValidatedRuleset::validate(&set).unwrap_err();
        assert!(problems.iter().any(|p| p.field.contains("body")));
    }

    #[test]
    fn rejects_delay_component_overflow_bounds() {
        let set = input(vec![rule(
            "a",
            1,
            1.0,
            Action::Delay {
                fixed_ms: MAX_DELAY_MS,
                jitter_ms: 1,
            },
        )]);
        let problems = ValidatedRuleset::validate(&set).unwrap_err();
        assert!(problems.iter().any(|p| p.problem.contains("total delay")));
    }

    #[test]
    fn rejects_empty_header_predicate_name() {
        let mut r = rule(
            "a",
            1,
            1.0,
            Action::Delay {
                fixed_ms: 0,
                jitter_ms: 0,
            },
        );
        r.r#match.headers = vec![HeaderPredicate {
            name: " ".into(),
            value: "v".into(),
        }];
        assert!(ValidatedRuleset::validate(&input(vec![r])).is_err());
    }

    #[test]
    fn rejects_rule_cardinality_above_cap() {
        let rules: Vec<Rule> = (0..=MAX_RULES)
            .map(|i| {
                rule(
                    &format!("r{i}"),
                    1,
                    1.0,
                    Action::Delay {
                        fixed_ms: 0,
                        jitter_ms: 0,
                    },
                )
            })
            .collect();
        assert!(ValidatedRuleset::validate(&input(rules)).is_err());
    }

    #[test]
    fn orders_by_priority_desc_then_declaration() {
        let set = ValidatedRuleset::validate(&input(vec![
            rule(
                "low",
                1,
                1.0,
                Action::Delay {
                    fixed_ms: 0,
                    jitter_ms: 0,
                },
            ),
            rule(
                "high-a",
                5,
                1.0,
                Action::Delay {
                    fixed_ms: 0,
                    jitter_ms: 0,
                },
            ),
            rule(
                "high-b",
                5,
                1.0,
                Action::Delay {
                    fixed_ms: 0,
                    jitter_ms: 0,
                },
            ),
            rule(
                "mid",
                3,
                1.0,
                Action::Delay {
                    fixed_ms: 0,
                    jitter_ms: 0,
                },
            ),
        ]))
        .unwrap();
        let ids: Vec<&str> = set.ordered().iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, vec!["high-a", "high-b", "mid", "low"]);
        let decl: Vec<String> = set
            .declaration_order()
            .into_iter()
            .map(|r| r.id.clone())
            .collect();
        assert_eq!(decl, vec!["low", "high-a", "high-b", "mid"]);
    }

    #[test]
    fn parses_example_rule_schema_json() {
        let json = r#"{"rules":[{"id":"x","enabled":true,"priority":10,"probability":0.5,
            "match":{"method":"GET","path_prefix":"/api/","headers":[{"name":"X-Trace","value":"abc"}]},
            "action":{"type":"delay","fixed_ms":100,"jitter_ms":50}}]}"#;
        let parsed: RuleSetInput = serde_json::from_str(json).unwrap();
        assert_eq!(parsed.rules.len(), 1);
        assert_eq!(parsed.rules[0].r#match.headers[0].name, "X-Trace");
        assert!(matches!(
            parsed.rules[0].action,
            Action::Delay {
                fixed_ms: 100,
                jitter_ms: 50
            }
        ));
    }

    #[test]
    fn parses_abort_action_schema() {
        let json = r#"{"rules":[{"id":"x","priority":1,"probability":1.0,
            "match":{"path_exact":"/maintenance"},
            "action":{"type":"abort_http","status":503,"body":"Injected service unavailable"}}]}"#;
        let parsed: RuleSetInput = serde_json::from_str(json).unwrap();
        match &parsed.rules[0].action {
            Action::AbortHttp { status, body } => {
                assert_eq!(status, &503);
                assert_eq!(body.as_deref(), Some("Injected service unavailable"));
            }
            other => panic!("unexpected action: {other:?}"),
        }
    }
}
