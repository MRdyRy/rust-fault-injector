# MVP Decisions to Resolve Before Implementation

Status: Confirmed 2026-12-17. The project owner instructed implementation to proceed ("let's build it"); the proposed defaults below are adopted as binding MVP semantics and are reflected in `.kiro/specs/rust-fault-injector-mvp/design.md`. FR-10 (optional JSON/YAML startup configuration) is included in the MVP.

| ID | Topic | Confirmed decision | Design reference |
|---|---|---|---|
| D-001 | Rule priority | Higher numeric priority first; stable tie-break by declaration order | §3 |
| D-002 | Probability miss | Continue to next lower-priority matching rule | §3 |
| D-003 | Rule selection | First rule whose criteria match and probability succeeds; one fault per request at most | §3 |
| D-004 | `passed` counter | Count requests forwarded to upstream, including delayed requests | §6 |
| D-005 | `total_requests` | Count requests accepted by proxy, including later-cancelled requests | §6 |
| D-006 | Rule hit count | Increment only when a rule is selected and its action is executed | §6 |
| D-007 | Health check | Liveness always local; upstream status only via `?upstream=true` bounded probe (750 ms) | §7 |
| D-008 | Upstream path joining | Upstream base path (trailing `/` trimmed) + incoming path-and-query (leading `/` ensured); covered by tests | §4 |
| D-009 | Removed rule counters | Retain per-rule hit counters for process lifetime, keyed by stable rule ID | §6 |
| D-010 | Header matching | Header names case-insensitive; values exact match against any header value | §3 |

Any future change to these semantics requires an explicit spec update.
