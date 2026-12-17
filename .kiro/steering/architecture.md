---
inclusion: auto
name: architecture
description: Apply the Rust Fault Injector modular architecture, data-plane/control-plane boundaries, dependency direction, and request lifecycle when designing or changing modules.
---

# Architecture Rules

## Logical planes
- **Core/domain**: rule schema and validation, matching, selected fault decision, stats semantics/contracts. No HTTP framework types.
- **Data plane**: accepts proxied requests, evaluates a consistent rules snapshot, applies the selected fault, forwards upstream or returns an abort response.
- **Control plane**: health/rules/stats endpoints, request deserialization, validation feedback, and publication of complete rule snapshots.
- **Composition/configuration**: startup wiring, listener/upstream configuration, graceful shutdown.

## Request lifecycle
1. Accept request and record the documented total counter event.
2. Read one consistent rules snapshot.
3. Evaluate rules according to confirmed ordering/probability/fallback semantics.
4. If no fault is selected, forward upstream.
5. For delay, wait asynchronously for fixed delay plus inclusive jitter, then forward.
6. For abort, return configured response and do not contact upstream.
7. Record outcome and trace context without blocking the request path.

## Live updates
Parse and validate the entire proposed rule set before publication. Publish atomically. A request should observe one coherent snapshot, not a mixture of old and new rules. Never hold a lock while waiting on network I/O or delay.

## Dependency direction
Core is transport-agnostic. Keep conversion between HTTP request data and domain matching inputs at the proxy boundary. Control handlers should call domain/application services rather than implement rule semantics themselves.

## Design documentation
Every non-trivial architecture change must identify ownership, data flow, concurrency model, failure behavior, and test seams. Record durable decisions as ADRs.
