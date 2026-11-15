# Common commands for developing eventually. Run them inside the dev shell (`nix develop`).
# `just` on its own lists them.

data_dir := "target/data"

# List the recipes
default:
    @just --list --unsorted

# Build the frontend into crates/server/static/web, where the server embeds it
[group('build')]
[positional-arguments]
web *ARGS:
    cd crates/web && trunk build "$@"

# Build the release binary with the release frontend embedded
[group('build')]
build:
    just web --release
    cargo build --release -p eventually

# Build the container image
[group('build')]
image tag="eventually":
    docker build -t {{ tag }} .

# Run the Cot dev server on :8000, rebuilt and restarted on every change
[group('dev')]
dev-server: _web-once
    bacon run

# Run the frontend on :8080 with live reload, proxying /api to the dev server
[group('dev')]
dev-web:
    cd crates/web && trunk serve --public-url / --dist ../../target/web-dev

# Generate migrations for the models changed in crates/server
[group('dev')]
migrations:
    cot -p eventually migration make crates/server

# Run the release binary the way the container does, on :8000
[group('dev')]
run-prod: build
    mkdir -p {{ data_dir }}
    EVENTUALLY_DATA_DIR={{ data_dir }} EVENTUALLY_SECRET_KEY=local-secret-key EVENTUALLY_ADMIN_USERNAME=admin EVENTUALLY_ADMIN_PASSWORD=admin ./target/release/eventually --config production --listen 127.0.0.1:8000

# Run the container like a self-hoster (needs EVENTUALLY_SECRET_KEY)
[group('dev')]
up:
    docker compose up --build -d

# Stop the container started by `just up`
[group('dev')]
down:
    docker compose down

# Format all code
[group('check')]
fmt:
    cargo fmt --all

# Run clippy on the host and the wasm target
[group('check')]
lint: _web-once
    cargo clippy --workspace --all-targets -- -D warnings
    cargo clippy -p eventually-web --target wasm32-unknown-unknown -- -D warnings

# Run the Rust tests; extra arguments go to nextest, e.g. `just test -E 'test(clock)'`
[group('check')]
[positional-arguments]
test *ARGS: _web-once
    cargo nextest run --workspace "$@"

# Review changed insta snapshots, e.g. the OpenAPI spec
[group('check')]
snapshots:
    cargo insta review

# Check dependencies' licenses, advisories and sources
[group('check')]
deny:
    cargo deny check

# Run the browser tests against a running server (`just run-prod` or `just up`)
[group('check')]
e2e base_url="http://127.0.0.1:8000":
    cd e2e && npm ci --no-fund --no-audit && BASE_URL={{ base_url }} npx playwright test

# Run everything CI's check job runs
[group('check')]
ci:
    cargo fmt --all --check
    just web --release
    just lint
    just test
    just deny

# Build the frontend unless there's already a build for the server to embed
[private]
_web-once:
    @[ -f crates/server/static/web/index.html ] || just web
