---
name: state-management
description: Publish live rule snapshots safely with low contention on the request hot path.
---

# State Management

## Purpose
Ensure control-plane updates become visible to subsequent requests without restarting the process or blocking in-flight requests unnecessarily.

## Scope
- Immutable rule snapshots
- Arc/RwLock or ArcSwap selection
- Atomic replacement
- Concurrent reads and writes
- Snapshot versioning

## Engineering Guidelines
1. Prefer immutable RuleSet snapshots shared through Arc. Mutations should build and validate a new snapshot, then atomically publish it.
2. For the MVP, Arc<RwLock<Arc<RuleSet>>> is acceptable if read guards are held only long enough to clone the Arc; consider arc-swap when simpler lock-free reads materially benefit the hot path.
3. Never hold a state lock while performing network I/O, sleeping for injected delay, serializing large responses, or logging.
4. Make POST /rules an all-or-nothing replacement unless the API contract explicitly defines patch semantics.
5. Define in-flight request semantics: a request evaluates against the snapshot it acquired at the start of rule evaluation; subsequent requests may observe the newly published snapshot.
6. Attach a monotonically increasing generation/version to each published ruleset if it helps diagnostics and tests.
7. Keep statistics state separate from rule configuration state so metrics updates do not contend with configuration writes.

## Anti-Patterns
- Mutating a shared RuleSet in place while requests read it.
- Holding RwLock guards through awaits.
- Coupling rule updates to proxy restarts.
- Using one global lock for rules, counters, and logging.
- Publishing before validation completes.

## Testing and Verification
- Stress concurrent readers and repeated updates.
- Assert readers observe complete old or new snapshots, never partial updates.
- Test failed update atomicity.
- Benchmark snapshot reads under representative concurrency before choosing a more complex primitive.

## Definition of Done
- The implementation follows this skill's scope and engineering guidelines.
- Relevant tests cover normal behavior, boundary cases, and failure paths.
- No unresolved compiler, formatter, or Clippy warnings are introduced.
- Public behavior and non-obvious decisions are documented.
- The change does not violate the workspace architecture or MVP scope.
