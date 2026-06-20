# Multi-stage build of the `navier` binary (docs/OBSERVABILITY.md §6, mirrors rbp/Dockerfile).
# cargo-chef caches the dependency layer so a source-only change doesn't rebuild the world.
# `research` (heavy duckdb/polars, offline-only) is a workspace member but NOT an `app` dependency,
# so `-p app` never compiles it — the live image stays lean.

FROM rust:1 AS chef
RUN cargo install cargo-chef --locked
WORKDIR /app

FROM chef AS planner
COPY . .
RUN cargo chef prepare --recipe-path recipe.json

FROM chef AS builder
COPY --from=planner /app/recipe.json recipe.json
# Cook only `app`'s dependency tree (excludes research's polars/duckdb).
RUN cargo chef cook --release --recipe-path recipe.json -p app
COPY . .
RUN cargo build --release -p app --bin navier

FROM debian:bookworm-slim AS navier
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=builder /app/target/release/navier /usr/local/bin/navier
COPY config ./config
# In-container defaults: bind the metrics endpoint to all interfaces so it is scrapeable from the
# host/network, and emit JSON logs for ingestion (docs/OBSERVABILITY.md §5).
ENV NAVIER_METRICS_ADDR=0.0.0.0:9100
ENV NAVIER_LOG_FORMAT=json
EXPOSE 9100
ENTRYPOINT ["navier"]
CMD ["--help"]
