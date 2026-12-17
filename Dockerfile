# syntax=docker/dockerfile:1
# Multi-stage image for the Rust Fault Injector Sidecar (rfi-control).
# Author: Rudy Ryanto.
#
# Stage 1: pinned official Rust builder, static musl link of the two binaries
#          (main entrypoint + std-only healthcheck helper).
# Stage 2: distroless/static runtime: no shell, no package manager, non-root
#          numeric user, exec-form entrypoint so SIGTERM reaches PID 1.

ARG RUST_VERSION=1.95.0
ARG APP_VERSION=0.1.0
ARG GIT_REVISION=unknown

# ---------------------------------------------------------------- builder ---
FROM rust:${RUST_VERSION} AS builder
ARG TARGETARCH

# Map the build platform to its musl target triple and prepare the toolchain.
RUN set -eux; \
    case "${TARGETARCH}" in \
      amd64) triple=x86_64-unknown-linux-musl ;; \
      arm64) triple=aarch64-unknown-linux-musl ;; \
      *) echo "unsupported TARGETARCH: ${TARGETARCH}" >&2; exit 1 ;; \
    esac; \
    echo "${triple}" > /triple; \
    rustup target add "${triple}"; \
    apt-get update; \
    apt-get install -y --no-install-recommends musl-tools; \
    rm -rf /var/lib/apt/lists/*

# Fully static binaries against the toolchain's self-contained musl libc.
ENV RUSTFLAGS="-C target-feature=+crt-static" \
    CARGO_PROFILE_RELEASE_STRIP=symbols

WORKDIR /build
# Manifests and lockfile first so dependency compilation stays cacheable
# across source-only changes. --locked guarantees lock/manifest agreement.
COPY Cargo.toml Cargo.lock ./
COPY crates/core/Cargo.toml crates/core/Cargo.toml
COPY crates/proxy/Cargo.toml crates/proxy/Cargo.toml
COPY crates/control/Cargo.toml crates/control/Cargo.toml

# Stub sources matching the real bin/lib layout, then warm the dependency
# layers without any real application code in the context hash.
RUN set -eux; \
    mkdir -p crates/core/src crates/proxy/src crates/control/src/bin crates/control/tests; \
    echo 'pub fn _build_cache_stub() {}' > crates/core/src/lib.rs; \
    echo 'pub fn _build_cache_stub() {}' > crates/proxy/src/lib.rs; \
    echo 'pub fn _build_cache_stub() {}' > crates/control/src/lib.rs; \
    echo 'fn main() {}' > crates/control/src/main.rs; \
    echo 'fn main() {}' > crates/control/src/bin/rfi-healthcheck.rs; \
    cargo build --release --locked --target "$(cat /triple)" --bins

# Real sources: replace stubs and rebuild; only the final binaries remain.
COPY crates/ crates/
# Static-link assertion: a binary with no ELF INTERP segment has no dynamic
# loader dependency at all (works for both musl triples regardless of the
# host's ldd wording).
RUN set -eux; \
    find crates -name '*.rs' -exec touch {} + ; \
    cargo build --release --locked --target "$(cat /triple)" --bins; \
    mkdir -p /out; \
    cp "target/$(cat /triple)/release/rfi-control" /out/; \
    cp "target/$(cat /triple)/release/rfi-healthcheck" /out/; \
    for bin in /out/rfi-control /out/rfi-healthcheck; do \
      if readelf -l "$bin" | grep -q INTERP; then \
        echo "unexpected dynamic loader dependency in $bin" >&2; exit 1; \
      fi; \
    done

# ---------------------------------------------------------------- runtime ---
FROM gcr.io/distroless/static-debian12 AS runtime
ARG APP_VERSION
ARG GIT_REVISION

LABEL org.opencontainers.image.title="rfi-control" \
      org.opencontainers.image.description="Rust HTTP/1.1 reverse-proxy sidecar for controlled delay and HTTP abort fault injection" \
      org.opencontainers.image.authors="Rudy Ryanto" \
      org.opencontainers.image.version="${APP_VERSION}" \
      org.opencontainers.image.revision="${GIT_REVISION}" \
      org.opencontainers.image.licenses="MIT" \
      org.opencontainers.image.source="https://github.com/MRdyRy/rust-fault-injector"

COPY --from=builder --chown=65532:65532 /out/rfi-control /usr/local/bin/rfi-control
COPY --from=builder --chown=65532:65532 /out/rfi-healthcheck /usr/local/bin/rfi-healthcheck

# Optional config file location: an absent file is tolerated by the app, so
# this default never breaks startup; real values arrive via env or mounts.
# No upstream URL, addresses, or secrets are baked into any layer.
ENV RFI_CONFIG=/etc/rfi/rules.yaml \
    RFI_HEALTHCHECK_URL=http://127.0.0.1:8081/health

USER 65532:65532

# Liveness only: the control plane's real GET /health endpoint. Readiness
# probing against the injected upstream (which fault tests may deliberately
# break) stays an operator-side decision; see docs/DOCKER.md.
HEALTHCHECK --interval=10s --timeout=3s --retries=3 --start-period=5s \
  CMD ["/usr/local/bin/rfi-healthcheck"]

ENTRYPOINT ["/usr/local/bin/rfi-control"]
