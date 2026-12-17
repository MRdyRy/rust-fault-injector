---
name: cargo-workspace
description: Organize crates, dependencies, features, and build commands in a maintainable Cargo workspace.
---

# Cargo Workspace

## Purpose
Provide a predictable repository layout and reproducible build/test workflow for the modular MVP.

## Scope
- Workspace layout
- Dependency versions
- Features and profiles
- Build and lint commands
- Dependency audits

## Engineering Guidelines
1. Use a workspace with clearly separated core, proxy, and control crates; add an application/binary crate when composition responsibilities warrant it.
2. Centralize shared dependency versions in workspace.dependencies where supported and keep crate dependencies minimal.
3. Set workspace edition and minimum supported Rust version deliberately and document them.
4. Use feature flags only for meaningful optional capabilities; do not create flags for every internal module.
5. Keep default features suitable for the MVP binary and ensure library crates compile independently.
6. Add CI commands for fmt, clippy, test, and build.
7. Review cargo tree when adding dependencies and avoid duplicate versions where practical.
8. Document the canonical local development commands in CONTRIBUTING.md or README.

## Anti-Patterns
- One giant crate with accidental cross-layer coupling.
- Unnecessary dependency duplication.
- Features that multiply untested build configurations.
- Undocumented minimum Rust version.
- Committing generated build artifacts.

## Testing and Verification
- Run cargo check --workspace --all-targets.
- Run cargo test --workspace.
- Run cargo clippy with warnings denied.
- Verify each library crate builds without depending on the binary crate.

## Definition of Done
- The implementation follows this skill's scope and engineering guidelines.
- Relevant tests cover normal behavior, boundary cases, and failure paths.
- No unresolved compiler, formatter, or Clippy warnings are introduced.
- Public behavior and non-obvious decisions are documented.
- The change does not violate the workspace architecture or MVP scope.
