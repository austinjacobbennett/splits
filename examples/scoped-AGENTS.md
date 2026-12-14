# `<crate-or-package-name>` — Scoped AGENTS.md

> Copy this file into a subdirectory (e.g., `crates/billing/AGENTS.md` or `web/AGENTS.md`) to add local rules for that crate or companion package.
> Inherits all core principles (**Curiosity & Integrity**), Rust-first language preferences, workflow (**Try → Test → Break → Fix**), and guardrails from the root [`AGENTS.md`](../AGENTS.md).

## Scope & Ownership

- **Directory:** `<e.g., crates/billing/ or web/>`
- **Responsibility:** `<one-sentence description of what this crate/package owns>`
- **Public Interface:** `<e.g., src/lib.rs, WASM/PyO3 bindings, OpenAPI spec>`

## Local Commands

| Task | Command |
| :--- | :--- |
| Run package tests | `<e.g., cargo test -p billing>` |
| Run single test | `<e.g., cargo test -p billing test_name>` |
| Lint & typecheck | `<e.g., cargo clippy -p billing --all-targets -- -D warnings>` |

## Local Conventions & Invariants

- `<e.g., All monetary amounts use integer minor units (i64 cents); never f64.>`
- `<e.g., Keep core business logic in Rust; keep companion TypeScript/Python layers thin over shared bindings.>`

## High-Risk Areas (Extra *Break* Scrutiny)

- `<e.g., Webhook signature verification and idempotency keys>`
- `<e.g., Pagination cursor encoding and timezone boundary rollovers>`
