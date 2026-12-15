# Building:
# docker build -t lxp-bridge .
#
# Published images are built by .github/workflows from ci/Dockerfile.
#
# The Rust version is pinned: newer ones can't compile sqlx 0.6, and the build must be on the same
# Debian release as the image it is copied into, for glibc and libssl.

FROM rust:1.96-bullseye as builder
WORKDIR /usr/src/lxp-bridge
COPY Cargo.toml .
COPY Cargo.lock .
COPY src src
COPY db db
RUN cargo install --path .


FROM debian:bullseye-slim
RUN apt-get update && apt-get install -y libssl1.1 && rm -rf /var/lib/apt/lists/*
COPY --from=builder /usr/local/cargo/bin/lxp-bridge /usr/local/bin/lxp-bridge
ENTRYPOINT ["lxp-bridge", "-c", "/etc/config.yaml"]
