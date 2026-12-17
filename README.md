# Rust Fault Injector Sidecar

A lightweight Rust HTTP/1.1 reverse proxy for controlled downstream fault injection. It forwards traffic to one configured upstream and applies rule-driven delay and HTTP abort faults so you can exercise client timeouts, retries, circuit breakers, and fallbacks without touching either service.

## Quick start

```sh
cargo build --release

# Minimal: upstream only (env var), loopback defaults for both listeners.
RFI_UPSTREAM_URL=http://127.0.0.1:9000 ./target/release/rfi-control

# Full configuration from the example file (YAML; JSON of the same shape works too).
RFI_CONFIG=config/rules.example.yaml ./target/release/rfi-control
```

- Proxy (data plane): `http://127.0.0.1:8080`
- Control API: `http://127.0.0.1:8081`

Configuration sources, in precedence order: environment overrides (`RFI_UPSTREAM_URL`, `RFI_PROXY_ADDR`, `RFI_CONTROL_ADDR`) over the config file (`--config <path>` or `RFI_CONFIG`) over defaults. Supported file keys and the rule schema are documented in `config/rules.example.yaml`.

## Control API

| Endpoint | Behavior |
|---|---|
| `GET /health` | Local liveness: `{"status":"ok"}`. Add `?upstream=true` for one bounded upstream probe: `{"status":"ok","upstream":"reachable"\|"unreachable"}`. |
| `GET /rules` | Active rule set in declaration order. |
| `POST /rules` | Replace the entire set atomically. Body: `{"rules":[...]}` (schema per the example config). Valid sets return `{"status":"ok","count":N}`; invalid sets return `400` with per-field problem details and leave the previous set active. |
| `GET /stats` | `{"total","passed","delayed","aborted","per_rule_hits"}` with the semantics below. |

### Rule semantics (confirmed)

- Rules are evaluated in priority-descending order with a stable declaration-order tie-break; disabled rules are skipped.
- The first rule whose method/path/header predicates match and whose probability draw succeeds is selected; a probability miss falls through to the next rule; at most one fault applies per request.
- Header predicate names match case-insensitively; values match exactly.
- `delay` waits `fixed_ms` plus a uniform integer in `0..=jitter_ms`, then forwards upstream.
- `abort_http` returns the configured status and body without contacting upstream.

### Counter semantics

- `total`: requests accepted by the proxy, including later-cancelled ones.
- `passed`: requests forwarded to upstream, including those forwarded after a delay.
- `delayed`: delay faults executed. `aborted`: abort responses returned.
- `per_rule_hits`: hits per stable rule id, retained for the process lifetime even after the rule is replaced or removed.

## Behavior details

- Hop-by-hop headers (`connection`, `keep-alive`, `proxy-authenticate`, `proxy-authorization`, `te`, `trailer`, `transfer-encoding`, `upgrade`) and every header nominated by `connection` are stripped in both directions; `host` is rewritten to the upstream authority.
- An upstream base path (for example `http://svc/base`) is joined in front of the incoming path-and-query.
- Request bodies are buffered with a bounded limit (default 1 MiB, configurable via `max_body_bytes`); larger requests receive `413`.
- Upstream failures return `502` (`504` on timeout) with a JSON error body and do not count as `passed`.
- Startup rule sets are validated before serving; invalid startup configuration exits non-zero with the problem list.

## Security notes

- The control API is unauthenticated. Default listener addresses are loopback; do not bind the control plane to a public interface.
- The upstream destination is operator-configured only; client requests can never redirect it.
- Logs never include header values, queries, or bodies. Validation bounds delay/jitter, abort status/body size, request body size, and rule-set cardinality (1,000 rules).

## Development

```sh
cargo fmt --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace          # 55 tests: unit, property, integration, statistical
```

## Docker

Production container: multi-stage musl static build on `gcr.io/distroless/static-debian12`, non-root (65532), exec-form entrypoint with SIGTERM handling, `HEALTHCHECK` backed by the real `GET /health` endpoint, read-only-root-filesystem compatible, multi-arch (linux/amd64, linux/arm64).

```sh
docker compose build rfi
docker run --rm -e RFI_UPSTREAM_URL=http://upstream:80 -e RFI_PROXY_ADDR=0.0.0.0:8080 -p 8080:8080 rfi-control:local
```

Configuration is entirely runtime-driven (`RFI_*` environment variables, optional read-only mounted YAML). Full build, run, healthcheck, troubleshooting, and release procedures: `docs/DOCKER.md`.


Architecture: `crates/core` (transport-agnostic domain), `crates/proxy` (data plane), `crates/control` (control plane plus the `rfi-control` binary). Dependency direction is core ← proxy ← control; domain logic never touches HTTP framework types.

## Documentation

- Product scope and MVP boundaries: `.kiro/steering/product.md`
- Design record: `.kiro/specs/rust-fault-injector-mvp/design.md`
- Confirmed product decisions: `docs/MVP-DECISIONS-TO-CONFIRM.md`
- Benchmark methodology and measured pass-through overhead: `docs/BENCHMARK.md`
- Rule/config schema reference: `config/rules.example.yaml`

Phase 2 candidates (not in scope): config hot reload from disk, additional fault types, streaming request bodies, presets; Phase 3: dashboard.
