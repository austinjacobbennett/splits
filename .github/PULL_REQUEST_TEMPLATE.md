## Summary

<!-- What changed and why? Link related issues or ADRs. -->
- **What:**
- **Why:**
- **Related:** `<#issue / ADR / link>`

## Try → Test → Break → Fix

- **Try (Approach & Trade-offs):** <!-- Brief summary of the chosen design and any alternatives considered. -->
- **Test (Baseline & Happy Path):** <!-- Exact commands run and observed results. -->
- **Break (Edge Cases & Failure Modes Probed):** <!-- What adversarial inputs, boundaries, or failure paths did you test? -->
- **Fix (Hardening Done):** <!-- Root causes fixed as a result of breaking/probing the change. -->

## Verification Integrity

- [ ] Ran targeted tests for modified behavior
- [ ] Ran full verification suite (`just check` / lint, typecheck, test)
- [ ] Added regression or edge-case tests for new/fixed behavior
- [ ] Confirmed no secrets, `.env` files, or leftover debug code are included
- [ ] Explicitly noted below any checks that were **not** run and why

### Checks Not Run / Known Limitations
<!-- Write "None" if all checks ran and passed, or explain clearly what could not be verified. -->
- None
