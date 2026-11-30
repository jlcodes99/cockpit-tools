# T3 Code default Codex gateway quota fix

Approved by the user on 2026-11-30: implement the minimal source fix, add regression coverage, and open an upstream PR.

## Intent and scope

A Codex provider can inherit the default Codex home and already be recognized as Cockpit API Service. Quota collection currently requires an explicit `homePath` or `shadowHomePath`, so the UI falls back to its native OAuth snapshot and unknown quota. Make binding detection, runtime gateway matching, and quota collection resolve the same effective Codex home.

## Approaches

- **Selected: shared effective-home resolver.** Preserve `homePath` > `shadowHomePath` > `codex_account::get_codex_home()` precedence, trim empty values, expand explicit `~/` paths, and reuse it in the three Codex-only read paths. Reusing the existing default resolver preserves CODEX_HOME and managed-instance protections.
- Populate workspace `homePath` with the fallback: rejected because it would turn an inherited path into apparently explicit configuration in the workspace API.
- Force the frontend to use bound quota: rejected because it would bypass active-source verification and could display another account's quota.

## Constraints and non-goals

Do not write user settings, alter credential files, replace the installed app, change workspace serialization, or relax environment/instance/endpoint checks. Explicit isolated paths must remain authoritative even when they do not exist; never fall back after a read failure. Preserve existing default-home inheritance for Codex instances without a configured path. Non-Codex and non-API-Service providers must not obtain a gateway target.

## Validation and implementation plan

1. Add one shared effective-home resolver and wire binding detection and runtime cache matching to it.
2. Use it for Codex API Service gateway targets without changing frontend source checks.
3. Add Rust regression tests for implicit/default home, explicit home/shadow precedence, whitespace, tilde expansion, and provider isolation. Keep environment overrides locked and restored.
4. Run targeted Rust regressions and the complete T3 Code JavaScript selection suite; inspect formatting and the final diff, then obtain an independent review.
5. Commit only the scoped fix, tests, and this design; push a dedicated fork branch and create a PR against `jlcodes99/cockpit-tools:main` with test results and limitations.
