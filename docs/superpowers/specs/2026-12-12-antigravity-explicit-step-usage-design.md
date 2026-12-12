# Antigravity explicit usage on non-planner steps

## Intent and approved approach

Fix missing exact Antigravity usage carried by non-planner SQLite steps. Keep this independent of the T3 multi-root discovery PR (#3602): base on current upstream main and change the shared Antigravity scanner, not account discovery or provider configuration.

The approved minimal design keeps the existing planner (`step_type=15`) behavior and fallbacks. For all other step types, accept only explicit, nonzero usage in that step's own metadata. Dashboard rollups and on-demand conversation details must use the same eligibility rule. Invalidate old caches so unchanged source databases are re-read.

## Approaches

- Selected: inspect metadata for every step, admit non-planner rows only with their own nonzero usage, and retain existing planner-only fallback/estimation. This fixes the demonstrated data gap without estimating ordinary user/tool events.
- Rejected: merely remove the SQL filter. That would let user/tool events enter generation metadata fallback and payload estimation, including generation usage mapped to multiple step indices.
- Deferred: rewrite the complete parser, retry identity system, or response ownership algorithm. Those changes are not needed for this independently demonstrated omission.

## Invariants

- A non-planner step must have its own parsed usage with `total_tokens > 0`; no inherited generation usage, RPC/transcript fallback, or payload estimates on non-planner rows.
- Existing planner generation/RPC/transcript/payload fallback, duplicate-response ownership, no-ID fallback and pricing semantics are unchanged.
- Preserve metadata-only eager reads; load large payloads only on the existing lazy fallback path.
- Both aggregation and detail retain original step indices, status and individual Token components. Thinking remains a component of the existing exact total calculation, not an extra sum over combined output.
- Cache schema and filename advance to v5. v4 becomes a legacy cache and is removed only after successful atomic publication of v5, consistent with the existing cache retention protocol.
- No account configuration, CLI executable, provider enablement, credentials, installed application, or user source database changes.
- Public issues/tests use synthetic IDs and token amounts only. No private paths, profile hashes, conversation titles/content, emails or raw databases are published.

## Implementation plan

1. Carry step type through metadata-only row decoding and discard invalid non-planner rows early.
2. Gate fallback paths to planner rows in both compact rollup and detailed-turn extraction.
3. Advance disk cache schema/name; preserve legacy files on failure.
4. Add synthetic SQLite/protobuf regressions for mixed/only-non-planner exact usage, zero/model-only/absent usage, gen mappings to many steps, duplicate/no-ID responses, component totals, planner fallback, warm/disk/rebuild scans and legacy cache migration/failure.
5. Run the full Antigravity usage module tests, targeted formatting and diff checks. Independently compare a read-only scan of local real usage against the earlier same-window audit without publishing raw data.
6. Review the final patch independently, create a dedicated Cockpit issue, commit only scoped files, push a separate fork branch and submit a standalone PR against upstream main. Disclose validation platform and untested GUI/Windows paths.

## T3 discussion (separate scope)

Only discuss a statistics scope independent of provider runtime enablement with T3 maintainers. Do not implement T3 changes or file a T3 PR. Reuse an existing equivalent upstream issue if one already exists and add sanitized evidence instead of duplicating it. Preserve explicit usage-access denial as a privacy boundary in any proposed behavior.
