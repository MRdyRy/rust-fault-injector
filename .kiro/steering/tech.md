---
inclusion: always
---

# Technology and Platform Constraints

- Language: stable Rust; use the repository's pinned toolchain policy once established.
- Async runtime: Tokio.
- HTTP proxy: Hyper HTTP/1.1 (or a compatible, justified adapter); control API: Axum is the preferred MVP choice.
- Serialization/config: Serde; support JSON API payloads and optional JSON/YAML startup config only when implemented and tested.
- Logging/diagnostics: `tracing` and `tracing-subscriber`.
- Shared state: prefer immutable snapshots published through `Arc` plus a low-contention swap/read strategy. `Arc<RwLock<_>>` is acceptable only with short critical sections and no lock held over await; evaluate `arc-swap` if justified.
- Error handling: typed domain errors; use `thiserror` where helpful. Avoid panics in request/control paths.
- Tests: unit, integration, and property/statistical tests where appropriate. Use deterministic RNG/clock seams rather than flaky timing assertions.
- Quality gates: `cargo fmt --check`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`, and `cargo test --workspace` (adapt only with documented reason).

Do not add dependencies without explaining the capability, maintenance cost, and alternatives in the design or PR notes. Keep dependency versions centralized where the workspace structure supports it.
