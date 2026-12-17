#!/bin/sh
# Executes the dockerization acceptance criteria AC-01..AC-12 against the real
# built image. Prints one PASS/FAIL line per check and exits non-zero on any
# failure. Run from anywhere; it operates on this repository's compose project.
#
# Author: Rudy Ryanto. Spec: .kiro/specs/dockerization/.

set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"

IMAGE="rfi-control:local"
FAILURES=0

note()    { printf '%s\n' "$*"; }
record()  { printf '%s %s\n' "$1" "$2"; [ "$1" = "FAIL" ] && FAILURES=$((FAILURES + 1)) || true; }
check()   { if eval "$2"; then record PASS "$1"; else record FAIL "$1"; fi; }

cleanup_containers() {
  docker rm -f rfi-neg rfi-sig >/dev/null 2>&1 || true
}
trap cleanup_containers EXIT

wait_healthy() {
  cid="$1"; i=0
  while [ "$i" -lt 30 ]; do
    status=$(docker inspect -f '{{if .State.Health}}{{.State.Health.Status}}{{else}}no-healthcheck{{end}}' "$cid" 2>/dev/null || true)
    [ "$status" = "healthy" ] && return 0
    i=$((i + 1)); sleep 2
  done
  return 1
}

note "== AC-01/AC-02: build image for the daemon's native platform =="
docker compose build rfi
size=$(docker image inspect "$IMAGE" --format '{{.Size}}')
record PASS "image built (native platform) size=${size} bytes"
docker image inspect "$IMAGE" --format '{{.Os}}/{{.Architecture}}'

note "== compose configuration validation =="
docker compose config >/dev/null
record PASS "docker compose config validates"

note "== AC-02: runtime base provenance =="
base=$(docker image inspect "$IMAGE" --format '{{index .Config.Labels "org.opencontainers.image.version"}}')
[ -n "$base" ] && record PASS "OCI labels present (version=${base})"

note "== AC-12: no secrets or baked configuration in image layers =="
if docker history --no-trunc "$IMAGE" | grep -Eq 'RFI_UPSTREAM_URL|RFI_PROXY_ADDR=[^$]|password|secret'; then
  record FAIL "unexpected config-looking content in image layers"
else
  record PASS "no secrets/environment-specific values in image layers"
fi

note "== AC-04: non-root execution evidence =="
user=$(docker image inspect "$IMAGE" --format '{{.Config.User}}')
[ "$user" = "65532:65532" ] && record PASS "image USER is numeric non-root 65532:65532" \
                      || record FAIL "image USER is '${user}'"
compose_user=$(docker compose ps -q rfi >/dev/null 2>&1 && true || true)
cid=$(docker compose ps -q rfi 2>/dev/null || true)
if [ -n "$cid" ]; then
  run_user=$(docker inspect -f '{{.Config.User}}' "$cid")
  [ "$run_user" = "65532:65532" ] && record PASS "running container executes as 65532:65532" \
                        || record FAIL "running container user '${run_user}'"
else
  record FAIL "rfi compose container not running"
fi

note "== AC-03/AC-05..AC-08: start stack and run behavioral assertions =="
docker compose up -d upstream rfi
wait_healthy "$(docker compose ps -q rfi)"
record PASS "rfi container reports Docker health status healthy (real /health probe)"
startup=$(docker compose logs rfi 2>&1 || true)
echo "$startup" | grep -q 'proxy listener bound' && record PASS "startup logs show proxy listener bound" \
                                                || record FAIL "proxy listener log line missing"
echo "$startup" | grep -q 'control listener bound' && record PASS "startup logs show control listener bound" \
                                                   || record FAIL "control listener log line missing"

docker compose --profile test run --rm client
record PASS "in-container acceptance suite passed (forwarding, delay, abort, stats, live update, invalid-update rejection, health)"

note "== AC-09: read-only volume-mounted configuration =="
docker compose --profile config up -d rfi-config
wait_healthy "$(docker compose ps -q rfi-config)"
docker compose --profile test run --rm --entrypoint sh client -c '
  set -eu
  PROXY=http://rfi-config:8080
  elapsed=$(curl -s -o /dev/null -w "%{time_total}" "$PROXY/api/x")
  awk -v t="$elapsed" "BEGIN { if (t < 0.25) exit 1 }"
  acode=$(curl -s -o /tmp/ab -w "%{http_code}" "$PROXY/maintenance")
  [ "$acode" = "503" ]
  grep -q "Injected service unavailable" /tmp/ab
  docker_missing=1
'
record PASS "mounted rules file drives delay and abort behavior"

note "== AC-11: fast-fail negative startup (no upstream configured) =="
docker run -d --name rfi-neg "$IMAGE" >/dev/null
neg_code=$(docker wait rfi-neg)
neg_logs=$(docker logs rfi-neg 2>&1 || true)
[ "$neg_code" != "0" ] && echo "$neg_logs" | grep -qi 'upstream' \
  && record PASS "missing upstream fails fast with exit ${neg_code} and a config error" \
  || record FAIL "negative startup did not fail as documented"

note "== AC-10: SIGTERM triggers graceful shutdown =="
docker run -d --name rfi-sig -e RFI_UPSTREAM_URL=http://127.0.0.1:9 "$IMAGE" >/dev/null
i=0
while [ "$i" -lt 15 ]; do
  docker logs rfi-sig 2>&1 | grep -q 'fault injector starting' && break
  i=$((i + 1)); sleep 1
done
start=$(date +%s)
docker stop -t 10 rfi-sig >/dev/null
stop_elapsed=$(( $(date +%s) - start ))
sig_code=$(docker inspect -f '{{.State.ExitCode}}' rfi-sig)
sig_logs=$(docker logs rfi-sig 2>&1 || true)
echo "$sig_logs" | grep -q 'shutdown signal received; exiting' \
  && [ "$sig_code" = "0" ] && [ "$stop_elapsed" -le 10 ] \
  && record PASS "SIGTERM: prompt clean exit (code ${sig_code}, stop ${stop_elapsed}s, shutdown log present)" \
  || record FAIL "SIGTERM handling: exit=${sig_code} stop=${stop_elapsed}s logs=$(echo "$sig_logs" | tail -1)"

docker compose --profile config --profile test down --remove-orphans >/dev/null 2>&1 || true

note ""
note "== summary =="
if [ "$FAILURES" -eq 0 ]; then
  note "ALL DOCKER ACCEPTANCE CHECKS PASSED"
else
  note "${FAILURES} CHECK(S) FAILED"
  exit 1
fi
