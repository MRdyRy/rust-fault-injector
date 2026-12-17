---
name: fault-injection
description: Implement safe, measurable delay, jitter, and HTTP abort fault actions.
---

# Fault Injection

## Purpose
Execute the two MVP fault actions accurately and consistently without contaminating normal pass-through behavior.

## Scope
- Fault action model
- Fixed delay and jitter
- HTTP abort response
- Execution outcomes
- Fault event reporting

## Engineering Guidelines
1. Represent actions as a typed enum, for example Delay { fixed_ms, jitter_ms } and AbortHttp { status, body, headers? }.
2. Compute delay as fixed_ms plus a uniformly sampled integer in the inclusive range 0..=jitter_ms. Validate configured bounds and prevent duration overflow.
3. Perform delay asynchronously with Tokio before dispatching to upstream.
4. Define whether delay occurs before or after upstream connection acquisition; MVP requirement is before forwarding to upstream.
5. AbortHttp must return the configured status and body immediately and must not call upstream.
6. Validate abort status as a valid response status and constrain response body size through configuration or a documented safe default.
7. Return a typed execution outcome such as Delayed(duration), Aborted(status), or PassThrough; let the proxy adapter translate it into HTTP behavior.
8. Emit structured fault events containing request correlation ID, rule ID/name, action kind, and actual delay or abort status. Avoid logging sensitive header values or bodies.

## Anti-Patterns
- Blocking sleep in async code.
- Calling upstream before deciding an abort.
- Unbounded custom response bodies.
- Logging complete request/response bodies by default.
- Mixing random selection, matching, and HTTP response construction into one untestable function.

## Testing and Verification
- Test fixed delay with zero jitter and jitter range boundaries.
- Test delay cancellation behavior.
- Assert abort status/body and no upstream invocation.
- Test invalid status, excessive duration, and invalid action configuration.

## Definition of Done
- The implementation follows this skill's scope and engineering guidelines.
- Relevant tests cover normal behavior, boundary cases, and failure paths.
- No unresolved compiler, formatter, or Clippy warnings are introduced.
- Public behavior and non-obvious decisions are documented.
- The change does not violate the workspace architecture or MVP scope.
