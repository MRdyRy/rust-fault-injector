---
name: rest-api
description: Build a small, validated REST control plane for health, rules, and statistics.
---

# Rest Api

## Purpose
Expose the MVP control surface without moving domain behavior into HTTP handlers.

## Scope
- Axum routing and handlers
- Request/response DTOs
- Validation and error mapping
- Health endpoint
- Rules replacement and stats retrieval

## Engineering Guidelines
1. Implement GET /health, GET /rules, POST /rules, and GET /stats as specified by the PRD.
2. Keep API DTOs separate from internal domain types where API compatibility or validation warrants it.
3. Handlers should be thin: deserialize, validate through application/core services, invoke operation, and map the result to an HTTP response.
4. Return consistent JSON error responses with a stable error code, message, and optional field details. Do not expose stack traces or internal secrets.
5. POST /rules should validate the entire payload and atomically publish it; return a clear success response including the active generation/version if available.
6. Health should distinguish process liveness from upstream reachability. Avoid making health checks create unbounded upstream load; use a bounded probe or clearly document passive status.
7. Protect control endpoints from unintended external exposure through bind-address defaults and deployment guidance. Authentication is not in MVP unless required by deployment context, but the risk must be documented.
8. Document endpoint schemas and examples in README or OpenAPI if the project adopts it.

## Anti-Patterns
- Embedding rule-matching logic in handlers.
- Returning HTTP 200 for validation failures.
- Exposing internal Rust debug representations as API contracts.
- Blocking handler execution with synchronous network calls.
- Calling the upstream on every health request without rate or timeout bounds.

## Testing and Verification
- Use Axum router tests for status, JSON schema, and error mapping.
- Test GET/POST rules round trips.
- Test invalid POST leaves active rules unchanged.
- Test stats response consistency and health behavior when upstream is unavailable.

## Definition of Done
- The implementation follows this skill's scope and engineering guidelines.
- Relevant tests cover normal behavior, boundary cases, and failure paths.
- No unresolved compiler, formatter, or Clippy warnings are introduced.
- Public behavior and non-obvious decisions are documented.
- The change does not violate the workspace architecture or MVP scope.
