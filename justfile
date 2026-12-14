# Standardized project commands referenced by AGENTS.md and CI.
# Defaults to Cargo/Rust out of the box; extend recipes if you add companion
# packages (e.g., TypeScript/WASM or Python+PyO3).

set shell := ["bash", "-euo", "pipefail", "-c"]

default:
    @just --list

# Bootstrap local environment and git hooks
setup:
    ./scripts/bootstrap.sh

# Fetch / install project dependencies
install:
    cargo fetch

# Start local development run
dev:
    cargo run

# Build artifacts / binaries
build:
    cargo build

# Run linter (treats warnings as errors)
lint:
    cargo clippy --all-targets --all-features -- -D warnings

# Format source files
format:
    cargo fmt --all

# Verify formatting without modifying files
format-check:
    cargo fmt --all -- --check

# Run static typecheck
typecheck:
    cargo check --all-targets --all-features

# Run full test suite
test:
    cargo test --all-targets

# Run a single targeted test or filter (fast iteration loop)
test-one filter:
    cargo test {{filter}}

# Full pre-PR verification suite (used in the Fix stage)
check: format-check lint typecheck test
    @echo "All verification checks passed."
