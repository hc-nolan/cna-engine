FROM node:24-bookworm-slim AS web
WORKDIR /src/web
COPY web/package.json web/package-lock.json ./
RUN npm ci
COPY web/ ./
RUN npm run build

FROM rust:1-bookworm AS server
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY docs/data ./docs/data
RUN cargo build --release -p cna-server

FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=server /src/target/release/cna-server /usr/local/bin/cna-server
COPY --from=web /src/web/dist ./web/dist
ENV CNA_ADDR=0.0.0.0:8080 \
    CNA_GAMES_DIR=/data/games \
    PLAYERS_CONFIG=/data/players.json \
    MEMORY_URL=http://memory:4319
USER 1000:1000
EXPOSE 8080
CMD ["cna-server"]
