# Requirements — Rust Fault Injector Sidecar MVP

Status: Implemented and verified. Open decisions D-001..D-010 were confirmed on 2026-12-17 and are recorded in `docs/MVP-DECISIONS-TO-CONFIRM.md`; FR-10 (optional JSON/YAML startup configuration) is included. Verification evidence is listed per task in `tasks.md`.

## User story
As a developer testing a client service, I want an HTTP sidecar proxy that can forward requests normally or inject configured delay/jitter and HTTP abort faults, so that I can verify downstream resilience behavior without modifying the caller or downstream service.

## Functional requirements
- FR-01: The binary starts with a configured upstream URL and proxy/control listeners.
- FR-02: The proxy forwards HTTP/1.1 method, path, query, headers, and body to one upstream, with correct hop-by-hop header handling.
- FR-03: Rules support enabled, priority, probability, optional method, exact/prefix path, and header predicates.
- FR-04: Delay action waits `fixed_ms + uniform_integer(0..=jitter_ms)` before upstream forwarding.
- FR-05: Abort action returns configured status and body without making an upstream request.
- FR-06: `GET /rules` returns the active rules.
- FR-07: `POST /rules` validates and atomically replaces the active rule set; invalid updates leave the previous set active.
- FR-08: `GET /health` reports local liveness and documented upstream health semantics.
- FR-09: `GET /stats` returns total, passed, delayed, aborted, and per-rule hit counts with documented semantics.
- FR-10: Initial configuration may be loaded from a documented JSON/YAML file.

## Non-functional requirements
- NFR-01: Async request handling is non-blocking.
- NFR-02: No lock is held across `.await`.
- NFR-03: Live updates become visible to subsequent requests without restart.
- NFR-04: Core rule logic is transport-independent.
- NFR-05: Structured tracing avoids secrets and hot-path blocking.
- NFR-06: Pass-through overhead target is below 2 ms under a documented reproducible benchmark; target is not a guarantee absent measurement.

## Acceptance criteria
Each FR/NFR maps to automated tests in `crates/core` (unit/property) and `crates/control/tests/integration.rs` (integration), plus the benchmark procedure in `docs/BENCHMARK.md`. Per-criterion evidence is enumerated in `tasks.md`, Phase 5.

## Decision register
See `docs/MVP-DECISIONS-TO-CONFIRM.md` for the confirmed semantics (rule priority and tie-break, probability fall-through, single selection, counter definitions, health probing, path joining, hit retention, header matching).
