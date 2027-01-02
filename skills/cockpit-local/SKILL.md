---
name: cockpit-local
description: Inspect Cockpit Tools accounts, remaining quota, tags, and reset times. Switch or launch a client with a saved account, start and inspect Codex benchmark and model fingerprint tests, update Codex account tags and group membership, change a provider's account inside T3 Code, or manage local Codex API Service membership.
---

# Cockpit Tools

Use the connected `cockpit-tools` MCP server when available. Otherwise run the equivalent `cockpit-cli` command with `--json`. Use the installed executable path from Cockpit settings if it is off PATH. The Cockpit desktop app and CLI must use the same OS user and data profile. After setup or when diagnosing a connection, use `check_connection` (`cockpit-cli doctor --json`). `list_platforms` lists local target IDs and can succeed without a desktop connection.

## Accounts and quota

1. Resolve the target with `list_platforms` (`cockpit-cli account platforms --json`) and find accounts with `list_accounts` (`cockpit-cli account list <platform> --json`). Use the platform's exact returned ID and its saved account ID.
2. Read saved quota with `get_account_quota` (`cockpit-cli account quota <platform> <id> --json`). To fetch live data when requested, use `refresh_account_quota` (add `--refresh`). Report `stale`, `failed`, and `unavailable` separately. Compare like windows and units. For Codex, use `windowMinutes` when present and report known reset times and remaining reset credits.
3. For CodeBuddy CN expiring credits, use `remainingCredits`, `expiringCredits`, `expiringWithinHours`, and `nextExpiryAtMs` in `quota.data`. Respect `unlimited` and `expiryComplete`. `nextExpiryAtMs` is milliseconds since the Unix epoch.

## Codex account tests (Pelican tests)

1. Resolve saved Codex accounts with `list_accounts` (`cockpit-cli account list codex --json`). Official-account tests accept saved Codex accounts only; API-key and web-session-only accounts are not supported as account IDs. Fingerprint tests can also use saved model-provider targets.
2. Start a benchmark test with `start_pelican_test` (`cockpit-cli pelican start <account-id>... --prompt "..." --model <model> --effort <effort> [--concurrency N] --json`). The call returns the new batch immediately. Tests run in the desktop app and consume each account's quota. A second concurrent test fails with `pelican_already_running`.
3. For a model fingerprint test set `mode: "fingerprint"` on `start_pelican_test` (`cockpit-cli pelican start [<account-id>...] --mode fingerprint [--fingerprint-image] [--fingerprint-tokenizer] [--provider-target PROVIDER_ID:API_KEY_ID:MODEL]... [--model <model>] [--effort <effort>] [--concurrency N] --json`). Use `list_pelican_provider_targets` (`cockpit-cli pelican providers --json`) to find saved provider/API-key IDs and their model catalogs; secrets are not returned. Provider-only tests need no account IDs and may omit `--model`. A fingerprint test does not use a prompt, and `--effort` may be omitted. The desktop renders prompt images for `--fingerprint-image`.
4. Inspect results with `get_active_pelican_test` (`cockpit-cli pelican active --json`), `get_pelican_test` (`cockpit-cli pelican get <batch-id> --json`), or `list_pelican_tests` (`cockpit-cli pelican history [--offset N] [--limit N] --json`). Each item includes `startedAt`, `finishedAt`, `status`, and `usage` for comparing accounts. Stop a running test with `cancel_pelican_test` (`cockpit-cli pelican cancel <batch-id> --json`).
5. Benchmark commands require a desktop app that advertises `pelican_tests_v1`. Fingerprint starts and `list_pelican_provider_targets` require `pelican_fingerprint_v1`. Older hosts return `unsupported_host_feature`.

## Codex account tags and groups

Codex entries from `list_accounts` expose a saved display `alias` separately from the provider `name`. Use `update_codex_account_alias` with `accountId` and `alias`, or `cockpit-cli account alias <account-id> "Office" --json`. An empty alias explicitly clears the label. The desktop trims labels to 48 characters.

Import Codex files with `cockpit-cli account import --file <path>... [--no-check] [--group <id-or-name>] [--tag <tag>]... [--proxy <url>] --json`. Repeat `--file` for more files. Requires `codex_account_import_v1` on the desktop app. Imports always skip online checks. On partial failure, inspect `imported`, `skipped` and `errors` before retrying. A source such as `2:1` identifies the first record in the second file. Records with a `refresh_token` and no `id_token` report `online_import_required`, even when they also carry an `access_token`. After a timeout or partial failure, check the saved account list before retrying.

1. Update tags on one or more Codex accounts with `update_codex_account_tags` (`cockpit-cli account tags <account-id>... [--add TAG]... [--remove TAG]... --json`). Pass at least one `--add` or `--remove`. Inputs are trimmed and lowercased; tags are limited to 20 characters and deduplicated. Other existing tags are preserved. The result lists the updated account IDs, emails, and final tags. `list_accounts` (`cockpit-cli account list <platform> [--tag TAG]... [--pinned] --json`) can filter by any matching tag and/or to pinned accounts; each account includes its tags and `pinned` boolean.
2. List Codex groups and their member account IDs with `list_codex_account_groups` (`cockpit-cli account groups --json`). The result includes the groups and their current revision. Empty groups may omit `accountIds`; treat that as an empty member list.
3. Change group membership with one of:
   - `add_codex_group_members` (`cockpit-cli account group add <GROUP> <account-id>... --json`)
   - `remove_codex_group_members` (`cockpit-cli account group remove <GROUP> <account-id>... --json`)
   - `move_codex_group_members` (`cockpit-cli account group move --from <GROUP> --to <GROUP> <account-id>... --json`)
   `<GROUP>` accepts a group ID or a unique group name. Add and remove preserve memberships in other groups. Move removes only selected accounts that are currently in the source group and keeps unrelated groups intact. Each result includes the updated groups and revision.
4. These operations require a desktop app that advertises `codex_account_organization_v1`. Older hosts return `unsupported_host_feature`. Group changes persist to the same store as the desktop's group manager; refresh the desktop view after changes made from the CLI.
5. Pin or unpin Codex accounts with `pin_codex_accounts` (`cockpit-cli account pin <account-id>... --json`) and `unpin_codex_accounts` (`cockpit-cli account unpin <account-id>... --json`). Pin state is persisted on the account and only affects display ordering in the Codex account overview and image-account picker; it does not change API-service routing priority. These commands and the Codex `--pinned` filter require `codex_account_pin_v1`; only pinned accounts matching the active filters appear first in the picker.

## Changes

- **Switch a client account:** use `switch_account` (`cockpit-cli account switch <platform> <id> --json`). Set `launchAfterSwitch: true` (add `--launch`) when asked to start or restart. Omit it for the client's normal switch behavior. `check_connection` reports each target's launch behavior. For an ambiguous account name, ask which account to use. Report `effect` and `warnings` and distinguish a terminal dispatch from a running app. Use `get_codex_default_status` (`cockpit-cli account codex-status --json`) to check the default Codex instance's binding and running state after a switch or disconnect.
- **API Service members:** list with `list_api_service_members` or `cockpit-cli api-service members --json`. Add with `add_api_service_members` or `cockpit-cli api-service add <codex-account-id>... --json`. Remove with `remove_api_service_members` or `cockpit-cli api-service remove <member-accountId>... --json`, using member IDs from the service list. Report the actual added or removed IDs and any skipped accounts.
- After a disconnected or timed-out change, check the resulting state before repeating it. For an explicitly requested switch whose applied state cannot be queried, report the uncertain outcome instead of claiming success.

## T3 Code provider accounts

1. For a named T3 Code instance, resolve its ID with `list_t3code_instances` (`cockpit-cli t3code instances --json`). Omit the instance ID for the default T3 Code instance. Read bindings and eligible accounts with saved quota windows using `list_t3code_providers` (`cockpit-cli t3code providers [--instance <id>] [--driver <driver>] --json`). Filter by `driver` when known. `switch_account` with platform `t3code` is for the T3 Code login itself.
2. For a request such as “switch T3 Code's default Antigravity account to one with quota,” inspect the `antigravity` provider's candidates. When the user delegates the choice, select a different eligible account with confirmed positive quota in the relevant model or quota window. For Antigravity, verify the candidate with `get_account_quota` on platform `antigravity`. Check the other eligible accounts if a candidate has missing, stale, forbidden, or exhausted quota. If necessary, refresh quota to verify the requested condition. If no candidate can be verified, report that and leave the binding alone.
3. Use `switch_t3code_provider_account` (`cockpit-cli t3code switch <driver> <account-id> [--instance <id>] [--provider <id>] --json`). Omit the provider instance ID to change the driver's default account. When the account is already bound to a parallel provider, promotion can be queued until the current reply finishes. Report an applied live switch, a saved binding, or a queued promotion from `effect`. If queued, re-read the provider bindings to verify application. Report `restartRequired` when returned.
