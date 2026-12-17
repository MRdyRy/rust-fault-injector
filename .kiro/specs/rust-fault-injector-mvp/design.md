# Design — Rust Fault Injector Sidecar MVP

Status: Complete. Assumes the proposed defaults D-001–D-010 and FR-10 were confirmed by the project owner ("let's build it"); recorded in `docs/MVP-DECISIONS-TO-CONFIRM.md`.

## 1. Overview
One process, two listeners, one configured upstream.

- **Proxy listener** (default `127.0.0.1:8080`): HTTP/1.1 reverse proxy. Every request is matched against an immutable rules snapshot, then either passed through, delayed then passed through, or aborted locally.
- **Control listener** (default `127.0.0.1:8081`): REST API: `GET /health`, `GET /rules`, `POST /rules`, `GET /stats`.
- **Upstream**: single origin from `upstream_url` (scheme, authority, optional base path). Requests are forwarded with a pooled Hyper legacy client; upstream destination is never influenced by client input (SSRF control).
- **Startup**: read YAML/JSON config file (env `RFI_CONFIG` or `--config`), overlay env overrides (`RFI_UPSTREAM_URL`, `RFI_PROXY_ADDR`, `RFI_CONTROL_ADDR`), validate initial rules, publish snapshot, bind listeners, install `tracing` subscriber, run until `ctrl_c`, then exit (listeners drop, tasks end).
- **Shutdown**: MVP uses process exit on SIGINT; per-connection draining is a documented non-goal of this iteration.

## 2. Crate and module responsibilities
Dependency direction (enforced by path deps only): `rfi-core` ← `rfi-proxy`, `rfi-core` ← `rfi-control`, `rfi-control` ← `rfi-proxy`.

- `rfi-core` (transport-agnostic domain):
  - `rule`: serde schema (`Rule`, `RuleMatch`, `Action`, `RuleSetInput`) plus `ValidatedRuleset` and full validation with typed error lists.
  - `eval`: `MatchContext` and `RngSource` traits, deterministic `evaluate`.
  - `rng`: `SeededRng` (SplitMix64) — no `rand` dependency; deterministic under a fixed seed.
  - `stats`: `StatsRegistry` (atomics + short Mutex for per-rule hits) and serde `StatsSnapshot`.
  - `store`: `RuleStore` — `RwLock<Arc<ValidatedRuleset>>` snapshot publication plus monotonic per-request RNG seeding.
- `rfi-proxy` (data plane): Axum fallback handler, hop-by-hop header policy, upstream URI joining, bounded body buffering, Hyper client forwarding, delay/abort execution, stats recording.
- `rfi-control` (control plane + composition root): control router/handlers, config loading (file + env), `main.rs` process wiring, and the workspace integration test suite.

Composition root lives in `rfi-control::main`, which owns config, store, stats, and the shared Hyper client handed to both planes.

## 3. Domain model and rule evaluation
Rule schema (JSON API and file share it; see `config/rules.example.yaml`):

```text
Rule { id, name?, enabled, priority: i64, probability: f64,
       match: { method?, path_exact?, path_prefix?, headers?: [{name, value}] },
       action: Delay { fixed_ms, jitter_ms } | AbortHttp { status, body? } }
```

Validation (whole-set, before publication):
- non-empty unique ids; `probability` finite in `[0.0, 1.0]`;
- `fixed_ms`, `jitter_ms` each ≤ 3,600,000 and their sum ≤ 3,600,000 (overflow/bound control);
- abort `status` in `200..=599`; abort body ≤ 64 KiB;
- header predicate names non-empty.

Evaluation semantics (confirmed decisions):
- Order rules by priority descending, stable tie-break by declaration order (D-001). Sorting happens once at publication, not per request.
- Disabled rules are skipped entirely.
- Walk rules in order; a rule matches when all present predicates hold: method exact (case-sensitive as supplied; example uses uppercase), `path_exact` equality on path-only (query excluded), `path_prefix` prefix test (empty prefix matches all), and every header predicate holds (name case-insensitive lookup, any header value exactly equal to the predicate value) (D-010).
- On a match, draw `u = rng.next_unit()`. If `u < probability`, select this rule; otherwise continue to the next rule (D-002, D-003). Probability 0 never selects; 1 always selects (uniform draw is `< 1.0` at worst).
- Outcome `Decision`: `PassThrough`, `Delay { rule_id, delay_ms }`, or `Abort { rule_id, status, body }`, where `delay_ms = fixed_ms + rng.below(jitter_ms + 1)` (inclusive jitter). Core computes concrete milliseconds; the proxy owns all waiting and HTTP behavior.

## 4. HTTP proxy behavior
- Forward method, path-and-query, headers, and body; drop hop-by-hop headers (`connection`, `keep-alive`, `proxy-authenticate`, `proxy-authorization`, `te`, `trailer`, `transfer-encoding`, `upgrade`) plus every token nominated by the request `Connection` header, on both directions.
- Host handling: incoming `host` is replaced with the upstream authority (standard reverse-proxy behavior), and upstream base path joining: request path-and-query = upstream base path (trailing `/` trimmed) + incoming path-and-query (leading `/` ensured). Base-path behavior is unit/integration tested (D-008).
- Request bodies are buffered with a bounded limit (default 1 MiB; configurable). Bodies beyond the limit get `413`. Documented trade-off: bounded buffering over full streaming, to keep the MVP forwarding path simple and to bound allocation.
- Upstream request is a Hyper legacy client request over HTTP/1.1 with connection reuse; an overall upstream timeout (default 30 s) wraps the round trip. Upstream failures return `502` with a JSON error body; such requests do not count as `passed`.
- Upstream responses stream through (`hyper::body::Incoming` → Axum body) with the same hop-by-hop filtering.

## 5. Fault actions
- Delay: after evaluation selects `Delay`, the handler immediately executes the fault (records rule hit and `delayed`), then `tokio::time::sleep` for the computed milliseconds, then forwards upstream and records `passed`. Waiting is asynchronous; no locks are held across `.await`; RNG and store access happen before sleeping.
- Cancellation: if the client disconnects mid-delay, the handler future is dropped; `total` was already counted, `delayed` and the rule hit were recorded, and `passed` is not (the request never reached upstream).
- Abort: builds the configured status/body response without acquiring the upstream client or contacting upstream at all — the test proves a zero upstream hit count. Content type defaults to `text/plain; charset=utf-8`.

## 6. State and concurrency
- `RuleStore` publishes `Arc<ValidatedRuleset>` behind a `RwLock`. Hot path: acquire read, clone the `Arc`, release — no lock spans `.await`, and updates are atomic pointer swaps, so a request observes one coherent snapshot (either old or new full set).
- `POST /rules` deserializes and fully validates the incoming set before swapping; any validation error yields HTTP 400 and leaves the previous snapshot active (no partial application).
- Per-request randomness: `SeededRng` seeded from a monotonically increasing `AtomicU64`; seed base is configurable (default 0) so statistical tests are reproducible.
- Stats: four `AtomicU64` counters; per-rule hits live in a `Mutex<HashMap<RuleId, u64>>` with critical sections that only increment an integer. Counters are retained for process lifetime keyed by stable rule id, so replaced/removed rules keep their historical hits (D-009).

Counter semantics (confirmed): `total` increments when the proxy accepts a request, including later-cancelled ones (D-005); `passed` increments when a request is forwarded to upstream, including after a delay (D-004); `delayed` increments when a delay fault executes; `aborted` increments when an abort response is returned; per-rule hit increments when a rule is selected and its action executes (D-006).

## 7. Control API
- `GET /health` → `200 {"status":"ok"}` always local. With `?upstream=true`, performs one bounded upstream probe (HEAD to upstream origin, default 750 ms timeout) and adds `"upstream":"reachable"|"unreachable"` (D-007).
- `GET /rules` → `200 {"rules":[...]}` — the active, validated rule set in the input schema.
- `POST /rules` with `{"rules":[...]}` → `200 {"status":"ok","count":N}` on full-set replacement; `400 {"error":"invalid rule set","details":[...]}` with each validation problem on failure. Bodies are limited (1 MiB default).
- `GET /stats` → `200 {"total":..,"passed":..,"delayed":..,"aborted":..,"per_rule_hits":{rule_id:count}}`.
- The control API is unauthenticated by design; default bind addresses are loopback, and the README states that operators must not bind the control listener to a public interface.

## 8. Observability and security
- `tracing` spans for proxy requests (method, path, decision, rule id) and control updates (accepted/rejected with reasons). No header values, query values, or bodies are logged.
- All inputs (rules, config, requests) are treated as untrusted: full-set validation before publication, bounded delay/jitter/status/body sizes, bounded request bodies and rule-set cardinality (hard cap 1,000 rules per set), bounded control request bodies.
- Upstream target comes only from operator configuration; client-supplied destinations are never used. Errors never echo environment values.

## 9. Test strategy
- Core unit tests (`rfi-core`): validation accept/reject cases (probability bounds, duplicate ids, bad status, oversized body/jitter), priority ordering and declaration tie-break, method/path exact/prefix matching including query exclusion, header case-insensitivity and exact-value semantics, probability 0/1 boundaries, jitter bounds via seeded RNG, delay math overflow rejection, stats counter semantics, snapshot replace atomicity at the store level.
- Core statistical test: single seeded RNG stream over 1,000 synthetic contexts at probability 0.5 asserts selection within 45%–55%; a second seed asserts a broader 40%–60% sanity band.
- Integration tests (`rfi-control/tests/integration.rs`, in-process local servers, no network/external services):
  - forwarding fidelity: method, path, query, headers, body arrive at upstream intact; hop-by-hop headers stripped; upstream base path joining;
  - delay: fixed 100 ms + zero jitter measures ≥ 90 ms elapsed (generous margin, no wall-clock flakiness) and still reaches upstream;
  - abort: configured status/body returned; upstream hit count remains zero;
  - live update: `POST /rules` changes behavior without restart; invalid update returns 400 and keeps prior rules active;
  - control endpoints: `/rules`, `/stats` counters after a scripted request sequence (mutually exclusive outcome counters, per-rule hits);
  - health endpoint local response;
  - statistical proxy-level check: 1,000 requests at probability 0.5 from seed 0 asserts a 40%–60% selection band.
- Quality gates: `cargo fmt --check`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`, `cargo test --workspace`.

## 10. Alternatives and trade-offs
- **RwLock<Arc<>> instead of `arc-swap`**: read sections are two instructions and never span awaits; avoids a dependency. `arc-swap` remains a Phase-2 option if contention measurements justify it.
- **Own SplitMix64 RNG instead of `rand`**: the domain needs only a uniform float and an inclusive integer bound; a tiny auditable generator keeps the dependency count down and tests exactly reproducible.
- **Bounded request-body buffering instead of full duplex streaming**: keeps forwarding correct and allocation bounded; streaming pass-through is a Phase-2 performance item.
- **Host replaced by upstream authority**: mirrors standard reverse-proxy behavior and avoids leaking caller host semantics upstream.
- **Postponed connection draining**: process exit on SIGINT is acceptable for a dev sidecar; graceful per-connection drain documented as future work.
