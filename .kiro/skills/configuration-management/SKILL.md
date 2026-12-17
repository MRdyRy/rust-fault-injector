---
name: configuration-management
description: Load, validate, and expose startup configuration and rule configuration safely.
---

# Configuration Management

## Purpose
Provide predictable startup configuration and JSON/YAML rule loading while supporting live rule replacement through the API.

## Scope
- Environment and file configuration
- JSON/YAML parsing
- Schema validation
- Defaults and diagnostics
- Configuration precedence

## Engineering Guidelines
1. Separate process configuration (listen address, upstream URL, timeouts, config file path) from the mutable rule set.
2. Use Serde types for JSON and YAML. Treat parsing and semantic validation as separate steps.
3. Define and document precedence, recommended: explicit CLI arguments, then environment variables, then config file, then defaults.
4. Validate the upstream URL, listener address, timeout values, rule identifiers, probabilities, priorities, matcher combinations, and fault action bounds before serving traffic.
5. Fail fast on invalid startup configuration with actionable field-specific errors; do not silently substitute defaults for invalid user values.
6. POST /rules should validate the complete proposed rule set before publishing it. Failed validation must leave the active set unchanged.
7. Use versioned or schema-conscious configuration examples so future changes can be migrated deliberately.
8. Do not implement filesystem hot reload in MVP; reserve it for the roadmap unless explicitly pulled into scope.

## Anti-Patterns
- Partially applying an invalid rule update.
- Conflating process settings with rule definitions.
- Silent coercion of invalid values.
- Reading and parsing config files on every request.
- Undocumented environment-variable precedence.

## Testing and Verification
- Test valid JSON and YAML fixtures.
- Test missing, malformed, and semantically invalid fields.
- Test defaults and precedence.
- Verify failed live updates preserve the previous active rule set.

## Definition of Done
- The implementation follows this skill's scope and engineering guidelines.
- Relevant tests cover normal behavior, boundary cases, and failure paths.
- No unresolved compiler, formatter, or Clippy warnings are introduced.
- Public behavior and non-obvious decisions are documented.
- The change does not violate the workspace architecture or MVP scope.
