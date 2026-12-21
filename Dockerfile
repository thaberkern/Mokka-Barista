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
    && apt-get install -y --no-install-recommends ca-certificates curl gosu ${EXTRA_APT} \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --gid 1000 mokka \
    && useradd --uid 1000 --gid 1000 --home-dir /var/lib/mokkabarista --shell /sbin/nologin mokka \
    && mkdir -p /var/lib/mokkabarista /var/cache/mokkabarista \
    && chown -R mokka:mokka /var/lib/mokkabarista /var/cache/mokkabarista
COPY --from=builder /usr/local/bin/service /usr/local/bin/service
RUN ln -s /usr/local/bin/service "/usr/local/bin/${CRATE}" \
    && printf '#!/bin/sh\nset -e\nif [ "$(id -u)" = "0" ]; then\n  for d in /var/lib/mokkabarista /var/cache/mokkabarista; do\n    [ -d "$d" ] && chown -R mokka:mokka "$d" 2>/dev/null || true\n  done\n  exec gosu mokka /usr/local/bin/service "$@"\nfi\nexec /usr/local/bin/service "$@"\n' > /usr/local/bin/entrypoint.sh \
    && chmod +x /usr/local/bin/entrypoint.sh
ENTRYPOINT ["/usr/local/bin/entrypoint.sh"]
