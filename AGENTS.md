# AGENTS.md

> Single source of truth for AI coding agents working in this repository.
> Replace `<placeholder>` values with your project's details and delete any sections that do not apply.
> Keep this file concise and concrete—move long guides into `docs/` and repeatable procedures into `.agents/skills/`.

## Core Focuses: Curiosity & Integrity

- **Curiosity:** Investigate before assuming. Read surrounding code, types, tests, ADRs (`docs/adr/`), and git history to understand *why* things work as they do. Question assumptions, probe edge cases, and trace root causes instead of patching symptoms.
- **Integrity:** Report reality, never wishful thinking. Ground every claim in observed behavior and executed checks. Never fabricate outputs, silently swallow failures, or weaken tests to make a run pass. Be transparent about trade-offs, unknowns, and what could not be verified.

## 1. Project Overview

- **Project:** `<project-name>` — `<one-sentence description of what this repo does>`
- **Preferred Language:** **Rust** — prefer Rust by default for new services, CLIs, libraries, core domain logic, and performance/safety-critical code.
- **Companion Languages:** When another language is needed (e.g., web UI, data/ML workflows, or system interop), prefer languages and toolchains that pair cleanly with Rust—such as **TypeScript / WebAssembly** (`wasm-bindgen`, Tauri, web clients paired with Rust backends), **Python via PyO3 / `maturin`**, **C/C++ FFI** (`cxx`/`cbindgen`), or thin POSIX shell glue. Avoid introducing unrelated runtimes when Rust (or a Rust-backed bridge) fits.
- **Primary Stack:** `Rust (preferred default) — <e.g., Tokio, Axum, SQLx, TypeScript+WASM, PyO3>`
- **Package Manager / Runtime:** `Cargo / rustup (stable) — <plus companion toolchains if applicable>`
- **Primary Entry Points:** `<e.g., src/main.rs, src/lib.rs, crates/<name>/src/lib.rs>`

### Repository Map

```text
.
├── AGENTS.md                   # Root agent instructions (single source of truth)
├── .agents/skills/             # Reusable step-by-step agent skills
├── .github/                    # PR templates, CI workflows, and Copilot pointer
├── docs/
│   ├── architecture.md         # System overview and component boundaries
│   ├── adr/                    # Architecture Decision Records (*why* choices exist)
│   └── playbooks/              # Operational and debugging playbooks
├── scripts/                    # Bootstrap and deterministic pre-commit checks
├── <src/ or crates/>           # Core Rust application / workspace crates
└── <tests/>                    # Integration and end-to-end tests
```

## 2. Commands

Run these commands from the repository root (see `justfile` for definitions; defaults target Cargo/Rust):

| Task | Command |
| :--- | :--- |
| Bootstrap environment | `./scripts/bootstrap.sh` |
| Fetch / install dependencies | `just install` *(default: `cargo fetch`)* |
| Start local dev | `just dev` *(default: `cargo run`)* |
| Build | `just build` *(default: `cargo build`)* |
| Run full test suite | `just test` *(default: `cargo test --all-targets`)* |
| Run a single test / filter | `just test-one <test_name>` *(default: `cargo test <test_name>`)* |
| Lint | `just lint` *(default: `cargo clippy --all-targets --all-features -- -D warnings`)* |
| Format | `just format` *(default: `cargo fmt --all`)* |
| Typecheck | `just typecheck` *(default: `cargo check --all-targets --all-features`)* |
| Full pre-PR verification | `just check` |

> Prefer running `just test-one <test_name>` while iterating, then run `just check` before finishing.

## 3. Agent Workflow: Try → Test → Break → Fix

Operate through four explicit stages, looping until the solution holds up cleanly:

1. **Try (Explore & Build):** Lead with curiosity—read existing modules, types, ADRs (`docs/adr/`), git history, and neighboring tests before writing code. For non-trivial changes, state a brief plan and call out ambiguities or trade-offs. Implement the smallest focused change needed to test your approach without refactoring unrelated code.
2. **Test (Verify Baseline & Behavior):** Run targeted tests, typechecks, and linters to confirm the change meets requirements and preserves existing behavior. Report only verified results; if a check cannot be run, explicitly say so and why.
3. **Break (Stress & Challenge):** Actively try to break your own work. Probe edge cases, malformed or empty inputs, boundary conditions, failure paths, concurrency/state assumptions, and unintended side effects in adjacent code. Add tests for any gaps or failure modes you uncover.
4. **Fix (Harden & Re-verify):** Address root causes—not surface symptoms—for every issue surfaced in *Break*. Re-run the full relevant suite (`just check`) and confirm everything passes with integrity (no skipped assertions, no lint bypasses, no leftover debug code).

> **Handling Blockers:** If requirements are ambiguous, a migration is destructive, or credentials/environment access is missing, stop and ask rather than guessing or working around safeguards.

## 4. Coding Standards & Conventions

- **Language Selection:** Default to **Rust**. When a task requires another language (e.g., frontend, ML, or native bindings), favor languages and ecosystems with strong Rust interoperability (TypeScript/WASM, Python + PyO3, C/C++ FFI, or minimal POSIX shell scripts) over unrelated stacks.
- **Style & Formatting:** Follow `rustfmt` and `clippy` (`-D warnings`)—and the configured formatter/linter for any companion language. Do not add `#[allow(...)]` or disable lint rules inline unless strictly justified with a comment.
- **Types & Contracts:** Make invalid states unrepresentable using Rust's type system (newtypes, enums, exhaustive matching, `Result`/`Option`, and boundary validation via `serde`). Avoid `unsafe` unless strictly necessary and documented with a `// SAFETY:` invariant comment.
- **Error Handling:** Fail fast with actionable, contextual errors (`Result`, `thiserror` for libraries, `anyhow` for binaries). Avoid `.unwrap()` and `.expect()` in production paths, and never silently swallow errors.
- **Documentation & Comments:** Preserve unrelated existing comments and docstrings. Comment *why* a non-obvious decision or invariant exists, not *what* the code obviously does.
- **Dependencies:** Prefer `std` and existing workspace crates. Ask before adding new crates or upgrading major versions in `Cargo.toml`.
- **Generated Files:** Do not hand-edit generated files (`<e.g., target/, generated protobuf/WASM/FFI bindings>`); update their source and regenerate instead.

## 5. Testing & Verification

- **Where tests live:** Co-located `#[cfg(test)] mod tests` for unit tests, `tests/` for integration tests, and doc-tests for public APIs (plus companion language test suites if present).
- **What to test (*Test* & *Break*):**
  - Bug fixes must include a regression test that fails before the fix and passes after.
  - New features and behavior changes must cover both expected behavior and adversarial edge cases (boundary inputs, invalid data, error paths, and failure recovery).
- **Test quality:** Test observable behavior rather than private implementation details. Keep tests deterministic—no reliance on wall-clock time, live external networks, or shared mutable state.
- **Integrity:** Never delete, skip, weaken assertions, or mock away the behavior under test solely to make a run pass.

## 6. Git & Pull Request Guidelines

- **Branch naming:** `<e.g., feat/<short-slug>, fix/<short-slug>, chore/<short-slug>>`
- **Commit messages:** `<e.g., Conventional Commits — feat(scope): concise summary>`
- **PR hygiene:** Keep PRs small and single-purpose. Fill out `.github/PULL_REQUEST_TEMPLATE.md` honestly—covering *what* changed, *why*, edge cases probed, and *how* it was verified (including any checks not run).
- **History safety:** Never force-push, amend published commits, or reset/discard uncommitted user changes without explicit approval.

## 7. Boundaries & Safety Guardrails

### Always Do
- Lead with curiosity: read relevant files, trace root causes, and actively try to break your own changes before declaring work done.
- Run linting, typechecking, and tests after making changes, and report results with integrity—including any checks that failed or could not be run.
- Keep secrets, API keys, and tokens out of code, logs, fixtures, and git history.
- Follow existing conventions and patterns in the surrounding module.

### Ask First
- Adding, removing, or upgrading dependencies or changing lockfiles.
- Modifying database schemas, migrations, public APIs, auth/security flows, or CI/CD pipelines.
- Deleting files, removing features, or making large cross-cutting refactors.
- Running commands with external side effects (deployments, publishing packages, mutating remote resources).

### Never Do
- Commit `.env` files, credentials, private keys, or customer PII.
- Bypass git hooks (`--no-verify`), linters, or security/access checks.
- Run destructive commands against shared or production environments.
- Fabricate command outputs, test results, file paths, or citations, or hide known regressions.

## 8. Domain Invariants & Known Gotchas

<!-- Whenever a review catches a repeat mistake or non-obvious trap, add a crisp one-line rule here (or encode it in a linter). -->
- `<e.g., All timestamps are stored and serialized in UTC ISO-8601 format.>`
- `<e.g., Feature flags must default to false and be safe when the flag service is unreachable.>`
- `<e.g., Local integration tests require Docker / a running Postgres instance via "docker compose up -d".>`

## 9. Additional Context & Scoped Rules

- Architecture overview: [`docs/architecture.md`](docs/architecture.md)
- Architecture Decision Records: [`docs/adr/README.md`](docs/adr/README.md)
- Debugging & triage playbook: [`docs/playbooks/bug-triage.md`](docs/playbooks/bug-triage.md)
- Reusable agent skills: [`.agents/skills/feature-delivery/SKILL.md`](.agents/skills/feature-delivery/SKILL.md)
- Subdirectory overrides: copy [`examples/scoped-AGENTS.md`](examples/scoped-AGENTS.md) into `<package/AGENTS.md>` as needed
