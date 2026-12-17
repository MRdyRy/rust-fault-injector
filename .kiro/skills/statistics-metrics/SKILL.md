---
name: statistics-metrics
description: Maintain accurate aggregate request and per-rule counters with low contention.
---

# Statistics Metrics

## Purpose
Implement GET /stats counters for total, passed, delayed, aborted, and per-rule hits as specified in the PRD.

## Scope
- Counter semantics
- Atomic counters and snapshots
- Per-rule hit counts
- Outcome classification
- Stats API model

## Engineering Guidelines
1. Define mutually exclusive request outcome categories and ensure each completed request contributes exactly once to the appropriate outcome counter.
2. Define total_requests as requests accepted by the proxy, and document whether cancelled/incomplete requests are included; choose one semantic and test it.
3. Count passed, delayed, and aborted according to actual selected behavior. Specify whether delayed requests also count as passed after upstream forwarding; avoid ambiguous overlapping totals.
4. Use atomics or a purpose-built metrics crate for counters; avoid a global mutex on every request.
5. Use stable rule identifiers for per-rule hit counts. Decide how counters behave when a rule is removed; recommended MVP: retain counters for the process lifetime or clearly document reset semantics.
6. Expose a consistent snapshot from GET /stats. Exact cross-counter atomic consistency may not be guaranteed; document this if using independent atomics.
7. Keep labels bounded. Do not label metrics with arbitrary paths, query strings, or user-provided header values.

## Anti-Patterns
- Incrementing counters in multiple layers for one request.
- Counting a rule candidate as a hit before it triggers.
- Using raw request paths as metric labels.
- A single contended mutex for all request counters.
- Leaving overlap between passed/delayed/aborted undefined.

## Testing and Verification
- Test one increment per request outcome.
- Test per-rule hit counts for selected faults.
- Run concurrent counter updates and compare totals.
- Test stats behavior when rules are replaced or removed.

## Definition of Done
- The implementation follows this skill's scope and engineering guidelines.
- Relevant tests cover normal behavior, boundary cases, and failure paths.
- No unresolved compiler, formatter, or Clippy warnings are introduced.
- Public behavior and non-obvious decisions are documented.
- The change does not violate the workspace architecture or MVP scope.
