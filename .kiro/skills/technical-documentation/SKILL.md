---
name: technical-documentation
description: Keep architecture, API behavior, configuration, and operational instructions accurate and actionable.
---

# Technical Documentation

## Purpose
Ensure developers and AI agents can understand, run, test, and extend the MVP without reverse-engineering undocumented behavior.

## Scope
- README and contributor guide
- Architecture and data flow
- API and config examples
- ADRs
- Acceptance traceability

## Engineering Guidelines
1. Document prerequisites, build/run commands, required environment variables, and a minimal local upstream example.
2. Maintain an architecture overview that explains core, proxy, control, and application composition boundaries.
3. Document rule schema with complete examples for delay+jitter and abort_http, including probability and priority semantics.
4. Document each endpoint's method, path, request/response shape, status codes, and error format.
5. Record important decisions and trade-offs in short ADRs with context, decision, alternatives, and consequences.
6. Keep examples executable or validate them in tests where feasible.
7. Update docs in the same change as behavior or API contract changes.
8. Distinguish implemented MVP features from roadmap items; never describe planned features as available.

## Anti-Patterns
- Stale examples that do not match code.
- Undocumented defaults or priority semantics.
- Claiming protocol support not implemented.
- Duplicating large documentation across multiple files.
- Treating TODO roadmap items as delivered functionality.

## Testing and Verification
- Review docs during code review.
- Run documented commands in a clean checkout where feasible.
- Validate JSON/YAML examples with fixtures.
- Check acceptance criteria against implementation and tests.

## Definition of Done
- The implementation follows this skill's scope and engineering guidelines.
- Relevant tests cover normal behavior, boundary cases, and failure paths.
- No unresolved compiler, formatter, or Clippy warnings are introduced.
- Public behavior and non-obvious decisions are documented.
- The change does not violate the workspace architecture or MVP scope.
