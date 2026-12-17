---
name: http-reverse-proxy
description: Implement a correct HTTP/1.1 reverse proxy with transparent request forwarding to one upstream.
---

# Http Reverse Proxy

## Purpose
Deliver the data plane specified by the PRD: forward ordinary HTTP traffic to a configured upstream while preserving HTTP semantics and applying fault decisions before upstream dispatch.

## Scope
- HTTP/1.1 request forwarding
- Upstream connection and response handling
- URI, method, headers, and body preservation
- Hop-by-hop header handling
- Connection lifecycle and error mapping

## Engineering Guidelines
1. Use Hyper as the low-level HTTP foundation and keep the proxy adapter isolated from core rule and fault domain types.
2. Preserve method, path, query string, end-to-end headers, and body bytes for pass-through requests, subject only to required HTTP protocol normalization.
3. Construct the upstream URI from the configured upstream origin plus the incoming path-and-query. Define and test behavior for base paths, trailing slashes, and invalid upstream URLs.
4. Handle hop-by-hop headers according to HTTP semantics; do not blindly forward Connection-specific headers. Preserve end-to-end headers unless a documented policy requires modification.
5. Do not buffer an entire streaming body merely to inspect it when the matcher only needs method, path, and headers.
6. Keep upstream connection errors, timeouts, and malformed responses distinct internally; map them to documented client-facing responses at the proxy boundary.
7. Do not forward a request to the upstream when an abort_http fault is selected.
8. Document the MVP protocol boundary: HTTP/1.1 only; TLS termination, HTTP/2, WebSocket, and gRPC are not implied unless separately designed.

## Anti-Patterns
- Treating the proxy as a simple URL redirect.
- Dropping query strings or request bodies.
- Forwarding hop-by-hop headers unchanged.
- Calling the upstream before evaluating abort rules.
- Silently converting all upstream failures into the same response without observability.

## Testing and Verification
- Test all common methods, query strings, repeated headers, empty bodies, and binary bodies.
- Test upstream connection failure and malformed configuration.
- Assert abort faults make zero upstream calls.
- Test request and response streaming and connection reuse behavior.

## Definition of Done
- The implementation follows this skill's scope and engineering guidelines.
- Relevant tests cover normal behavior, boundary cases, and failure paths.
- No unresolved compiler, formatter, or Clippy warnings are introduced.
- Public behavior and non-obvious decisions are documented.
- The change does not violate the workspace architecture or MVP scope.
