# Repair Codex regression-test harness helper dependencies

User-approved scope (2026-11-30): create a separate upstream PR fixing the 13 already-reproduced frontend CI failures. Do not include the T3 Code quota fix from PR #3391 or change production behavior.

## Selected approach

Repair the existing AST/VM test harnesses so they supply the helpers the production callbacks actually use. Retain all behavioral assertions and use production helper code where it is under test. Do not skip tests, weaken assertions, suppress ReferenceErrors, or add fallback globals to production code.

- Launch-progress reducer: extract and evaluate the production `isDesktopResumeWarning` function with the reducer. Add coverage showing real desktop-resume warning states remain warnings while successful/pending states do not.
- Provider deletion: inject the current `findCodexModelProviderAccountIds` dependency rather than the retired account-selection helper, preserving deletion-cascade, cancellation, locking, and storage-error assertions. Reflect the actual async dependency contract if needed.
- API Service toggling: provide an observable `resetTestChat` harness callback and assert it runs only on the API Service page's disable path, not on enable or the accounts-controller path.

Refactoring production helpers into new shared modules or mounting full React pages would increase scope without fixing these test-only dependency mismatches, so neither is selected.

## Plan and validation

1. Branch from the current official main into an independent worktree; reuse existing dependencies without changing package manifests or lockfiles.
2. Confirm the three-file baseline still fails with the known 13 ReferenceErrors; repair only the three test harnesses and add focused behavioral assertions.
3. Run the targeted files, the full frontend regression suite, and TypeScript checking. Classify any additional baseline failures with evidence rather than changing unrelated code.
4. Review the complete diff independently and confirm there are no production, dependency, workflow, or PR #3391 changes.
5. Commit and push one dedicated branch; open a separate PR against official main and record exact validation results.
