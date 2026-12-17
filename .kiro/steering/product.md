---
inclusion: always
---

# Product: Rust Fault Injector Sidecar

## Problem and outcome
A lightweight Rust reverse proxy sits between caller Service A and downstream Service B. It forwards HTTP traffic while applying controlled, rule-driven faults so teams can validate client resilience behavior: timeouts, retries, circuit breakers, fallbacks, and connection/thread-pool limits.

## MVP capabilities
1. HTTP/1.1 reverse proxy to one configured upstream.
2. Preserve request method, path, query, headers, and body subject to correct hop-by-hop header handling and upstream URI semantics.
3. Ordered rules with: `enabled`, `priority`, `probability` in `[0.0, 1.0]`, optional method, `path_exact`, `path_prefix`, and header predicates. Header names are case-insensitive; value matching semantics must be explicit and tested.
4. `delay`: wait `fixed_ms + random integer in [0, jitter_ms]` before forwarding upstream.
5. `abort_http`: immediately return configured HTTP status and custom body without contacting upstream.
6. In-memory rules, safely replaceable at runtime; optional initial JSON/YAML configuration.
7. REST endpoints: `GET /health`, `GET /rules`, `POST /rules`, `GET /stats`.
8. Stats: total, passed, delayed, aborted, and per-rule hit counts.

## Non-functional requirements
- Tokio-based non-blocking request handling.
- Target pass-through overhead below 2 ms under a documented benchmark setup; report measurement methodology rather than asserting an unmeasured guarantee.
- Rule updates become visible to subsequent requests without process restart.
- Delay and jitter semantics are exact and deterministic under injected test RNG/clock abstractions where practical.
- Structured tracing; metrics/logging must not block the hot path.
- Core domain logic remains independent of HTTP framework and UI.

## Out of scope for MVP
TUI/web UI, database persistence, multi-node coordination, gRPC, WebSocket, packet shaping, and distributed control plane.

## Roadmap
- Phase 2: config hot reload, additional fault types, reusable presets.
- Phase 3: TUI/dashboard and CI helpers.

## Acceptance criteria
- Binary forwards HTTP requests to `UPSTREAM_URL`.
- `POST /rules` changes behavior without restart.
- For probability 0.5 over 1,000 independent requests, observed selection should be statistically consistent; the PRD's provisional expected range is 45%-55%.
- Stats accurately report documented counter semantics.
- Delay and abort behavior are covered by integration tests, including proof that `abort_http` does not call upstream.

Do not silently expand MVP scope. Any change to product behavior or acceptance criteria requires an explicit spec update.
