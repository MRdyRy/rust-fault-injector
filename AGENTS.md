# Rust Fault Injector Sidecar — Agent Entry Point

This repository is a Rust HTTP/1.1 reverse-proxy sidecar for controlled downstream fault injection.

## Mandatory workflow: Structured Engineering
For every non-trivial feature or behavior change:
1. Create or update a Kiro Spec under `.kiro/specs/<feature>/`.
2. Complete `requirements.md` with testable acceptance criteria.
3. Complete `design.md`, including module boundaries, data flow, failure modes, and trade-offs.
4. Complete `tasks.md` as small, ordered, verifiable tasks.
5. Implement only tasks covered by the approved requirements and design.
6. Run focused tests, then the relevant full test suite and quality checks.
7. Update docs and mark tasks complete only when evidence supports completion.

Do not skip directly from a vague request to implementation. For trivial typo/documentation-only changes, state why a full spec is unnecessary.

## Source of truth
- Product scope and MVP constraints: `.kiro/steering/product.md`
- Stack and technical constraints: `.kiro/steering/tech.md`
- Architecture and dependency direction: `.kiro/steering/architecture.md`
- Repository layout: `.kiro/steering/structure.md`
- Engineering standards: remaining files in `.kiro/steering/`
- Detailed technical playbooks: `.kiro/skills/*/SKILL.md`
- Unresolved product decisions: `docs/MVP-DECISIONS-TO-CONFIRM.md`

## MVP boundaries
Implement HTTP/1.1 only, one upstream, pass-through request forwarding, rule-based `delay` and `abort_http`, in-memory live rule updates, and the REST control endpoints described in product steering. Do not add UI, database, multi-node coordination, gRPC, WebSocket, or packet shaping to the MVP without an explicit scope decision.

## Non-negotiable implementation rules
- Keep the request hot path asynchronous and non-blocking.
- Never hold a synchronous or asynchronous lock across `.await`.
- Never use blocking sleep in async request handling.
- Validate a complete new rule set before publishing it; failed updates must not partially apply.
- Keep domain rule evaluation independent from Axum/Hyper transport details.
- Do not log secrets, authorization headers, or request bodies by default.
- Do not claim an acceptance criterion passes without a corresponding test or reproducible evidence.

## Skill usage
Kiro workspace skills are in `.kiro/skills/`. Use the relevant skill when the task touches its domain. Custom agents explicitly reference the skills via `skill://.kiro/skills/**/SKILL.md`.

## Decision discipline
The decisions in `docs/MVP-DECISIONS-TO-CONFIRM.md` are proposals, not approved requirements. Ask for confirmation or document a decision before treating a proposal as binding.
