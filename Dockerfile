FROM rust:1-bookworm AS builder
ARG CRATE
WORKDIR /app
COPY Cargo.toml ./
COPY crates ./crates
RUN cargo build --release -p "${CRATE}" && cp "target/release/${CRATE}" /usr/local/bin/service

FROM debian:bookworm-slim AS runtime
ARG CRATE
ARG EXTRA_APT=""
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl ${EXTRA_APT} \
    && rm -rf /var/lib/apt/lists/*
COPY --from=builder /usr/local/bin/service /usr/local/bin/service
RUN ln -s /usr/local/bin/service "/usr/local/bin/${CRATE}"
ENTRYPOINT ["/usr/local/bin/service"]
