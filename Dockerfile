FROM rust:1-slim AS builder
WORKDIR /usr/src/myapp
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/src/myapp/target \
    cargo build --release && cp target/release/musicbot /usr/local/bin/musicbot

FROM debian:trixie-slim
RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    curl \
    ffmpeg \
    python3 \
    python3-mutagen \
    unzip \
    && curl -L https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp -o /usr/local/bin/yt-dlp \
    && chmod a+rx /usr/local/bin/yt-dlp \
    && curl -fsSL https://github.com/oven-sh/bun/releases/latest/download/bun-linux-aarch64.zip -o /tmp/bun.zip \
    && unzip -q /tmp/bun.zip -d /tmp \
    && mv /tmp/bun-linux-aarch64/bun /usr/local/bin/bun \
    && chmod a+rx /usr/local/bin/bun \
    && rm -rf /tmp/bun.zip /tmp/bun-linux-aarch64 \
    && echo "--js-runtimes bun" > /etc/yt-dlp.conf \
    && rm -rf /var/lib/apt/lists/*

COPY --from=builder /usr/local/bin/musicbot /usr/local/bin/musicbot
CMD ["musicbot"]
