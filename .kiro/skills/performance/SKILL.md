---
name: performance
description: Measure and optimize latency, throughput, memory use, and contention without sacrificing correctness.
---

# Performance

## Purpose
Validate the PRD target of less than 2 ms added latency for normal traffic and identify bottlenecks in the proxy hot path.

## Scope
- Benchmark design
- Latency measurement
- Throughput and concurrency
- Allocation and memory profiling
- Lock and logging contention

## Engineering Guidelines
1. Establish a reproducible baseline before optimization: hardware, OS, Rust version, build profile, payload size, connection reuse, concurrency, and upstream topology must be recorded.
2. Measure proxy overhead as proxy path latency minus a comparable direct-upstream baseline; report distributions such as p50, p95, and p99 rather than only averages.
3. Separate cold connection setup from keep-alive steady-state measurements.
4. Benchmark normal pass-through independently from delay and abort scenarios.
5. Use release builds for performance measurements and keep benchmark fixtures stable.
6. Profile before replacing simple synchronization with lock-free structures or introducing complex pooling.
7. Track allocations, body buffering, header copying, logging, and per-request RNG costs as likely hot-path contributors.
8. Treat <2 ms as a target under a documented test environment, not a universal guarantee across networks and machines.

## Anti-Patterns
- Optimizing without a baseline.
- Comparing unlike network paths.
- Reporting only best-case latency.
- Using debug builds for performance claims.
- Adding complexity based on microbenchmarks that do not represent real proxy traffic.

## Testing and Verification
- Create Criterion benchmarks for core matching and state snapshot reads.
- Create end-to-end load tests for pass-through traffic.
- Record p50/p95/p99 and throughput at several concurrency levels.
- Re-run benchmarks after changes to proxy, synchronization, logging, or body handling.

## Definition of Done
- The implementation follows this skill's scope and engineering guidelines.
- Relevant tests cover normal behavior, boundary cases, and failure paths.
- No unresolved compiler, formatter, or Clippy warnings are introduced.
- Public behavior and non-obvious decisions are documented.
- The change does not violate the workspace architecture or MVP scope.
