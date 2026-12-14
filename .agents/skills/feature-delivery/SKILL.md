---
name: feature-delivery
description: End-to-end checklist for delivering a new feature or behavior change using Curiosity, Integrity, and the Try -> Test -> Break -> Fix workflow.
---

# Skill: Feature Delivery

Use this skill when implementing a non-trivial feature, API endpoint, or behavior change.

## Stage 1 — Try (Explore, Plan, Build)

1. **Inspect before editing:** Read adjacent modules, shared types/contracts, existing tests, and relevant ADRs in `docs/adr/`.
2. **Clarify ambiguities early:** If requirements conflict, affect public contracts, or require destructive migrations, stop and ask before coding.
3. **State a short plan:** List the files to change, data/contract impact, and trade-offs.
4. **Build minimally:** Implement the smallest clean vertical slice needed to validate the design without unrelated refactors.

## Stage 2 — Test (Verify Happy Path & Baseline)

1. Write unit/integration tests covering expected behavior.
2. Run targeted tests (`just test-one <path>`), typecheck (`just typecheck`), and lint (`just lint`).
3. Confirm existing tests still pass without modifying or weakening existing assertions.

## Stage 3 — Break (Adversarial Stress-Testing)

Actively try to break your implementation across:
- **Inputs:** empty, missing, malformed, oversized, duplicate, and boundary values.
- **Failures:** downstream errors, timeouts, invalid state transitions, and permission/auth failures.
- **Side effects:** backward compatibility, serialization/schema changes, and adjacent callers.

Add automated tests for every weakness or missing guard you uncover.

## Stage 4 — Fix (Harden & Ship with Integrity)

1. Fix root causes for every issue surfaced in *Break*.
2. Run full verification (`just check`) and review `git diff` for leftover debug code, unintended formatting churn, or leaked secrets.
3. Summarize the change honestly using `.github/PULL_REQUEST_TEMPLATE.md`—including exact commands run, edge cases probed, and anything that could not be verified.
