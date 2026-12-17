---
inclusion: auto
name: testing-standards
description: Use when planning, writing, or reviewing Rust unit, integration, concurrency, property, statistical, or performance tests for this project.
---

# Testing Standards

- Derive tests from acceptance criteria and spec requirements.
- Unit-test rule validation, matching, priority, probability boundaries, delay calculation, and stats semantics.
- Integration-test real HTTP forwarding, path/query/header/body behavior, control endpoints, live rule replacement, delayed forwarding, and abort-without-upstream.
- Use local in-process test servers; tests must not require external services or internet access.
- Avoid wall-clock flakiness. Inject deterministic RNG/clock or assert broad bounds with generous margins where injection is not practical.
- Test concurrency: requests see coherent rule snapshots while updates occur.
- Statistical tests must use a fixed seed where possible and a tolerance justified by the sample size; do not make probabilistic tests flaky.
- Include negative tests for malformed rules, invalid probabilities/status codes, and failed updates preserving the prior active configuration.
- Run focused tests during development and workspace-wide checks before completion.
- Report exact commands and outcomes; never claim tests were run if they were not.
