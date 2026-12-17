---
inclusion: always
---

# Repository Structure

Preferred MVP workspace layout:

```text
.
├── .kiro/
│   ├── agents/
│   ├── skills/
│   ├── specs/
│   └── steering/
├── config/
├── crates/
│   ├── core/       # domain types, rule matching, fault decisions, stats contracts
│   ├── proxy/      # HTTP data plane and upstream forwarding
│   └── control/    # REST control plane, config loading, process wiring as agreed
├── docs/
│   ├── adr/
│   └── MVP-DECISIONS-TO-CONFIRM.md
├── tests/
│   ├── fixtures/
│   └── integration/
├── Cargo.toml
├── Cargo.lock
├── AGENTS.md
└── README.md
```

The exact crate ownership may be refined in the MVP design spec, but dependency direction must remain:
- `core` must not depend on `proxy` or `control`.
- `proxy` may depend on `core`.
- `control` may depend on `core`; process composition may depend on both `proxy` and `control`.
- Avoid circular dependencies and avoid putting domain decisions in HTTP handlers.

Keep modules cohesive. Do not create abstractions solely for hypothetical future features.
