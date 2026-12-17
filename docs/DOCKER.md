# Docker Operations — Rust Fault Injector Sidecar

Author: Rudy Ryanto. Design reference: `.kiro/specs/dockerization/design.md`.

The container packages the `rfi-control` binary (the single executable of this Cargo workspace) as a statically linked musl binary on `gcr.io/distroless/static-debian12`, running as numeric non-root user `65532:65532`, PID 1 via an exec-form entrypoint, with an image-level `HEALTHCHECK` that calls the control plane's real `GET /health` endpoint.

## Image contents and size

| Layer | Content |
|---|---|
| Builder (discarded) | `rust:1.95.0` + musl target + `musl-tools`; builds `rfi-control` and the std-only `rfi-healthcheck` helper with `--locked`, `+crt-static`, symbol stripping |
| Runtime | distroless/static base + the two static binaries + OCI labels + `USER 65532:65532` |

Nothing else is shipped: no shell, no package manager, no CA bundle (the proxy speaks HTTP/1.1 upstream only), no configuration. Measured size of the final image is recorded in the Evidence section below. Base-image alternatives considered and rejected are documented in the spec's design §5; the accepted trade-off for distroless is the absence of an interactive shell — troubleshooting techniques are listed below.

## Build

```sh
# Local platform image (arm64 on Apple Silicon hosts):
docker compose build rfi          # tags rfi-control:local

# Direct equivalent:
docker build -t rfi-control:local .
```

Build arguments: `RUST_VERSION` (default `1.95.0`), `APP_VERSION` (default `0.1.0`, stamped into OCI labels), `GIT_REVISION` (default `unknown`). For strict reproducibility, also pin the builder digest:

```sh
docker build \
  --build-arg RUST_VERSION=1.95.0@sha256:<digest-of-rust:1.95.0> \
  -t rfi-control:local .
```

`Cargo.lock` is committed and the build runs with `--locked`, so dependency versions are fixed by the repository. Manifests are copied before sources so dependency layers stay cacheable across source-only edits.

## Run

```sh
docker run --rm \
  -e RFI_UPSTREAM_URL=http://my-upstream:80 \
  -e RFI_PROXY_ADDR=0.0.0.0:8080 \
  -p 8080:8080 \
  rfi-control:local
```

Key points:

- The application's listener defaults bind loopback (`127.0.0.1`), which inside a container makes the port unreachable from outside. Any published or network-attached data plane must set `RFI_PROXY_ADDR=0.0.0.0:8080` (or another container-appropriate scope) explicitly. The control listener can stay on loopback unless another container must reach it.
- The control API is unauthenticated. Do not publish the control port to host or public interfaces; when another compose-network service needs live rule updates, bind it only to the container network as `compose.yaml` does (`RFI_CONTROL_ADDR=0.0.0.0:8081` with no `ports:` entry).
- The image works with a read-only root filesystem, `cap_drop: ALL`, and `no-new-privileges` — the process writes nothing to disk.
- Hardening example: `docker run --read-only --cap-drop ALL --security-opt no-new-privileges ...`.

## Runtime configuration

Precedence (application-defined): environment overrides beat the config file, which beats defaults.

| Variable | Meaning | Default in image |
|---|---|---|
| `RFI_UPSTREAM_URL` | Upstream origin the proxy forwards to (required unless the config file supplies `upstream_url`) | unset |
| `RFI_PROXY_ADDR` | Data-plane listener bind address | application default `127.0.0.1:8080` |
| `RFI_CONTROL_ADDR` | Control-plane listener bind address | application default `127.0.0.1:8081` |
| `RFI_CONFIG` | Path to a YAML/JSON startup config file | `/etc/rfi/rules.yaml` (absent file is tolerated) |
| `RFI_HEALTHCHECK_URL` | URL the image `HEALTHCHECK` probes | `http://127.0.0.1:8081/health` |
| `RUST_LOG` | `tracing_subscriber` env filter, e.g. `info` or `rfi_proxy=debug` | `info` |

### Volume-mounted configuration (read-only)

```sh
docker run --rm \
  -e RFI_UPSTREAM_URL=http://my-upstream:80 \
  -e RFI_PROXY_ADDR=0.0.0.0:8080 \
  -e RFI_CONFIG=/etc/rfi/rules.yaml \
  -v "$PWD/config/docker/rules.yaml:/etc/rfi/rules.yaml:ro" \
  -p 8080:8080 \
  rfi-control:local
```

`config/docker/rules.yaml` is the container-ready example (one delay rule on `/api/`, one abort rule on `/maintenance`); the full key and rule schema reference is `config/rules.example.yaml`. Rules may also be pushed live after startup with `POST /rules` against the control API — no restart, no rebuild.

## Healthcheck

The image declares:

```
HEALTHCHECK --interval=10s --timeout=3s --retries=3 --start-period=5s \
  CMD ["/usr/local/bin/rfi-healthcheck"]
```

The helper performs a real HTTP/1.1 `GET` against `RFI_HEALTHCHECK_URL` and exits 0 only on a `200` status line, so Docker's health status tracks the application's actual `/health` endpoint. Only liveness is probed: `GET /health` always returns `200 {"status":"ok"}` without touching the upstream. Readiness against the injected upstream is deliberately left as an operator-side probe (`GET /health?upstream=true`, bounded by `upstream_probe_timeout_ms`), because fault tests may intentionally make the upstream unreachable — making that path a liveness signal would kill healthy containers.

If you override the control listener (`RFI_CONTROL_ADDR=0.0.0.0:9090`), the probe still works: it connects to the loopback address inside the container unless you also set `RFI_HEALTHCHECK_URL=http://127.0.0.1:9090/health`.


## Local test stack (compose)

```sh
docker compose up -d upstream rfi                 # sidecar + disposable upstream (traefik/whoami)
docker compose --profile test run --rm client    # in-network acceptance assertions
docker compose --profile config up -d rfi-config # variant driven by a read-only mounted rules file
docker compose --profile config --profile test down --remove-orphans
```

The `client` profile asserts pass-through forwarding, live `POST /rules` updates, delay-fault timing, abort-fault status/body, `/stats` counter movement, rejection of invalid rule updates with prior behavior preserved, and health semantics. The one-shot script `scripts/docker-test.sh` drives the same suite plus build, size, non-root, negative-startup, and SIGTERM checks.

## Multi-platform build and release

The dependency tree is pure Rust, so both `linux/amd64` and `linux/arm64` musl static binaries build from the same Dockerfile; buildx maps `TARGETARCH` to the matching musl triple and runs each platform's builder under emulation where needed.

```sh
docker buildx create --name rfi-builder --use   # once

# Local single-platform build (native arm64 on Apple Silicon):
docker buildx build --platform linux/arm64 --load -t rfi-control:0.1.0 .

# Emulated cross-platform build (amd64 from an arm64 host; works, but slow):
docker buildx build --platform linux/amd64 --load -t rfi-control:0.1.0-amd64 .

# Release: multi-platform manifest with provenance/SBOM attestation:
docker buildx build \
  --platform linux/amd64,linux/arm64 \
  --sbom=true --provenance=mode=max \
  --build-arg GIT_REVISION=$(git rev-parse HEAD) \
  -t ghcr.io/<owner>/rfi-control:0.1.0 \
  -t ghcr.io/<owner>/rfi-control:latest \
  --push .
```

The runtime base `gcr.io/distroless/static-debian12` is a multi-arch image; buildx resolves the correct per-arch digest automatically. Builder-stage runs for a non-native platform execute under emulation; they are functional but slow (the arm64 dependency compile took roughly 10–12 minutes on this host against about 30 seconds natively). Native-per-platform release runners or a future CI pipeline (deferred by decision D-07) are the documented follow-up.

## Troubleshooting

- **Logs**: `docker logs <container>`; raise verbosity with `RUST_LOG=debug`. Application logs never include header values, queries, or bodies.
- **No shell on purpose** (distroless): there is no `docker exec ... sh`. Use the HTTP control plane (`/health`, `/rules`, `/stats`) for introspection — that is the designed diagnostic surface.
- **File extraction**: `docker cp <container>:/usr/local/bin/rfi-control ./rfi-control` still works without a shell when the container runs.
- **Image layer review**: `docker history rfi-control:local` and `docker image inspect rfi-control:local` (labels, `User`, healthcheck config).
- **Container unreachable from outside**: the application binds loopback by default; set `RFI_PROXY_ADDR=0.0.0.0:8080` (see Run).
- **Container exits immediately with a config error**: startup rule/config validation fails fast (exit code 1) with the problem list in the logs — expected behavior for missing `RFI_UPSTREAM_URL`, unparseable config files, or invalid initial rules. Fix the env/mounted file; the image carries no fallback upstream.
- **Healthcheck stuck unhealthy**: confirm the control listener address and that `RFI_HEALTHCHECK_URL` matches it; `docker inspect -f '{{json .State.Health}}' <container>` shows recent probe output including the helper's stderr.
- **`docker stop` hangs / exit 137**: should not occur — SIGTERM is handled and shuts down promptly (see Evidence). If you wrap the entrypoint in a shell script, use `exec` so the binary remains PID 1 and receives signals directly.
- **Shell-capable alternative**: if interactive debugging inside the container is ever required, the spec records the approved fallback of an Alpine-based variant (~7 MiB, busybox `wget` healthcheck) with the same static binary; it is intentionally not shipped as the default.

## Security notes

- Non-root numeric user `65532:65532`; ports are unprivileged (>1024).
- Read-only root filesystem compatible; no capabilities required; `cap_drop: ALL` and `no-new-privileges` verified in compose.
- No secrets or environment-specific values are baked into any image layer (verified by `docker history` review). The upstream URL and all configuration are runtime inputs.
- The control plane stays private to the container network in every shipped example; it is unauthenticated and must not be published publicly.

## Evidence (executed acceptance run)

Executed on 2026-12-17 by `sh scripts/docker-test.sh` on the development host (macOS, Docker 29.4.0, buildx v0.33.0, Compose v5.1.2, OrbStack daemon whose server platform is linux/amd64). The script prints one PASS/FAIL line per check and exits non-zero on any failure; its final line was `ALL DOCKER ACCEPTANCE CHECKS PASSED`.

| Criterion | Executed result |
|---|---|
| AC-01 build, amd64 | Native `linux/amd64` image built via `docker compose build rfi` (tag `rfi-control:local`) |
| AC-01 build, arm64 | `docker buildx build --platform linux/arm64 --load -t rfi-control:arm64-test .` completed; exported manifest-list digest `sha256:5cc0440e...` |
| AC-02 image size | `rfi-control:local` (linux/amd64): 2,650,249 bytes ≈ 2.5 MiB; `rfi-control:arm64-test`: 2,560,209 bytes. Base: distroless/static-debian12 |
| AC-03 container start | Startup logs show `proxy listener bound` and `control listener bound` under compose-provided bind scopes |
| AC-04 non-root | Image `User=65532:65532` and the running compose container executed as `65532:65532` (distroless has no shell, so verification is via image/inspect config plus successful unprivileged execution) |
| AC-05 pass-through | Client asserted HTTP 200 plus upstream body marker through `rfi:8080` |
| AC-06 faults + stats | Delay rule asserted `time_total ≥ 0.25 s`; abort rule asserted status 503 and injected body; `/stats` showed nonzero `passed`, `delayed`, `aborted` counters |
| AC-07 live updates | `POST /rules` accepted (`"count":2`); subsequent requests changed behavior; invalid set rejected with HTTP 400 and prior abort behavior preserved |
| AC-08 health | Docker health status reached `healthy`; direct `GET /health` returned 200 with `{"status":"ok"}` |
| AC-09 config mount | Read-only mounted `config/docker/rules.yaml` drove delay (`/api/`) and abort (`/maintenance`) behavior in the `rfi-config` service |
| AC-10 SIGTERM | `docker stop` returned in ~0 s; container exit code 0; logs contain `shutdown signal received; exiting` |
| AC-11 negative startup | `docker run` without upstream config exited code 1 with the missing-upstream configuration error in logs |
| AC-12 layer hygiene | `docker history --no-trunc` scan for `RFI_UPSTREAM_URL`/secret-like content: clean |
| Quality gates | `cargo fmt --check`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`, and `cargo test --workspace` (55 tests: 6 config + 10 integration + 34 core + 5 proxy) all pass after the SIGTERM and healthcheck-helper source changes |

Platform note: this host's Docker daemon serves linux/amd64 natively and linux/arm64 through emulation, so the behavioral runtime smoke ran against the native amd64 image while the arm64 image was build-verified (static musl binaries, no arch-specific runtime content). On arm64-native hosts the same script executes the same runtime suite against the arm64 image unchanged.

