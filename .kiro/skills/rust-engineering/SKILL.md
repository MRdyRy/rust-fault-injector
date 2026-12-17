---
name: rust-engineering
description: Apply idiomatic, safe, maintainable Rust practices to all Rust Fault Injector code.
---

# Rust Engineering

## Purpose
Establish the Rust language standards used across the workspace. This skill governs correctness, ownership, API design, error handling, documentation, and maintainability; it does not define product-specific proxy behavior.

## Scope
- Ownership, borrowing, lifetimes, and type design
- Enums and structs that encode valid states
- Traits and generics where they reduce coupling
- Error types and propagation
- Formatting, linting, documentation, and dependency hygiene

## Engineering Guidelines
1. Prefer safe Rust. Do not introduce unsafe code unless a measured requirement cannot be met safely, the change is reviewed, and the unsafe invariants are documented next to the code.
2. Represent domain states with enums and newtypes instead of loosely related booleans or unvalidated primitive values.
3. Use borrowing for read-only access and ownership transfer where it simplifies lifecycle management; avoid cloning large request bodies or configuration structures without a reason.
4. Keep public APIs small and explicit. Avoid exposing implementation details of locks, HTTP frameworks, or storage representations from domain-facing interfaces.
5. Use Result for recoverable failures and reserve panic/expect for impossible invariants in tests or process-startup validation with a clear diagnostic.
6. Prefer thiserror for library/domain error types when useful; add anyhow only at application boundaries where contextual error aggregation is appropriate.
7. Run cargo fmt --check, cargo clippy --workspace --all-targets --all-features -- -D warnings, and cargo test --workspace before declaring a change complete.
8. Pin or constrain dependencies deliberately, explain non-obvious dependencies, and avoid adding a crate for functionality already available in the standard library or existing dependencies.

## Anti-Patterns
- Unwrap/expect on request-path input or network operations.
- Large catch-all modules with unrelated responsibilities.
- Stringly typed domain logic where enums or validated types are clearer.
- Unnecessary Arc, Mutex, or cloning without a documented ownership need.
- Suppressing Clippy warnings without a local explanation.

## Testing and Verification
- Add unit tests for domain invariants and error cases.
- Test boundary values and malformed input.
- Ensure public APIs have rustdoc examples or focused usage documentation where appropriate.
- Verify formatting, lint, and workspace tests.

## Definition of Done
- The implementation follows this skill's scope and engineering guidelines.
- Relevant tests cover normal behavior, boundary cases, and failure paths.
- No unresolved compiler, formatter, or Clippy warnings are introduced.
- Public behavior and non-obvious decisions are documented.
- The change does not violate the workspace architecture or MVP scope.
