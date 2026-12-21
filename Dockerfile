# BuildKit. The pinned Debian builder includes pkg-config and OpenSSL headers.
FROM rust:1.95.0-trixie@sha256:f49565f188ee00bc2a18dd418183f2c5f23ef7d6e691890517ed341a598f67c3 AS builder
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates/ crates/
COPY deploy/runtime-tree.sh /tmp/runtime-tree.sh
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    --mount=type=secret,id=cargo_ca \
    if [ -f /run/secrets/cargo_ca ]; then export CARGO_HTTP_CAINFO=/run/secrets/cargo_ca; fi && \
    cargo build --locked --release --bin posql-server && \
    sh /tmp/runtime-tree.sh target/release/posql-server /runtime

FROM scratch AS gateway
COPY --from=builder /runtime/ /
ARG REVISION=local
LABEL org.opencontainers.image.source="https://github.com/OrgGem/posql" \
      org.opencontainers.image.revision="${REVISION}"
USER 65532:65532
EXPOSE 1433
STOPSIGNAL SIGTERM
ENTRYPOINT ["/usr/local/bin/posql-server"]
