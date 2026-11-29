# Build
FROM rust:1.83-slim AS build
WORKDIR /src
RUN apt-get update && apt-get install -y pkg-config libssl-dev && rm -rf /var/lib/apt/lists/*
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
RUN cargo build --release -p xui-server

# Runtime
FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y ca-certificates && rm -rf /var/lib/apt/lists/*
RUN useradd -r -u 10001 xui && mkdir -p /data && chown xui /data
COPY --from=build /src/target/release/xui-server /usr/local/bin/xui-server
COPY crates/server/migrations /opt/xui-cloud/migrations
USER xui
ENV XUI_BIND=0.0.0.0:2053 \
    XUI_DATABASE_URL=sqlite:///data/xui-cloud.db?mode=rwc \
    XUI_MIGRATIONS_DIR=/opt/xui-cloud/migrations
VOLUME ["/data"]
EXPOSE 2053
HEALTHCHECK --interval=30s --timeout=3s \
  CMD ["/usr/local/bin/xui-server", "--health"]
ENTRYPOINT ["/usr/local/bin/xui-server"]
