# Tasks — Dockerization of the Rust Fault Injector Sidecar

Status: Implemented and verified 2026-12-17. All Phase 0 decisions were approved by the user ("lets do it") on the recommended options: distroless/static runtime base with the compiled `rfi-healthcheck` helper, Alpine variant documented only (not shipped), manifest-first caching without `cargo-chef`, and release commands staying manual (CI deferred). Evidence per task is listed inline; the executed acceptance summary is `docs/DOCKER.md` §Evidence.

## Phase 0 — Decisions and approval
- [x] Present the design and decision register D-01..D-07 to the user. Approved as recommended on 2026-12-17.
- [x] Freeze the selected base image and healthcheck mechanism. Chosen: `gcr.io/distroless/static-debian12` + std-only `rfi-healthcheck` bin probing the real `GET /health`. Rejected with reasons: debian-slim+curl (size), scratch (no provenance/passwd conveniences over distroless), alpine/busybox (kept as documented troubleshooting fallback only).

## Phase 1 — Approved source/metadata changes
- [x] Add `rust-toolchain.toml` pinning stable 1.95.0. Verified: rustup resolved `1.95.0-x86_64-apple-darwin` during the gate run.
- [x] Add `authors = ["Rudy Ryanto"]` to `[workspace.package]`. Verified: compiles across all three crates; OCI label `org.opencontainers.image.authors=Rudy Ryanto` present on the built image.
- [x] Implement SIGTERM handling in `crates/control/src/main.rs` (SIGINT/SIGTERM race via `tokio::select!`, cfg(unix) guarded, unchanged exit semantics, PID-1 rationale documented in-code). Verified: workspace gates clean; runtime evidence AC-10.
- [x] Add the std-only `rfi-healthcheck` bin target (`crates/control/src/bin/rfi-healthcheck.rs`; env-driven `RFI_HEALTHCHECK_URL`). Verified: builds and drives Docker's HEALTHCHECK to `healthy` in the executed suite.

## Phase 2 — Dockerfile and build context
- [x] Write `.dockerignore` (target/, .git/, .kiro/, docs/, config/, scripts/, .DS_Store, compose/README/AGENTS). Verified: build context transfer reported ~113 KB.
- [x] Write the multi-stage `Dockerfile`: pinned `rust:1.95.0` builder, TARGETARCH→musl triple mapping, musl-tools install, manifest-first caching with stub sources, `cargo build --release --locked --bins` with `+crt-static` and symbol strip, static-link assertion (no ELF `INTERP` segment), distroless/static runtime with `--chown=65532:65532` copies, OCI labels (author Rudy Ryanto, version, revision), `USER 65532:65532`, `HEALTHCHECK` exec-array, exec-form `ENTRYPOINT`. Verified: AC-01 native amd64 build (size 2,650,249 bytes ≈ 2.5 MiB) and AC-02 recorded.
- [x] Build the second platform leg under emulation (`docker buildx build --platform linux/arm64 --load`). Verified: completed; arm64 image 2,560,209 bytes; manifest-list digest exported.
- [x] Inspect `docker history --no-trunc` for config/secret-looking layer content. Verified: clean scan (AC-12).

## Phase 3 — Compose stack and configuration examples
- [x] Write `compose.yaml`: `upstream` (traefik/whoami:v1.11), hardened `rfi` (read_only, cap_drop ALL, no-new-privileges, control port not published), profile-gated `rfi-config` read-only mount service, and profile-gated `client` acceptance suite. Verified: `docker compose config` validates; stack reached healthy.
- [x] Write `config/docker/rules.yaml` container-ready example (delay on `/api/`, abort on `/maintenance`). Verified live by the mount test (AC-09).
- [x] Write `scripts/docker-test.sh` executing AC-01..AC-12 with per-check PASS/FAIL lines and a non-zero exit on failure. Verified: final line `ALL DOCKER ACCEPTANCE CHECKS PASSED`.

## Phase 4 — Container lifecycle and health wiring
- [x] AC-03: startup logs show both listeners bound with compose bind scopes.
- [x] AC-04: image and running container user `65532:65532` (distroless verification method documented).
- [x] AC-08: Docker health status `healthy`; `/health` returns 200 `{"status":"ok"}`.
- [x] AC-10: `docker stop` ~0 s, exit code 0, shutdown log line present.
- [x] AC-11: missing-upstream startup exits 1 with the documented configuration error.

## Phase 5 — Behavioral acceptance runs
- [x] AC-05: pass-through forwarding asserted (200 + upstream body marker).
- [x] AC-06: delay timing ≥0.25 s asserted; abort status 503 + injected body; stats counters nonzero for passed/delayed/aborted.
- [x] AC-07: live `POST /rules` accepted (`"count":2`) and behavior changed; invalid set rejected with 400 and prior behavior preserved.
- [x] AC-09: read-only mounted rules file drives both fault behaviors in `rfi-config`.
- [x] AC-01 evidence: both platform builds executed and recorded (see Phase 2 and docs Evidence). Runtime smoke executed on the daemon's native platform (linux/amd64); the arm64 image is build-verified — stated explicitly in `docs/DOCKER.md` rather than claimed as runtime-verified.

## Phase 6 — Documentation and closure
- [x] Write `docs/DOCKER.md`: image contents and measured size, build commands (incl. digest-pinning option), run commands and loopback-bind pitfall, env reference (`RFI_*`, `RUST_LOG`, `RFI_HEALTHCHECK_URL`), volume-mounted configuration guide, healthcheck/readiness guidance, troubleshooting (distroless inspection techniques, Alpine fallback note), multi-platform build/release commands (buildx, SBOM/provenance), security notes, and the executed evidence table.
- [x] Add the Docker quick-start section to `README.md` linking `docs/DOCKER.md`.
- [x] Re-run quality gates after source changes: `cargo fmt --check` pass; `cargo clippy --workspace --all-targets --all-features -- -D warnings` pass; `cargo test --workspace` 55/55 pass.
- [x] Cross-check AC-01..AC-12 against executed command/output evidence (docs/DOCKER.md §Evidence); one honesty note recorded (arm64 runtime smoke not executed on this amd64-native daemon).
- [x] Final spec review: no application behavior changed beyond the approved SIGTERM lifecycle fix; documentation drift addressed in README and docs/DOCKER.md; spec statuses updated.
