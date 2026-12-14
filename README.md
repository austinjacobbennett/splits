# Agentic Repo Starter Kit

A reusable, Rust-first, tool-agnostic repository foundation for human + AI agent engineering, built around two core focuses—**Curiosity & Integrity**—and a four-stage workflow mantra:

> **Try → Test → Break → Fix**

Defaults to **Rust** (and Rust-friendly companion ecosystems like TypeScript/WASM, Python + PyO3, and C/C++ FFI when a secondary language is justified).

## What's Included

```text
.
├── AGENTS.md                              # Single source of truth for all coding agents (Rust-first)
├── CLAUDE.md                              # Thin pointer -> AGENTS.md
├── GEMINI.md                              # Thin pointer -> AGENTS.md
├── justfile                               # Standardized commands (Cargo/Rust defaults out of the box)
├── .env.example                           # Safe local environment variable template
├── .mcp.json.example                      # Read-first MCP server template (no hardcoded secrets)
├── .gitignore                             # Protects .env, keys, local .mcp.json, and agent scratch files
├── .github/
│   ├── copilot-instructions.md            # Thin pointer -> AGENTS.md
│   └── PULL_REQUEST_TEMPLATE.md           # PR evidence checklist (Try -> Test -> Break -> Fix)
├── .agents/
│   └── skills/
│       └── feature-delivery/SKILL.md      # Open Agent Skills template for end-to-end feature delivery
├── docs/
│   ├── architecture.md                    # Lightweight system map and component boundaries
│   ├── adr/                               # Architecture Decision Records (captures *why*)
│   │   ├── README.md
│   │   └── 0000-template.md
│   └── playbooks/
│       └── bug-triage.md                  # Root-cause debugging & regression playbook
├── scripts/
│   ├── bootstrap.sh                       # Idempotent local setup + Rust toolchain check + git hook
│   └── pre-commit-check.sh                # Blocks staged .env/keys and high-confidence secret leaks
└── examples/
    └── scoped-AGENTS.md                   # Template for nested crate/package AGENTS.md overrides
```

## 5-Minute Adoption Checklist

1. **Create a repo from this template** (via GitHub **Use this template** or `gh repo create --template`).
2. **Initialize your crate/workspace:** Run `cargo init` (or create a workspace `Cargo.toml`).
3. **Fill in [`AGENTS.md`](AGENTS.md):** Replace `<placeholder>` fields for your project, stack, and invariants; delete anything that does not apply.
4. **Customize [`justfile`](justfile):** Ready for Rust/Cargo by default; extend recipes if you add companion packages (e.g., TypeScript/WASM or PyO3).
5. **Run `./scripts/bootstrap.sh`:** Seeds `.env` from `.env.example` (without overwriting existing `.env`), checks your Rust toolchain, fetches Cargo dependencies if `Cargo.toml` exists, and installs the local git pre-commit secret guardrail (`scripts/pre-commit-check.sh`).
6. **Document your baseline:** Fill in [`docs/architecture.md`](docs/architecture.md) and record your first key decision in [`docs/adr/`](docs/adr/README.md).
7. **Keep it alive:** Whenever a PR review catches a repeat agent mistake or subtle trap, add a one-line invariant to [`AGENTS.md`](AGENTS.md) Section 8—or better yet, encode it in Clippy, a linter, or a pre-commit check.

## Optional: Enable Full Pre-Commit Verification

Once your `justfile` commands are configured, you can opt in to running `just check` on every commit:

```bash
PRE_COMMIT_RUN_CHECKS=1 git commit -m "feat: ..."
```
