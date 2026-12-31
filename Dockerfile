# Colima (linux/arm64) deployment image for agent-cassette core + web UI.
# Build:  docker build -t agent-cassette:latest .
# Run:    docker run -d --name agent-cassette -p 28652:28652 -p 8081:8081 \
#             --network cassette-net -v agent-cassette-data:/app/data \
#             agent-cassette:latest

# ---- Stage 1: React UI build -------------------------------------------------
FROM node:22-slim AS ui-builder
WORKDIR /ui
COPY web/ui/package.json web/ui/package-lock.json* ./
RUN npm install --no-audit --no-fund
COPY web/ui .
RUN npm run build
# output: /ui/../dist = /dist (vite outDir: ../dist, relative to /ui)

# ---- Stage 2: Rust build ------------------------------------------------------
FROM rust:1-slim AS builder

# cc is required to link the release binary.
RUN apt-get update \
    && apt-get install -y --no-install-recommends gcc libc6-dev \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /build

# Dependency cache layer: workspace manifests + stub sources first.
# .cargo/config.toml 随仓库携带 rsproxy 镜像配置，容器内编译同样走国内源。
COPY Cargo.toml Cargo.lock ./
COPY .cargo .cargo
COPY web/Cargo.toml web/
COPY benchmark/support/aenv-simulator/Cargo.toml benchmark/support/aenv-simulator/
RUN mkdir -p src web/src \
    && echo 'fn main() {}' > src/main.rs \
    && echo 'fn main() {}' > web/src/main.rs \
    && cargo build --release \
    && rm -rf src web/src

# Real build: both the core binary and the web BFF.
COPY src src
COPY web/src web/src
RUN mkdir -p web/src \
    && touch src/main.rs web/src/main.rs \
    && cargo build --release --package agent-cassette --package agent-cassette-web

# ---- Stage 3: Runtime ---------------------------------------------------------
FROM debian:trixie-slim

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --create-home appuser

WORKDIR /app
COPY --from=builder /build/target/release/agent-cassette /usr/local/bin/agent-cassette
COPY --from=builder /build/target/release/agent-cassette-web /usr/local/bin/agent-cassette-web
COPY --from=ui-builder /dist /app/web/dist
COPY config.docker.toml /app/config.toml
COPY docker-entrypoint.sh /usr/local/bin/docker-entrypoint.sh

# Empty upstream catalog: skips first-boot upstream registration probing.
# Replay mode does not need a reachable upstream.
# docker named volumes copy this seed content on first use.
RUN mkdir -p /app/data \
    && echo '{"entries": []}' > /app/data/upstreams.json \
    && chmod +x /usr/local/bin/docker-entrypoint.sh \
    && chown -R appuser:appuser /app

USER appuser
EXPOSE 28652 8081
VOLUME /app/data

ENTRYPOINT ["docker-entrypoint.sh"]
