---
name: observability
description: Instrument request and fault lifecycles with structured tracing while avoiding hot-path interference.
---

# Observability

## Purpose
Make injected faults diagnosable and support operational debugging without coupling core logic to a logging backend.

## Scope
- Tracing spans and events
- Correlation/request IDs
- Fault event fields
- Log levels and sensitive-data policy
- Shutdown flushing where applicable

## Engineering Guidelines
1. Use tracing spans for request lifecycle and structured events for selected faults, upstream errors, and control-plane updates.
2. Include request ID, method, path (with care for sensitive query parameters), rule ID/name, fault kind, and actual delay or abort status when relevant.
3. Do not log authorization headers, cookies, credentials, full request bodies, or sensitive query values.
4. Keep core independent from tracing subscriber configuration; expose events or use tracing instrumentation at appropriate adapter/application boundaries.
5. Do not perform synchronous file or network logging on the request hot path. Use a non-blocking subscriber if output can block and define its loss/backpressure policy.
6. Use stable field names and event names so future dashboards and log queries remain useful.
7. Document how to configure log level and output format.

## Anti-Patterns
- Unstructured println!/eprintln! in production paths.
- Logging secrets or complete payloads.
- High-cardinality metric labels such as raw URL or request ID.
- Making logging success a prerequisite for forwarding a request.
- Duplicating the same event at every layer.

## Testing and Verification
- Capture tracing output in tests for required fault fields.
- Verify sensitive headers are not emitted.
- Test behavior when request IDs are absent and generated.
- Measure logging overhead under representative traffic.

## Definition of Done
- The implementation follows this skill's scope and engineering guidelines.
- Relevant tests cover normal behavior, boundary cases, and failure paths.
- No unresolved compiler, formatter, or Clippy warnings are introduced.
- Public behavior and non-obvious decisions are documented.
- The change does not violate the workspace architecture or MVP scope.
