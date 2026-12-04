build-ui:
    cd web && bun install --frozen-lockfile && bun run build

build: build-ui
    cargo build --release -p pneumo

check:
    cargo fmt --all --check
    cargo clippy --workspace --all-targets
    cargo test --workspace
    cd web && bun run check
