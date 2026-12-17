---
name: testing
description: Build layered tests that prove domain behavior, proxy correctness, API contracts, and acceptance criteria.
---

# Testing

## Purpose
Prevent regressions and provide repeatable evidence that MVP requirements are met.

## Scope
- Unit tests
- Async and concurrency tests
- HTTP integration tests
- Statistical tests
- Acceptance and regression suites

## Engineering Guidelines
1. Test core domain behavior without starting the HTTP server wherever possible.
2. Use local in-process or ephemeral-port upstream test servers for proxy integration tests; tests must not depend on public internet services.
3. Make tests deterministic by injecting clocks, RNG sources, and upstream fixtures where appropriate.
4. Test the complete request path for both normal forwarding and each fault action.
5. Create an acceptance test for live POST /rules update that verifies the next request observes the new rules without process restart.
6. For probability 0.5 over 1,000 requests, use a seeded RNG for deterministic algorithm tests and a separate statistical integration test with a justified tolerance. The PRD's approximate 45%-55% range is an acceptance target, not a guarantee for every random seed.
7. Test malformed config, invalid probabilities, priority ties, header casing, query handling, upstream failure, cancellation, and concurrent updates.
8. Keep tests isolated and avoid shared global state that causes order-dependent failures.

## Anti-Patterns
- Only testing happy paths.
- Sleep-based timing assertions with wide flaky margins.
- Tests requiring external network access.
- Statistical tests that fail due to an arbitrary exact count.
- Ignoring cancellation and concurrent configuration changes.

## Testing and Verification
- Run cargo test --workspace in CI.
- Run Clippy and formatting checks.
- Add regression tests for every fixed bug.
- Keep a traceable acceptance checklist mapped to PRD requirements.

## Definition of Done
- The implementation follows this skill's scope and engineering guidelines.
- Relevant tests cover normal behavior, boundary cases, and failure paths.
- No unresolved compiler, formatter, or Clippy warnings are introduced.
- Public behavior and non-obvious decisions are documented.
- The change does not violate the workspace architecture or MVP scope.
