# Pass-Through Benchmark — Methodology and Results

## Target
Non-functional requirement NFR-06: pass-through overhead below 2 ms under a documented, reproducible benchmark. The target is a measurement goal, not an unconditional guarantee.

## Methodology
- Build: `cargo build --release` (Rust 1.95.0, macOS/darwin, local loopback).
- Upstream: `python3 -m http.server 9901` serving an empty directory from `/tmp/rfi-smoke-upstream`.
- Sidecar: `target/release/rfi-control` with `RFI_UPSTREAM_URL=http://127.0.0.1:9901`, proxy on `127.0.0.1:18080`, control on `127.0.0.1:18081`, and an empty active rule set (pure pass-through; no delay/abort faults).
- Workload: 300 sequential `GET /` requests per variant, new curl invocation per request.
- Measurement: curl `%{time_total}` (client-observed full round trip), sorted; report min/median/mean.
- Baseline: identical requests direct to the upstream server, bypassing the proxy.

Reproduce with:

```sh
cargo build --release
python3 -m http.server 9901 &
RFI_UPSTREAM_URL=http://127.0.0.1:9901 ./target/release/rfi-control &
for i in $(seq 300); do curl -s -o /dev/null -w '%{time_total}\n' http://127.0.0.1:18080/; done | sort -n
for i in $(seq 300); do curl -s -o /dev/null -w '%{time_total}\n' http://127.0.0.1:9901/; done | sort -n
```

## Results (2026-12-17, machine-local run)

| Variant | n | min (s) | median (s) | mean (s) |
|---|---|---|---|---|
| Direct to upstream | 300 | 0.0007 | 0.0008 | 0.0010 |
| Through fault-injector proxy | 300 | 0.0009 | 0.0010 | 0.0013 |

Proxy-added overhead (client-observed, median): approximately 0.2 ms per request, within the 2 ms target with ample margin.

## Caveats
- Client-observed time includes process startup and TCP setup for each curl invocation; it is a conservative upper bound on proxy overhead.
- Results are machine- and load-dependent; treat them as indicative, not contractual. Re-run the procedure above on the target hardware before citing numbers.
- The current forwarding path buffers request bodies up to the configured limit; streaming pass-through is a Phase-2 optimization and may reduce overhead further.
