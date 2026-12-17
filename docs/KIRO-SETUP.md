# Kiro Workspace Setup

## Included project configuration
- `.kiro/steering/`: persistent project guidance, split by concern.
- `.kiro/skills/`: 15 portable Agent Skills, each with `SKILL.md` metadata and detailed workflow.
- `.kiro/specs/rust-fault-injector-mvp/`: Structured Engineering baseline (requirements, design, tasks).
- `.kiro/agents/`: focused Architect, Rust Developer, and Test Engineer profiles.
- `AGENTS.md`: concise repository-level entry point and mandatory workflow.

## Steering inclusion strategy
`product.md`, `tech.md`, `structure.md`, and `workflow.md` use `inclusion: always` because they contain concise global constraints. Architecture, coding, testing, and security guidance use `inclusion: auto` so Kiro can load them when relevant without bloating every interaction.

## Skills integration
All 15 skills from the companion skill package are copied into `.kiro/skills/<skill-name>/SKILL.md`. Kiro discovers workspace skills from this directory. The custom agent profiles also declare `skill://.kiro/skills/**/SKILL.md` resources so the skills are available to those agents.

## Custom agents
Agent files use Kiro's project-level `.kiro/agents/*.json` location and the current `resources`, `tools`, and `permissions`-compatible configuration shape. They deliberately do not pre-approve shell/write actions; Kiro can request user approval according to its active permission policy. Review permissions before broadening automation.

## Specs workflow
For each new feature, create a new directory under `.kiro/specs/` and maintain:
- `requirements.md`: user outcomes and testable acceptance criteria.
- `design.md`: interfaces, architecture, data flow, concurrency, errors, security, and test strategy.
- `tasks.md`: small ordered tasks with explicit verification.

The MVP folder is a starter baseline. Complete its design and resolve open decisions before implementation.

## Hooks and MCP
No hook or MCP configuration is included by default. Hooks are event-triggered automation and should only be added after selecting a concrete event, action, and validating the current Kiro hook schema. MCP is unnecessary for the local Rust MVP unless a real external integration is introduced. This avoids shipping inert or version-fragile configuration.

## Suggested first Kiro prompt
> Read AGENTS.md, all always-included steering, the MVP requirements, and the open decision register. Do not write code yet. Review the MVP requirements for ambiguity, list the decisions that block design, and propose a completed design outline. Use the Structured Engineering workflow.
