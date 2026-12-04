# Render build trực tiếp từ file này (xem render.yaml).
# Build Rust + WASM rất tốn RAM, nên: 1 tiến trình biên dịch, không LTO, dùng cargo-leptos build sẵn.
FROM rust:1-bookworm AS builder
ARG CARGO_LEPTOS_VERSION=0.3.11
RUN rustup target add wasm32-unknown-unknown \
 && curl -fsSL "https://github.com/leptos-rs/cargo-leptos/releases/download/v${CARGO_LEPTOS_VERSION}/cargo-leptos-x86_64-unknown-linux-gnu.tar.gz" -o /tmp/cl.tar.gz \
 && mkdir /tmp/cl && tar -xzf /tmp/cl.tar.gz -C /tmp/cl \
 && find /tmp/cl -type f -name cargo-leptos -exec install -m 0755 {} /usr/local/bin/cargo-leptos \; \
 && rm -rf /tmp/cl /tmp/cl.tar.gz \
 && cargo-leptos --version
WORKDIR /app
COPY . .
ENV CARGO_BUILD_JOBS=1 \
    CARGO_INCREMENTAL=0
RUN cargo leptos build --release

FROM debian:bookworm-slim
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates libssl3 \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --create-home app
WORKDIR /app
COPY --from=builder /app/target/release/event-visual /app/event-visual
COPY --from=builder /app/target/site /app/site
ENV LEPTOS_OUTPUT_NAME=ev-app \
    LEPTOS_SITE_ROOT=site \
    LEPTOS_SITE_PKG_DIR=pkg \
    LEPTOS_SITE_ADDR=0.0.0.0:8080 \
    RUST_LOG=info
USER app
EXPOSE 8080
CMD ["/app/event-visual"]
