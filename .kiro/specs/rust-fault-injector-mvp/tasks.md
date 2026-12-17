# Tasks — Rust Fault Injector Sidecar MVP

Status: Implemented and verified. Evidence per task is listed inline; all workspace quality gates pass.

## Phase 0 — Decisions and design
- [x] Confirm open product semantics in `docs/MVP-DECISIONS-TO-CONFIRM.md`. Confirmed 2026-12-17; D-001..D-010 adopted as binding and recorded with design references.
- [x] Complete and review `design.md`. Completed (sections 1–10) covering topology, crate responsibilities, rule semantics, proxy behavior, fault actions, concurrency, control API, observability/security, tests, and trade-offs.
- [x] Define crate interfaces and API schemas. `rfi-core` public API (`Rule`, `RuleSetInput`, `ValidatedRuleset`, `evaluate`, `RuleStore`, `StatsRegistry`, `SeededRng`); `rfi-proxy` (`ProxyState`, `router`, header/URI policy); `rfi-control` (`control_router`, config loading, `main`). Rule JSON schema exercised by serde round-trip tests and the example YAML config.

## Phase 1 — Workspace foundation
- [x] Create Cargo workspace and crate manifests. Root `Cargo.toml` centralizes dependency versions; members `rfi-core`, `rfi-proxy`, `rfi-control` with dependency direction core ← proxy ← control(bin).
- [x] Add configuration parsing and validation. `crates/control/src/config.rs`: YAML/JSON file (`--config`/`RFI_CONFIG`), env overrides (`RFI_UPSTREAM_URL`, `RFI_PROXY_ADDR`, `RFI_CONTROL_ADDR`), typed `ConfigError`, bounded defaults. Unit tests cover file load, JSON acceptance, env precedence, and rejection paths.
- [x] Add structured tracing and graceful shutdown. `tracing` spans on proxy requests and rule updates with no header values or bodies logged; `main.rs` exits cleanly on SIGINT after aborting server tasks.

## Phase 2 — Core domain
- [x] Implement rule types and validation. `crates/core/src/rule.rs` with whole-set validation (ids, probability, delay bounds, abort status/body size, header predicate names, cardinality cap) and serialized problem details.
- [x] Implement deterministic matching and selection. `crates/core/src/eval.rs`: priority-descending order with declaration tie-break, disabled-rule skip, predicate evaluation, probability draw with fall-through, single-fault selection.
- [x] Implement fault action model and delay/jitter calculation. `Decision::{PassThrough, Delay, Abort}`; delay computed as `fixed_ms + inclusive jitter` through the `RngSource` seam (`SeededRng`, SplitMix64, rejection-sampled bounded draws).
- [x] Implement stats contracts and counters. `StatsRegistry` atomics plus short-critical-section per-rule hit map with lifetime retention (D-009); semantics per D-004..D-006.
- [x] Add unit/property tests. 34 core tests: validation accept/reject cases, ordering/tie-break, predicate semantics (method, path exact/prefix incl. query exclusion, header case-insensitivity), probability 0/1 boundaries, jitter bounds, seeded statistical bands, counter semantics, snapshot atomicity, concurrent counter updates.

## Phase 3 — Proxy data plane
- [x] Implement HTTP/1.1 upstream forwarding. Hyper legacy client with pooling; overall upstream timeout; upstream failures map to 502/504 JSON errors and do not count as passed.
- [x] Implement correct header filtering and URI handling. Standard hop-by-hop set plus `Connection`-nominated tokens stripped in both directions; Host rewritten to the upstream authority; upstream base path joined with incoming path-and-query (D-008). Unit tests cover each policy.
- [x] Integrate rule snapshot reads. One `Arc<ValidatedRuleset>` clone per request under a read lock released before any await; per-request seeded RNG.
- [x] Implement delay and abort actions. Delay sleeps asynchronously before forwarding; abort builds the response without contacting upstream. Body buffering bounded (`413` beyond the configured limit).
- [x] Add proxy integration tests. 10 integration tests in `crates/control/tests/integration.rs` cover forwarding fidelity (method/path/query/headers/body), hop-by-hop and nominated-header stripping, base-path joining, delay timing and counter effects, abort-with-zero-upstream-hits, live update, invalid-update preservation, stats sequence, health, body limit, and the proxy-level probability band.

## Phase 4 — Control plane
- [x] Implement `GET /health`. Local liveness always; opt-in bounded upstream probe via `?upstream=true` (750 ms default).
- [x] Implement `GET /rules` and atomic `POST /rules`. Full-set validation before atomic publication; 400 with problem details on invalid payloads; previous snapshot retained on failure. Verified by integration tests and a live binary smoke test.
- [x] Implement `GET /stats`. Returns total/passed/delayed/aborted and lifetime per-rule hits keyed by rule id.
- [x] Add API and live-update integration tests. See Phase 3 test list; live update changes behavior without restart, invalid updates preserve prior behavior.

## Phase 5 — Verification and docs
- [x] Run `cargo fmt --check`. Passes (run after `cargo fmt`).
- [x] Run workspace Clippy with warnings denied. `cargo clippy --workspace --all-targets --all-features -- -D warnings` exits clean.
- [x] Run `cargo test --workspace`. 55 tests pass (6 control config + 10 integration + 34 core + 5 proxy), 0 failures.
- [x] Run and document pass-through benchmark methodology/results. `docs/BENCHMARK.md`: release build, 300 sequential requests direct vs proxied; proxy-added median overhead ≈ 0.2 ms against the < 2 ms target, with reproduction commands and caveats.
- [x] Update README, config examples, and operational limitations. README rewritten with run instructions, control API reference, and security notes; `config/rules.example.yaml` documents every supported key and rule predicate/action shape (delay, header-predicate abort, disabled abort).
- [x] Review all acceptance criteria with test evidence. Binary forwards to `UPSTREAM_URL` (smoke: forwarded 200/404 statuses and upstream bodies); `POST /rules` changes behavior without restart (integration + smoke); probability 0.5 statistical consistency asserted at core level (45–55% over 1,000 seeded draws) and proxy level (40–60% band over 1,000 requests); stats semantics covered by counter tests and the integration sequence test; delay and abort behavior, including abort-never-calls-upstream, covered by integration tests with upstream hit counters.
