---
inclusion: auto
name: security
description: Apply security and privacy controls to HTTP proxying, configuration, logging, control endpoints, and operational behavior.
---

# Security and Privacy

- Treat incoming requests, headers, paths, rule payloads, and startup config as untrusted.
- Do not log authorization, cookie, proxy-authorization, API-key, or other secret-bearing headers. Do not log request/response bodies by default.
- Prevent header smuggling and malformed hop-by-hop header forwarding; correctly handle the `Connection` header's nominated fields and standard hop-by-hop headers.
- Validate abort status codes and bound user-controlled response bodies and delay/jitter values.
- Avoid unbounded allocation, unbounded queues, and unbounded per-rule cardinality.
- Document whether the control API is unauthenticated and bind address defaults. Do not expose the control listener publicly by accident.
- Do not follow arbitrary client-supplied upstream destinations; upstream is configured by the operator.
- Avoid SSRF by keeping the upstream target configuration-controlled and validated.
- Ensure errors do not disclose secrets or internal environment values.
