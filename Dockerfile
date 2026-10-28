# syntax=docker/dockerfile:1
#
# One statically linked binary with the frontend embedded, on distroless (docs/STACK.md 4).
#
#   docker build -t eventually .
#   docker run -p 8000:8000 -v eventually-data:/data -e EVENTUALLY_SECRET_KEY=... eventually
#
# The `binary` target exports just the binary, for running it without a container:
#
#   docker build --target binary --output dist .

# Keep these in step with flake.nix (Rust, Trunk) and Cargo.toml (wasm-bindgen).
ARG RUST_VERSION=1.99.1
ARG ALPINE_VERSION=3.24
ARG CARGO_CHEF_VERSION=0.1.78
ARG TRUNK_VERSION=0.22.0
ARG WASM_BINDGEN_VERSION=0.2.129

FROM docker.io/library/rust:${RUST_VERSION}-alpine${ALPINE_VERSION} AS chef
ARG RUST_VERSION
ARG CARGO_CHEF_VERSION
ARG TRUNK_VERSION
ARG WASM_BINDGEN_VERSION
# Use the image's toolchain, not the `stable` channel that rust-toolchain.toml asks rustup for:
# otherwise rustup installs a second toolchain after `COPY . .` and the cooked dependencies are
# built again.
ENV RUSTUP_TOOLCHAIN=${RUST_VERSION}
# binaryen provides wasm-opt for Trunk's release build
RUN apk add --no-cache musl-dev binaryen
RUN rustup target add wasm32-unknown-unknown
RUN cargo install --locked cargo-chef --version "${CARGO_CHEF_VERSION}"
RUN arch="$(uname -m)" \
    && wget -qO- "https://github.com/trunk-rs/trunk/releases/download/v${TRUNK_VERSION}/trunk-${arch}-unknown-linux-musl.tar.gz" \
        | tar -xz -C /usr/local/bin trunk \
    && wget -qO- "https://github.com/wasm-bindgen/wasm-bindgen/releases/download/${WASM_BINDGEN_VERSION}/wasm-bindgen-${WASM_BINDGEN_VERSION}-${arch}-unknown-linux-musl.tar.gz" \
        | tar -xz -C /usr/local/bin --strip-components=1 \
            "wasm-bindgen-${WASM_BINDGEN_VERSION}-${arch}-unknown-linux-musl/wasm-bindgen"
WORKDIR /src

FROM chef AS planner
COPY . .
RUN cargo chef prepare --recipe-path recipe.json

FROM chef AS builder
COPY --from=planner /src/recipe.json recipe.json
# dependencies only, cached until Cargo.toml or Cargo.lock change
RUN cargo chef cook --release --recipe-path recipe.json -p eventually \
    && cargo chef cook --release --recipe-path recipe.json -p eventually-web --target wasm32-unknown-unknown
COPY . .
# The frontend first: the server embeds crates/server/static/web at compile time.
RUN cd crates/web && trunk build --release --offline
RUN cargo build --release -p eventually \
    && mkdir /data

FROM scratch AS binary
COPY --from=builder /src/target/release/eventually /eventually

FROM gcr.io/distroless/static-debian12:nonroot
COPY --from=builder /src/target/release/eventually /eventually
# owned by the nonroot user, so a new named volume on /data is writable
COPY --from=builder --chown=nonroot:nonroot /data /data
ENV EVENTUALLY_DATA_DIR=/data
VOLUME /data
EXPOSE 8000
ENTRYPOINT ["/eventually", "--config", "production", "--listen", "0.0.0.0:8000"]
