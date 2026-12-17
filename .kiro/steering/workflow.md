---
inclusion: always
---

# Structured Engineering Workflow

This project uses Kiro Specs as the required planning mechanism.

## Required sequence
**Requirements → Design → Tasks → Implementation → Testing → Review**

1. Inspect existing code and relevant specs before proposing changes.
2. For a new feature, create `.kiro/specs/<feature>/requirements.md`, `design.md`, and `tasks.md`.
3. Requirements must be user-observable and testable. Include acceptance criteria and negative cases.
4. Design must cover modules, interfaces, request/data flow, concurrency, error handling, security, observability, and test strategy as relevant.
5. Tasks must be ordered, small, and independently verifiable. Include tests and docs, not just implementation.
6. Ask for approval before implementation when requirements/design contain unresolved product choices or material trade-offs.
7. Implement only approved requirements. Update the spec when scope or behavior changes.
8. Run relevant tests and quality gates; attach command/output summaries to completion notes.
9. Review for scope creep, error paths, concurrency hazards, security, and documentation drift.

## Definition of ready
A feature is ready for implementation only when requirements are testable, design is coherent, dependencies/interfaces are clear, and unresolved decisions are either answered or explicitly deferred with safe defaults approved by the user.

## Definition of done
All tasks complete; tests pass; formatting and Clippy pass; acceptance criteria have evidence; docs are updated; no known critical correctness/security issue remains.

## Exceptions
A small typo or isolated documentation correction may bypass a full spec. State the reason and still verify the change. Never use this exception for behavior, API, concurrency, or architecture changes.
