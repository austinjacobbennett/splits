#!/usr/bin/env bash
# Idempotent environment bootstrap script for humans and coding agents.
# Safe to run repeatedly; never overwrites existing local secrets (.env).

set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

echo "==> Bootstrapping repository at: $REPO_ROOT"

# 1. Seed local .env from .env.example if missing
if [[ -f ".env.example" && ! -f ".env" ]]; then
  cp ".env.example" ".env"
  echo "  [ok] Created .env from .env.example (fill in local values as needed)"
elif [[ -f ".env" ]]; then
  echo "  [ok] Existing .env preserved"
fi

# 2. Install local pre-commit hook if inside a git repository
if git rev-parse --git-dir >/dev/null 2>&1; then
  HOOK_DIR="$(git rev-parse --git-path hooks)"
  HOOK_PATH="$HOOK_DIR/pre-commit"
  mkdir -p "$HOOK_DIR"

  if [[ -f "$HOOK_PATH" ]] && ! grep -q "scripts/pre-commit-check.sh" "$HOOK_PATH"; then
    echo "  [warn] Existing $HOOK_PATH found; add './scripts/pre-commit-check.sh' manually to enable starter guardrails."
  else
    cat >"$HOOK_PATH" <<'HOOK'
#!/usr/bin/env bash
set -euo pipefail
REPO_ROOT="$(git rev-parse --show-toplevel)"
exec "$REPO_ROOT/scripts/pre-commit-check.sh"
HOOK
    chmod +x "$HOOK_PATH"
    echo "  [ok] Installed git pre-commit hook -> scripts/pre-commit-check.sh"
  fi
else
  echo "  [info] Not a git repository yet; run 'git init' then re-run ./scripts/bootstrap.sh to install hooks."
fi

# 3. Check Rust toolchain (preferred default) and optional task runner
if command -v rustc >/dev/null 2>&1 && command -v cargo >/dev/null 2>&1; then
  echo "  [ok] Found Rust ($(rustc --version); $(cargo --version))"
else
  echo "  [warn] Rust toolchain not found. Install via https://rustup.rs"
fi

if command -v just >/dev/null 2>&1; then
  echo "  [ok] Found 'just' ($(just --version))"
else
  echo "  [info] 'just' not found (optional). Install via 'cargo install just' or run cargo commands directly."
fi

# 4. Fetch Cargo dependencies if Cargo.toml is present
if [[ -f "Cargo.toml" ]]; then
  if command -v cargo >/dev/null 2>&1; then
    echo "  [run] Fetching Cargo dependencies..."
    cargo fetch
  else
    echo "  [warn] Cargo.toml found, but 'cargo' is not installed; skipping 'cargo fetch'."
  fi
else
  echo "  [info] No Cargo.toml yet; run 'cargo init' (or add a workspace Cargo.toml) when starting your crate."
fi

# Add companion toolchain setup below if needed (e.g., pnpm install for TypeScript/WASM, uv sync for PyO3)

echo "==> Bootstrap complete."
