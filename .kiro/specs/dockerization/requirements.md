# Requirements — Dockerization of the Rust Fault Injector Sidecar

Status: Implemented and verified 2026-12-17. Decision register D-01..D-07 resolved as recorded in `tasks.md` Phase 0; acceptance evidence for AC-01..AC-12 is in `docs/DOCKER.md` §Evidence. Grounded in a full workspace inspection performed 2026-12-17 (see `design.md` §2); no port, binary name, or configuration mechanism below is assumed. Author: Rudy Ryanto.

## User story
As an operator or developer, I want to run the completed Rust Fault Injector Sidecar as a production-ready Docker container, so that I can deploy it next to a client service (sidecar pattern) or in local test stacks, configure it entirely at runtime (environment variables plus read-only mounted configuration), and get the smallest safe image with non-root execution and correct container lifecycle behavior.

## Verified starting-point facts (inspection, not assumptions)
- Binary: `rfi-control`, produced by the `rfi-control` package (`crates/control/src/main.rs`, implicit bin target). Workspace members: `rfi-core`, `rfi-proxy`, `rfi-control`.
- Toolchain: Rust 1.95.0 locally; edition 2024 requires ≥ 1.85. No `rust-toolchain` file exists yet.
- Runtime dependencies: pure-Rust stack (Tokio, Hyper, Axum, Serde, `serde_yaml`, `tracing`, `thiserror`). No OpenSSL, no C libraries; the GNU-target binary links only glibc-family system libraries. HTTP upstream only (no TLS client), so no CA certificate bundle is required.
- Listeners (defaults, loopback-bound): proxy (data plane) `127.0.0.1:8080`; control API `127.0.0.1:8081`. Both overridable.
- Configuration mechanism: precedence env > file > defaults. File via `--config <path>` or `RFI_CONFIG` (YAML or JSON of the same shape). Env overrides: `RFI_UPSTREAM_URL`, `RFI_PROXY_ADDR`, `RFI_CONTROL_ADDR`. Keys: `upstream_url`, `proxy_addr`, `control_addr`, `max_body_bytes`, `upstream_timeout_ms`, `upstream_probe_timeout_ms`, `rng_seed`, `rules`. Startup rule validation fails fast with exit code 1.
- Health endpoint: `GET /health` on the control API returns HTTP 200 `{"status":"ok"}` (local liveness, no upstream dependency); `GET /health?upstream=true` additionally returns a bounded upstream reachability field, still HTTP 200.
- Signals: `main.rs` awaits `tokio::signal::ctrl_c()` (SIGINT) only. There is **no SIGTERM handler**. Docker's `stop`/`rm` send SIGTERM; as PID 1 without a handler the signal would be ignored until the kill timeout.
- CI/CD: none exists (no `.github/`), so release commands are documented procedures, not pipeline jobs.
- Local tooling available for verification: Docker 29.4.0, buildx v0.33.0, Compose v5.1.2 on macOS (arm64 host).

## Functional requirements
- FR-01: A multi-stage `Dockerfile` builds the workspace from an official pinned Rust builder image and produces a minimal runtime image containing only what the `rfi-control` binary needs.
- FR-02: The image runs as a dedicated non-root user (numeric UID/GID so it works on minimal bases without `/etc/passwd`).
- FR-03: The container entrypoint is the `rfi-control` binary in exec form (PID 1), with no wrapper that breaks signal delivery.
- FR-04: `docker stop` (SIGTERM) and Ctrl-C (SIGINT) both trigger the application's shutdown path and a prompt, clean container exit.
- FR-05: All runtime configuration is injectable without rebuilding: `RFI_UPSTREAM_URL`, `RFI_PROXY_ADDR`, `RFI_CONTROL_ADDR`, `RFI_CONFIG`, and tracing filter env (`RUST_LOG`) are honored.
- FR-06: Configuration files can be supplied via a read-only volume mount (e.g. mounted at `/etc/rfi/rules.yaml` and referenced by `RFI_CONFIG`), including under a read-only root filesystem.
- FR-07: The image defines a `HEALTHCHECK` that exercises the application's real `GET /health` control endpoint (liveness semantics, HTTP 200 `{"status":"ok"}`), configurable via environment so it stays correct if the control address changes.
- FR-08: A `compose.yaml` supports local end-to-end testing: the sidecar plus a disposable upstream plus a test client that drives the acceptance criteria.
- FR-09: The image is buildable for `linux/amd64` and `linux/arm64` (pure-Rust dependencies permit both) using documented `docker buildx` commands.
- FR-10: A `.dockerignore` keeps build context minimal (target/, .git/, .kiro/, docs/, .DS_Store, etc.).
- FR-11: Image metadata (OCI labels) records author **Rudy Ryanto**, a short description, source URL, and licenses; the Cargo workspace manifest carries the same author.
- FR-12: `docs/DOCKER.md` documents build, run, environment-variable and volume configuration, healthcheck, troubleshooting (including the loopback-bind pitfall and control-plane exposure warning), multi-platform release commands, and versioned tagging.

## Non-functional requirements
- NFR-01: Smallest practical image size consistent with a working healthcheck and supported architectures; selected base image and size measurement recorded in `docs/DOCKER.md`.
- NFR-02: Build reproducibility: pinned builder image tag, `Cargo.lock` committed and built with `--locked`, fixed build flags, and no network fetches beyond the pinned registry state at build time.
- NFR-03: No secrets or environment-specific values are baked into the image; no `ENV` entry carries credentials or concrete upstream hosts; the upstream URL is always runtime-provided.
- NFR-04: Layer hygiene: minimal layer count, no package installation in the runtime stage, no shell/toolchain leakage into the runtime image (unless the approved base explicitly includes a shell for troubleshooting, documented as a trade-off).
- NFR-05: Application source code is not modified except for the specific container-lifecycle incompatibility surfaced by this work (SIGTERM handling) plus metadata (workspace `authors`), and any optional healthcheck helper binary — each requiring prior design approval.
- NFR-06: Containers are operable hardened by default: `read_only` root filesystem and `cap_drop: ALL` work with the image; control plane stays private to the container network unless explicitly published.

## Acceptance criteria (must be executed, not asserted)
- AC-01: `docker build` completes for `linux/arm64`; `docker buildx build --platform linux/amd64` also completes (emulated on this host, documented as such).
- AC-02: The built image size is measured and recorded, with the base-image choice and alternatives documented.
- AC-03: `docker run` starts the container and startup logs show both listeners bound with container-appropriate addresses.
- AC-04: `docker exec <id> id -u` (or equivalent) shows the process runs as the non-root UID/GID.
- AC-05: Through the proxy port, a forwarded request returns the upstream's response (pass-through verified end to end).
- AC-06: A delay rule demonstrably delays a forwarded request; an abort rule returns the injected status/body without contacting upstream; `GET /stats` counters move accordingly.
- AC-07: `POST /rules` to the control API changes fault behavior of subsequent proxy requests without restart (live update verified inside the container stack).
- AC-08: The container health endpoint test and Docker's health status both report healthy; killing the control listener's process semantics is out of scope (no synthetic kill-switch exists).
- AC-09: A rules file supplied through a read-only bind mount is loaded at startup (verified by rule behavior and startup logs).
- AC-10: `docker stop` returns within the grace period with exit evidence of the shutdown path (shutdown log line present; no SIGKILL-timeout).
- AC-11: Starting the container with neither `RFI_UPSTREAM_URL` nor a config file providing `upstream_url` fails fast with the documented configuration error (negative case).
- AC-12: The image contains no secrets/environment-specific values (inspected via `docker history`/`docker inspect` review).

## Decision register (open, approval required before implementation)
- D-01: Runtime base image choice (static/distroless vs Alpine vs BusyBox/musl vs Debian-slim) and, with it, how the healthcheck is implemented (see `design.md` §5–§6).
- D-02: Approval of the SIGTERM handling source change in `crates/control/src/main.rs` (see `design.md` §8) — required to satisfy FR-04/AC-10.
- D-03: Approval of adding `authors = ["Rudy Ryanto"]` to `[workspace.package]` and OCI labels (FR-11).
- D-04: Optional compiled healthcheck helper binary (`rfi-healthcheck`) if the approved base image cannot run a shell-based probe (design §6).
- D-05: Whether to also provide an Alpine troubleshooting-friendly image variant alongside the minimal default, or only document the trade-off.
- D-06: Build-layer caching approach (plain manifest-first build vs `cargo-chef`), decided in design §7.
- D-07: CI integration scope: none exists today; record that release commands in `docs/DOCKER.md` are manual, and defer a pipeline to a separate feature.
