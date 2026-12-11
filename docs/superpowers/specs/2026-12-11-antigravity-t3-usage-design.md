# T3 multi-account Antigravity token usage

Design for #3601.

## Merge ordering

Root scanners keep their original cached response evidence until all roots have selected the best copy for each conversation ID. Only then does a single ancestry/age-ordered pass assign response message IDs and rebuild rollups, children and indexes. Per-root deduplication followed by incremental replacement is unsafe: a response can first be owned by an older fork, removed from a replacement main conversation, and then lost when that fork is replaced too. Same-conversation copies are selected, not unioned; responses without message IDs retain the existing best-copy fallback and are not guessed to be identical from token counts.

The global pass also checks repeated IDs within a conversation and coalesces canonical model/minute/provider groups before subtracting duplicates, so raw model aliases cannot cause an incorrect saturated subtraction.

## Intent

Antigravity's token dashboard should include local T3-managed Antigravity conversations without requiring the user to select one account directory at a time. T3 keeps these SQLite databases under `<state>/providers/antigravity/<profile>/antigravity-acp`; the existing default/companion scanner does not discover them.

## Approaches

- **Selected: discover known T3 profile roots automatically.** Reuse the existing read-only scanner, companion merge, message-ID deduplication and detail-source routing. No new configuration is required.
- Manual multi-folder UI: rejected for this change because it adds ongoing path maintenance and unrelated UI/configuration complexity.
- Copying or symlinking T3 data into the official directory: rejected because source data must remain untouched and account roots must retain independent caches.

## Scope and invariants

- In default mode, discover provider directories in the default T3 state root (respecting `T3CODE_HOME`) and registered T3 instance state roots, using existing path helpers. Enumerate only the known provider/profile level; do not recursively inspect arbitrary directories or read credentials.
- Canonicalize and sort roots deterministically, skipping aliases already scanned as the primary/CLI root. Each root has its own scanner/cache. Reconcile the root set on refresh and evict removed roots from in-memory state.
- Merge T3 data as CLI usage. Keep one conversation copy, preferring a strictly more complete usage-bearing copy, and deduplicate response message IDs across roots. Keep on-demand detail routing pointed at the selected copy's source.
- Aggregate source availability and scan diagnostics even when the official default directory is absent. A missing/broken root must not prevent healthy roots from contributing usage.
- An explicit custom data directory remains single-root and does not auto-import T3 roots.
- No account/proxy/CLI configuration changes, credential reads, source writes, migrations, application replacement, or new account attribution UI.

## Validation / implementation plan

1. Add bounded T3-root discovery and independent scanner lifecycle, reusing existing T3 path resolution.
2. Add fixtures for multiple profiles/state roots, missing default data, custom-directory isolation, new/removed roots and path aliases.
3. Test identical conversation IDs, a more complete duplicate, cross-conversation duplicate message IDs, detail source selection and warm-cache results.
4. Run relevant Rust tests (document any build limitations), formatting and `git diff --check`; review the entire patch for unrelated changes and private data.
5. Create an upstream Issue with sanitized reproduction, push only this feature branch to the user's fork, and create a PR linking the Issue and reporting the exact validation results.
