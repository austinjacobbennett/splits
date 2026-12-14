# Playbook: Bug Triage & Root-Cause Fix

Use this playbook to diagnose and fix bugs using **Try → Test → Break → Fix** with **Curiosity & Integrity**.

## 1. Try — Reproduce & Trace the Root Cause

1. **Gather exact evidence first:** Collect the error message, stack trace, inputs, environment, and recent changes (`git log -n 10 --oneline`).
2. **Write a failing reproduction test before editing production code.** Confirm it fails for the exact reported reason.
3. **Trace upstream:** Follow data and state transitions to the *root cause* rather than silencing the symptom at the call site. Check [`docs/adr/`](../adr/README.md) to verify whether the existing behavior was intentional.
4. **Implement the minimal root-cause fix.**

## 2. Test — Confirm the Fix & Baseline

1. Re-run the reproduction test and confirm it now passes.
2. Run neighboring unit/integration tests, typecheck, and linter.
3. Record exact commands and outputs—never infer a pass.

## 3. Break — Hunt for Sibling Bugs & Edge Cases

Put curiosity to work adversarially:
- **Boundary inputs:** empty/null values, zero/negative numbers, max lengths, Unicode, malformed payloads.
- **State & timing:** retries, duplicate calls, out-of-order events, concurrent access, partial failures.
- **Sibling call sites:** Search the codebase (`rg`) for the same pattern or helper—does the same bug exist elsewhere?
- Add tests for every edge case or sibling failure mode uncovered.

## 4. Fix — Harden, Verify & Prevent Recurrence

1. Address every gap uncovered in *Break*.
2. Run the full verification suite (`just check`).
3. **Close the loop:** If the bug came from a non-obvious trap or missing invariant, add a one-line note to `AGENTS.md` (Section 8) or encode it as a lint/type rule so it cannot recur.
