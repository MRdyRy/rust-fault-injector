---
inclusion: auto
name: coding-standards
description: Follow Rust coding, error handling, API, naming, dependency, and maintainability standards when writing or reviewing source code.
---

# Coding Standards

- Prefer safe, idiomatic Rust and the simplest design that satisfies the approved spec.
- Make invalid states difficult to represent; validate untrusted configuration at boundaries.
- Use explicit types for rule IDs, priorities, probabilities, and fault actions when this improves correctness.
- Avoid `unwrap`, `expect`, `panic!`, and unchecked assumptions in production request paths. In tests, use them when they improve clarity.
- Propagate errors with context; do not erase actionable causes.
- Keep functions focused and avoid excessive generic abstractions.
- Document public behavior and non-obvious concurrency invariants.
- Do not clone large request bodies or rule structures without need; profile before optimizing.
- Use `cargo fmt`; resolve Clippy warnings rather than suppressing them. Any allow attribute must be narrow and justified.
- Avoid `unsafe` unless there is a compelling, documented reason and review.
- Keep comments accurate; explain why, not restate what the code says.
