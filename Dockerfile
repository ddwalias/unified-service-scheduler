FROM rust:1.88-slim-bookworm AS builder

RUN apt-get update \
    && apt-get install --yes --no-install-recommends build-essential pkg-config ca-certificates \
    && update-ca-certificates \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app

COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY migrations ./migrations

RUN cargo build --release --bin unified-service-scheduler

FROM debian:bookworm-slim AS runtime

RUN apt-get update \
    && apt-get install --yes --no-install-recommends ca-certificates \
    && update-ca-certificates \
    && useradd --uid 10001 --create-home --shell /usr/sbin/nologin appuser \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app

COPY --from=builder /app/target/release/unified-service-scheduler /usr/local/bin/unified-service-scheduler

ENV APP_HOST=0.0.0.0
ENV APP_PORT=3000
ENV APP_DATABASE_MAX_CONNECTIONS=10
ENV APP_SEED_ON_START=false
ENV RUST_LOG=info,unified_service_scheduler=debug

EXPOSE 3000

USER appuser

CMD ["unified-service-scheduler"]
