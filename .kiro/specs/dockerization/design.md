# Design — Dockerization of the Rust Fault Injector Sidecar

Status: Implemented and verified 2026-12-17. Author: Rudy Ryanto. Companion docs: `requirements.md` (FR/NFR/AC numbering referenced below), `tasks.md`. Approved decisions: distroless/static runtime with the `rfi-healthcheck` helper (D-01/D-04), SIGTERM source change (D-02), author metadata (D-03), Alpine variant documented only (D-05), manifest-first caching (D-06), manual release commands (D-07).

## 1. Scope and constraints
Package the completed sidecar binary into a production-ready image. Non-goals: CI pipelines (D-07, deferred), TLS support, config hot reload, dashboards, Kubernetes manifests/charts. Application behavior must not change; the only permitted source change is container lifecycle compatibility (§8) plus metadata (§9), pending approval (requirements D-02/D-03).

## 2. Inspection findings that drive the design
| Question | Observed fact | Design consequence |
|---|---|---|
| Binary to package | `rfi-control` (implicit bin target of package `rfi-control`) | Copy `/target/<triple>/release/rfi-control` only; no `cargo install` artifacts needed |
| Toolchain | rustc/cargo 1.95.0 local; edition 2024 (needs ≥1.85); no `rust-toolchain` file | Pin builder to `rust:1.95.0`; add a `rust-toolchain.toml` pinning 1.95.0 so host builds match the image |
| System-library deps | Pure-Rust deps; no OpenSSL/ring/libc-adjacent C libs; HTTP-only upstream (no CA certs needed) | Static musl link is feasible; runtime base needs no packages, no `apt-get`, no certificates |
| Listener defaults | proxy `127.0.0.1:8080`, control `127.0.0.1:8081` (loopback by security design) | Image cannot rely on defaults; container entrypoint env must set bind scopes explicitly (§7) |
| Configuration | env > file > defaults; `RFI_CONFIG`/`--config`; env vars `RFI_UPSTREAM_URL`, `RFI_PROXY_ADDR`, `RFI_CONTROL_ADDR` | Full runtime configurability already exists; image ships zero config (NFR-03) |
| Health | `GET /health` → 200 `{"status":"ok"}` (liveness, no upstream call); `?upstream=true` adds bounded probe | HEALTHCHECK targets liveness variant only; readiness probing documented as operator option |
| Signals | SIGINT handled via `tokio::signal::ctrl_c()`; **no SIGTERM handler** | Requires the source change in §8; without it, `docker stop` cannot satisfy FR-04/AC-10 |
| Stats/behavior | counters, atomic rule replacement via `POST /rules` | Container tests reuse the real API; no test hooks added to source |
| CI | none | Release = documented manual `buildx` procedure (`docs/DOCKER.md`) |

## 3. Deliverables and file layout
```text
Dockerfile                  # multi-stage: pinned Rust builder → minimal runtime
.dockerignore               # excludes target/, .git/, .kiro/, docs/, config examples, .DS_Store
compose.yaml                # sidecar + disposable upstream + one-shot test client (test profile)
rust-toolchain.toml         # pins 1.95.0 for host parity with the builder image
config/docker/rules.yaml    # container-ready example ruleset for read-only mount demos
docs/DOCKER.md              # build/run/config/troubleshooting/release documentation
scripts/docker-test.sh      # executes AC-01..AC-12 and prints an evidence table (optional runner for compose)
```
No changes to `crates/core` or `crates/proxy`.

## 4. Builder stage
- Base: `docker.io/library/rust:1.95.0` (official, pinned minor.patch; Debian bookworm variant). The digest pinning option is documented in `docs/DOCKER.md` for stricter reproducibility.
- Add the musl target for the build platform triples: `rustup target add <triple>` for `x86_64-unknown-linux-musl` and `aarch64-unknown-linux-musl` as needed under buildx cross builds.
- Copy only manifests first (`Cargo.toml`, workspace member manifests, `Cargo.lock`), then sources; build with:
  - `cargo build --release --locked --target <musl-triple>` — `--locked` guarantees manifest/lock agreement (NFR-02),
  - `RUSTFLAGS="-C target-feature=+crt-static"` for a fully static PIE-less binary; `-C strip=symbols` via `CARGO_PROFILE_RELEASE_STRIP=symbols` (also keeps the local build unchanged),
  - `--bin rfi-control` so no dev artifacts are produced.
- Layer caching (D-06): default design is manifest-first ordering, which reuses the dependency-compile layer while manifests are unchanged. `cargo-chef` would improve cold-cache CI builds but adds a third-party build tool; chosen default is plain two-phase copy. Revisit only if a CI feature lands.
- The builder stage never ships: it is discarded by multi-stage selection.

## 5. Runtime base selection (D-01) — trade-off table
| Option | Approx. size | Shell/tools | Healthcheck | Signal behavior | Assessment |
|---|---|---|---|---|---|
| `gcr.io/distroless/static-debian12` | ~2 MiB | none | needs compiled helper (D-04) | exec-form entrypoint + our own SIGTERM handler (§8) | Smallest, strongest default posture; troubleshooting limited to `docker cp`/logs |
| `alpine:3` | ~7 MiB | ash, busybox `wget` | `wget -qO- http://127.0.0.1:$PORT/health` | same | Slightly larger; trivial healthcheck and troubleshooting shell; musl static binary runs unchanged |
| `busybox:musl` | ~1–5 MiB | sh, wget | same as alpine | same | Smallest with a usable `wget`; less maintained base, smaller ecosystem than Alpine |
| `debian:bookworm-slim` + curl | ~85 MiB | bash, curl | curl-based | same | Fails NFR-01; rejected |
| `scratch` | ~0 MiB | none | needs helper | PID-1 numeric user only | Maximum minimalism but no base passwd/resolv conveniences; distroless/static already provides the same guarantees (nonroot user, tzdata-less static content) with auditable provenance |

**Recommendation (needs approval):** default image = distroless/static with the tiny compiled healthcheck helper (`rfi-healthcheck`, §6) — best size + provenance + hardening fit. Provide an *optional documented* second `Dockerfile.alpine` variant (D-05) only if the user wants a shell-capable troubleshooting image; compose tests target the default image. If the user prefers zero added binaries, fall back to Alpine as the single base and use busybox `wget` for the healthcheck; all acceptance criteria remain verifiable either way.

## 6. Healthcheck design (FR-07)
- Target: control plane liveness route `GET /health`, expecting HTTP 200. Address inside the container defaults to `http://127.0.0.1:8081/health`, overridable with env `RFI_HEALTHCHECK_URL` so changed control addresses keep the probe correct.
- Chosen mechanism depends on D-01/D-04:
  - distroless path: a `[[bin]]`-only helper crate or second bin target compiled in the same builder stage from ~40 lines of std-only Rust (`std::net::TcpStream` + minimal HTTP/1.1 request; exits 0 on `200` line, non-zero otherwise). No new runtime dependency, static like the main binary.
  - alpine path: `HEALTHCHECK CMD wget -q -O /dev/null "$RFI_HEALTHCHECK_URL" || exit 1`.
- Docker parameters: `interval=10s`, `timeout=3s`, `retries=3`, `start_period=5s`. Only the liveness variant is used; `?upstream=true` stays an operator-side readiness probe (documented), because container liveness must not depend on the injected upstream (which is often deliberately failing during chaos tests).

## 7. Runtime configuration and entrypoint
- `USER 65532:65532` (numeric; matches distroless `nonroot`; ports >1024 so unprivileged binding is fine).
- `ENTRYPOINT ["/usr/local/bin/rfi-control"]` (exec form; PID 1 is the binary; no shell wrapper so signals reach it).
- Image declares **no** baked `RFI_UPSTREAM_URL` or config path values beyond a safe default `RFI_CONFIG=/etc/rfi/rules.yaml` (optional-file semantics: absent file is tolerated by the app, so the default never breaks startup).
- Documented container invocation pattern:
  - `RFI_PROXY_ADDR=0.0.0.0:8080` — data plane must bind a non-loopback scope only when published/attached; compose sets this.
  - `RFI_CONTROL_ADDR` — stays loopback by default inside the container; compose sets `0.0.0.0:8081` **without** publishing the port, reachable only on the compose network for live-rule updates from the test client; `docs/DOCKER.md` repeats the security steering rule: the control API is unauthenticated and must not be published publicly.
- Read-only mounts: config file mounted at `/etc/rfi/rules.yaml:ro`; app reads it once at startup, writes nothing, so `read_only: true` root filesystem plus tmpfs-free operation works (verified in tests).
- Observability: `RUST_LOG` is honored by the existing `tracing_subscriber` env filter and documented.

## 8. Required source change — SIGTERM (D-02 approval)
Finding: `crates/control/src/main.rs` awaits only `tokio::signal::ctrl_c()`. Docker `stop`, Compose `down`, and all orchestrators deliver SIGTERM. With an exec-form entrypoint the binary is PID 1; an unhandled SIGTERM delivered to PID 1 is ignored, so the container would hang until Docker's kill timeout and exit 137 — violating FR-04 and AC-10. This is precisely the "Dockerization reveals a specific runtime incompatibility" case allowed by the workflow restrictions, so the change is designed here before any edit:
- Replace the single `ctrl_c().await` with a race of SIGINT (`ctrl_c`) and SIGTERM (`tokio::signal::unix::SignalKind::terminate()` behind `#[cfg(unix)]`, with the existing ctrl_c path retained for non-unix).
- Shutdown behavior otherwise unchanged: log the shutdown line, abort the two server tasks, exit 0.
- No new dependency: Tokio already ships the `signal` feature; `signal-hook-registry` is already in the lockfile.
- Verified by AC-10 (graceful stop timing and log evidence); a small unit-level note in the code comment documents the PID-1 rationale.

## 9. Metadata and authorship (D-03 approval)
- Add `authors = ["Rudy Ryanto"]` to `[workspace.package]` (propagates to crates; `cargo metadata` reflects it).
- OCI labels on the runtime stage: `org.opencontainers.image.title`, `.description`, `.authors="Rudy Ryanto"`, `.version` (= workspace version via `ARG`), `.licenses="MIT"`, `.source` (repository URL), `.revision` (build-time git SHA `ARG`, optional).
- No layer other than `LABEL` is introduced for metadata.

## 10. Multi-platform strategy (FR-09 / AC-01)
- Targets: `linux/arm64` (native on this Apple-Silicon host) and `linux/amd64` (QEMU-emulated via `docker buildx` — allowed for the pure-Rust musl builds; emulation slowness documented).
- Builder installs the musl target for each target triple; runtime stage selects `distroless/static-debian12` (multi-arch manifest, correct per-arch digest pulled automatically).
- Release procedure (documented, manual per D-07): `docker buildx create --use` once, then `docker buildx build --platform linux/amd64,linux/arm64 --sbom=true --provenance=mode=max -t ghcr.io/<owner>/rfi-control:<version> --push .`, with local-load variant using `--load` for single-platform runs.

## 11. Compose design (FR-08)
Services:
- `upstream`: disposable multi-arch HTTP responder (e.g. `traefik/whoami`) standing in for the real upstream on the compose network.
- `rfi`: built from `Dockerfile`; env `RFI_UPSTREAM_URL=http://upstream:80`, `RFI_PROXY_ADDR=0.0.0.0:8080`, `RFI_CONTROL_ADDR=0.0.0.0:8081` (network-private; control port not published); optional `RFI_CONFIG=/etc/rfi/rules.yaml` with a read-only bind of `config/docker/rules.yaml` exercised via a compose profile; `read_only: true`, `cap_drop: ["ALL"]`, `security_opt: ["no-new-privileges:true"]`, `init: false` (binary is PID 1 and handles signals itself), ports published only for the proxy plane.
- `client` (`curlimages/curl`, profile `test`): runs the scripted acceptance sequence — pass-through, delay-rule timing, abort-rule status/body, `GET /stats` counter assertions, `POST /rules` live update followed by re-verification — exiting non-zero on any failed assertion so compose exit codes are meaningful.
Compose defaults keep startup safe; the `test` profile gates anything that mutates rules.

## 12. Security review
- Non-root numeric user; no capability requirement; read-only root FS compatible; no secrets in image layers (`docker history` inspected in AC-12); upstream URL and rules are runtime inputs; control plane never published by default; logs unchanged (no header/body values). All points map to the workspace security steering.

## 13. Testing strategy (maps to AC-01..AC-12)
Every criterion is executed by `scripts/docker-test.sh` (or compose `test` profile) with output captured into `docs/DOCKER.md` evidence notes:
- Build: arm64 native build; amd64 emulated build; size measurement (`docker image inspect`).
- Runtime: container start + startup log assertion; `id -u` (via `docker exec` on the compose service; for distroless without shell, verified through documented `USER` layer inspection plus a compose `user:`-override start attempt proving 65532 works — noted as the verification method in docs).
- Data plane: curl through published proxy port to upstream response equality.
- Faults: delay rule (elapsed-time band with generous margins per testing steering) and abort rule (status/body equality) applied via the mounted/configured rules; stats counter assertions before/after.
- Live update: `POST /rules` from the client service, then behavioral re-verification.
- Health: healthcheck status reaches `healthy`; direct `/health` assertion of 200/`{"status":"ok"}`.
- Config mount: read-only bind of the container-ready YAML; behavior asserted from its rules; also negative startup case (no upstream configured → non-zero exit with the documented config error).
- Signals: `docker compose stop` (or `docker stop`) bounded by grace period; shutdown log line present; exit code 0; no 137.
- Multi-arch: both platform builds succeed; runtime smoke executed at least on the native arm64 image (emulated runtime smoke for amd64 optional and documented).
- Evidence honesty: no AC is marked passed without the executed command and its captured output, per workspace testing steering.

## 14. Risks
- QEMU emulation of the amd64 build on arm64 hosts is slow but functional; documented, with CI (D-07) as the eventual fix.
- distroless troubleshooting friction (no shell) — mitigated by structured logs, `docker cp`, the documented Alpine alternative (D-05), and unchanged HTTP control endpoints.
- musl static link: dependency set is pure Rust, so no known incompatibility; if a symbol issue surfaces at build time, fall back to `distroless/cc` with GNU target — decision point recorded here rather than improvised later.
- `rust:1.95.0` tag drift within the patch (Debian base updates) — digest pinning documented for strict reproducibility.
