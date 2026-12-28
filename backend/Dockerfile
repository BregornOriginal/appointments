FROM rust:1.88.0-bookworm AS application-quality
ENV RUSTUP_HOME=/usr/local/rustup \
    CARGO_HOME=/usr/local/cargo \
    RUSTUP_TOOLCHAIN=1.88.0 \
    PATH="/usr/local/cargo/bin:/usr/local/rustup/toolchains/1.88.0-x86_64-unknown-linux-gnu/bin:${PATH}"
RUN rustup component add rustfmt clippy llvm-tools-preview && \
    cargo install --locked cargo-llvm-cov --version 0.6.21 && \
    cargo install --locked cargo-audit --version 0.23.0 && \
    cargo install --locked cargo-deny --version 0.20.2
WORKDIR /workspace
COPY . .
COPY docker/quality.sh /usr/local/bin/quality
RUN chmod +x /usr/local/bin/quality
FROM rust:1.95.0-bookworm AS audit-quality
ENV RUSTUP_HOME=/usr/local/rustup \
    CARGO_HOME=/usr/local/cargo \
    RUSTUP_TOOLCHAIN=1.95.0 \
    PATH="/usr/local/cargo/bin:/usr/local/rustup/toolchains/1.95.0-x86_64-unknown-linux-gnu/bin:${PATH}"
RUN cargo install --locked cargo-audit --version 0.23.0 && \
    cargo install --locked cargo-deny --version 0.22.2
WORKDIR /workspace
COPY . .
FROM application-quality AS build
RUN cargo build --release --locked
FROM debian:bookworm-slim AS runtime
RUN useradd --system --create-home --uid 10001 bookflow && apt-get update && apt-get install -y --no-install-recommends ca-certificates wget && rm -rf /var/lib/apt/lists/*
USER bookflow
COPY --from=build /workspace/target/release/bookflow-backend /usr/local/bin/bookflow-backend
COPY --from=build /workspace/target/release/bookflow-admin /usr/local/bin/bookflow-admin
COPY --from=build /workspace/target/release/bookflow-georef /usr/local/bin/bookflow-georef
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/bookflow-backend"]
