#!/usr/bin/env bash
# Deterministic pre-commit guardrail:
#   1. Blocks committing sensitive files (.env, private keys, local .mcp.json).
#   2. Scans staged content (not unstaged working tree) for high-confidence secret leaks.
#   3. Optionally runs project verification checks when PRE_COMMIT_RUN_CHECKS=1.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_CANDIDATE="$(cd "$SCRIPT_DIR/.." && pwd)"

if ! REPO_ROOT="$(git -C "$REPO_CANDIDATE" rev-parse --show-toplevel 2>/dev/null)"; then
  echo "[pre-commit] Error: $REPO_CANDIDATE is not inside a git working tree." >&2
  exit 1
fi

cd "$REPO_ROOT"

FAILED=0

# Collect staged added/copied/modified/renamed files safely (handles spaces/special chars)
STAGED_FILES=()
while IFS= read -r -d '' file; do
  STAGED_FILES+=("$file")
done < <(git diff --cached --name-only --diff-filter=ACMR -z)

if [[ ${#STAGED_FILES[@]} -eq 0 ]]; then
  echo "[pre-commit] No staged files to check."
  exit 0
fi

# 1. Block sensitive filenames
is_blocked_filename() {
  local path="$1"
  local base
  base="$(basename -- "$path")"

  # Allow safe templates
  case "$base" in
    .env.example|.env.sample|.env.template|.mcp.json.example)
      return 1
      ;;
  esac

  case "$base" in
    .env|.env.*|.mcp.json|*.pem|*.key|*.p12|*.pfx|id_rsa|id_ed25519|id_ecdsa)
      return 0
      ;;
  esac

  return 1
}

# High-confidence secret patterns (extend or replace with gitleaks/trufflehog as your repo grows)
SECRET_REGEX='(-----BEGIN (RSA |EC |DSA |OPENSSH |PGP )?PRIVATE KEY-----|AKIA[0-9A-Z]{16}|gh[pousr]_[A-Za-z0-9_]{36,}|github_pat_[A-Za-z0-9_]{22,}|xox[baprs]-[0-9A-Za-z-]{10,}|sk-(proj-|live-|test-)?[A-Za-z0-9]{20,})'

for file in "${STAGED_FILES[@]}"; do
  if is_blocked_filename "$file"; then
    echo "[pre-commit] BLOCKED sensitive file: $file" >&2
    echo "             Move secrets to .env (gitignored) or commit an *.example template instead." >&2
    FAILED=1
    continue
  fi

  # Inspect the exact staged blob from git's index (not the unstaged working tree)
  # Skip binary blobs cleanly (grep -I treats binary input as non-matching)
  if git show ":$file" 2>/dev/null | LC_ALL=C grep -Iq . ; then
    MATCH_LINES="$(git show ":$file" 2>/dev/null | grep -En "$SECRET_REGEX" | cut -d: -f1 | paste -sd, - || true)"
    if [[ -n "$MATCH_LINES" ]]; then
      echo "[pre-commit] BLOCKED potential secret in staged file: $file (line(s): $MATCH_LINES; content redacted)" >&2
      FAILED=1
    fi
  fi
done

if [[ "$FAILED" -ne 0 ]]; then
  echo "[pre-commit] Commit blocked. Remove sensitive files/secrets before committing (never bypass with --no-verify)." >&2
  exit 1
fi

# 2. Optional fast project checks (set PRE_COMMIT_RUN_CHECKS=1 once justfile is configured)
if [[ "${PRE_COMMIT_RUN_CHECKS:-0}" == "1" ]]; then
  if command -v just >/dev/null 2>&1; then
    just check
  else
    echo "[pre-commit] PRE_COMMIT_RUN_CHECKS=1 is set, but 'just' is not installed." >&2
    exit 1
  fi
fi

echo "[pre-commit] Passed (${#STAGED_FILES[@]} staged file(s) checked)."
