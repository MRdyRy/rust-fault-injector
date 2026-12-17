---
name: modular-architecture
description: Maintain strict boundaries between core domain logic, proxy data plane, and control plane.
---

# Modular Architecture

## Purpose
Keep the product extensible for future CLI, TUI, dashboard, and automation clients without coupling the core to a specific HTTP framework.

## Scope
- Crate boundaries and dependency direction
- Domain interfaces
- Application composition
- Configuration and runtime wiring
- Architecture decision records

## Engineering Guidelines
1. Use a Cargo workspace with separate crates for core, proxy, and control. The binary/application composition layer may live in a small app crate or the workspace root.
2. core owns rules, matching, fault definitions/execution policy, statistics abstractions, and domain errors. It must not depend on Axum, Hyper server adapters, UI code, or transport-specific request types.
3. proxy depends on core and HTTP transport libraries. It adapts an HTTP request into a core request context, executes the selected action, and forwards or responds.
4. control depends on core and Axum. It validates API input, invokes application services, and serializes API responses; it must not implement matching or fault semantics itself.
5. Share application-facing traits or service objects rather than allowing control and proxy to reach into each other's modules.
6. Keep process startup, dependency construction, signal handling, and graceful shutdown in the composition layer.
7. Record decisions that affect public behavior or crate boundaries in concise ADRs under docs/adr/.
8. Prevent circular dependencies and avoid a generic plugin framework in the MVP unless a concrete requirement justifies it.

## Anti-Patterns
- Core importing Axum or Hyper types.
- Control plane directly mutating internal rule collections.
- Proxy implementing a second copy of rule matching.
- Cross-crate access to private implementation state.
- Premature abstraction for hypothetical future protocols.

## Testing and Verification
- Run cargo tree and review dependency direction.
- Add architecture tests or compile-time checks where practical.
- Test core without starting an HTTP server.
- Verify proxy and control can be composed independently around shared core services.

## Definition of Done
- The implementation follows this skill's scope and engineering guidelines.
- Relevant tests cover normal behavior, boundary cases, and failure paths.
- No unresolved compiler, formatter, or Clippy warnings are introduced.
- Public behavior and non-obvious decisions are documented.
- The change does not violate the workspace architecture or MVP scope.
