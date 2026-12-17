---
name: rule-engine
description: Design deterministic rule matching, ordering, probability, and hit accounting.
---

# Rule Engine

## Purpose
Implement the rule model and evaluator described by the PRD, including enabled status, priority, method, path, headers, and probability.

## Scope
- Rule schema and validation
- Priority ordering
- Method/path/header matching
- Probability evaluation
- Rule hit and decision semantics

## Engineering Guidelines
1. Define a typed Rule model with stable identifier, name, enabled, priority, match criteria, probability, and action.
2. Validate probability as a finite value in the inclusive range 0.0 through 1.0; reject NaN and infinity.
3. Define priority ordering explicitly, including tie behavior. Recommended MVP behavior: higher numeric priority first, then stable insertion or identifier order.
4. Define whether evaluation stops at the first matching rule. Recommended MVP behavior: evaluate in priority order and select the first enabled rule whose criteria match and whose probability roll succeeds; document whether a probability miss falls through to lower-priority rules.
5. Match HTTP method according to a documented policy, normally exact method token matching. Match path_exact and path_prefix against the path component only, not query string.
6. Match header names case-insensitively. Define value matching semantics explicitly; for MVP use exact value matching unless the schema states otherwise.
7. Separate criteria matching from probability sampling so both can be tested independently.
8. Use an injectable random source or deterministic test seam. Do not seed a new RNG for every request.
9. Define hit_count precisely: count selected/triggered rule executions, not merely criteria candidates, unless the API explicitly says otherwise.

## Anti-Patterns
- Unspecified priority tie behavior.
- Using floating-point comparisons without validating NaN.
- Matching path against the full URI including query parameters.
- Case-sensitive header-name matching.
- Counting a rule hit before probability selection when hit means actual activation.

## Testing and Verification
- Test disabled rules, priority ordering, tie behavior, every matcher, and combined criteria.
- Test probabilities 0.0 and 1.0 deterministically.
- Use seeded/injected RNG for reproducible probability tests.
- For statistical tests, use a sufficiently large sample and a tolerance justified by binomial variance rather than relying on one flaky exact count.

## Definition of Done
- The implementation follows this skill's scope and engineering guidelines.
- Relevant tests cover normal behavior, boundary cases, and failure paths.
- No unresolved compiler, formatter, or Clippy warnings are introduced.
- Public behavior and non-obvious decisions are documented.
- The change does not violate the workspace architecture or MVP scope.
