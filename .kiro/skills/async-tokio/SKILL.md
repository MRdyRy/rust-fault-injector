---
name: async-tokio
description: Design non-blocking asynchronous execution and concurrency using Tokio.
---

# Async Tokio

## Purpose
Keep the proxy and control plane responsive under concurrent traffic. This skill governs async task design, cancellation, synchronization, timeouts, and runtime-safe operations.

## Scope
- Tokio runtime and task lifecycle
- Async I/O and cancellation
- Shared state synchronization
- Timeouts and task supervision
- Avoiding blocking work on runtime workers

## Engineering Guidelines
1. Use Tokio async I/O for network operations; never perform blocking socket or file operations on a Tokio worker thread.
2. Do not hold std::sync::Mutex/RwLock guards across an await point. Prefer short synchronous critical sections, tokio::sync locks when a guard must cross await, or immutable snapshot publication.
3. Keep request-path rule reads short and contention-free. Prefer ArcSwap snapshots or an equivalent read-optimized design if profiling shows RwLock contention; otherwise keep the simpler design.
4. Use tokio::time::sleep for injected delay so the delay does not block a worker thread.
5. Make cancellation behavior explicit. Dropping a request future should stop work where safe and must not leave detached tasks that continue forwarding or mutating request state unexpectedly.
6. Use bounded channels and explicit backpressure for background work. Avoid unbounded queues for logs, metrics, or control messages.
7. Apply timeouts to upstream connection and response operations, but keep injected delay semantics separate from upstream timeout semantics.
8. Spawn tasks only when concurrency or lifecycle isolation requires it; prefer structured ownership and retain JoinHandles for supervised background tasks.

## Anti-Patterns
- std::thread::sleep in async request handling.
- Holding locks while awaiting network I/O.
- Unbounded task spawning per request.
- Detached tasks without shutdown/cancellation policy.
- Using blocking file watchers or serialization on the hot path.

## Testing and Verification
- Use #[tokio::test] for async behavior.
- Test cancellation during delay and upstream I/O.
- Test concurrent rule updates while requests are being evaluated.
- Use paused Tokio time where supported to test delays deterministically.

## Definition of Done
- The implementation follows this skill's scope and engineering guidelines.
- Relevant tests cover normal behavior, boundary cases, and failure paths.
- No unresolved compiler, formatter, or Clippy warnings are introduced.
- Public behavior and non-obvious decisions are documented.
- The change does not violate the workspace architecture or MVP scope.
