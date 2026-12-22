---
name: cockpit-local
description: Inspect Cockpit Tools accounts, remaining quota, and reset times. Switch or launch a client with a saved account, start and inspect Codex account tests, change a provider's account inside T3 Code, or manage local Codex API Service membership.
---

# Cockpit Tools

Use the connected `cockpit-tools` MCP server when available. Otherwise run the equivalent `cockpit-cli` command with `--json`. Use the installed executable path from Cockpit settings if it is off PATH. The Cockpit desktop app and CLI must use the same OS user and data profile. After setup or when diagnosing a connection, use `check_connection` (`cockpit-cli doctor --json`). `list_platforms` lists local target IDs and can succeed without a desktop connection.

## Accounts and quota

1. Resolve the target with `list_platforms` (`cockpit-cli account platforms --json`) and find accounts with `list_accounts` (`cockpit-cli account list <platform> --json`). Use the platform's exact returned ID and its saved account ID.
2. Read saved quota with `get_account_quota` (`cockpit-cli account quota <platform> <id> --json`). To fetch live data when requested, use `refresh_account_quota` (add `--refresh`). Report `stale`, `failed`, and `unavailable` separately. Compare like windows and units. For Codex, use `windowMinutes` when present and report known reset times and remaining reset credits.
3. For CodeBuddy CN expiring credits, use `remainingCredits`, `expiringCredits`, `expiringWithinHours`, and `nextExpiryAtMs` in `quota.data`. Respect `unlimited` and `expiryComplete`. `nextExpiryAtMs` is milliseconds since the Unix epoch.

## Codex account tests (Pelican tests)

1. Resolve saved Codex accounts with `list_accounts` (`cockpit-cli account list codex --json`). These tests accept saved Codex accounts only; API-key and web-session-only accounts are not supported.
2. Start a test with `start_pelican_test` (`cockpit-cli pelican start <account-id>... --prompt "..." --model <model> --effort <effort> [--concurrency N] --json`). The call returns the new batch immediately. Tests run in the desktop app and consume each account's quota. A second concurrent test fails with `pelican_already_running`.
3. Inspect results with `get_active_pelican_test` (`cockpit-cli pelican active --json`), `get_pelican_test` (`cockpit-cli pelican get <batch-id> --json`), or `list_pelican_tests` (`cockpit-cli pelican history [--offset N] [--limit N] --json`). Each item includes `startedAt`, `finishedAt`, `status`, and `usage` for comparing accounts. Stop a running test with `cancel_pelican_test` (`cockpit-cli pelican cancel <batch-id> --json`).
4. These commands require a desktop app that advertises the `pelican_tests_v1` automation feature. Older hosts return `unsupported_host_feature`.

## Changes

- **Switch a client account:** use `switch_account` (`cockpit-cli account switch <platform> <id> --json`). Set `launchAfterSwitch: true` (add `--launch`) when asked to start or restart. Omit it for the client's normal switch behavior. `check_connection` reports each target's launch behavior. For an ambiguous account name, ask which account to use. Report `effect` and `warnings` and distinguish a terminal dispatch from a running app. Use `get_codex_default_status` (`cockpit-cli account codex-status --json`) to check the default Codex instance's binding and running state after a switch or disconnect.
- **API Service members:** list with `list_api_service_members` or `cockpit-cli api-service members --json`. Add with `add_api_service_members` or `cockpit-cli api-service add <codex-account-id>... --json`. Remove with `remove_api_service_members` or `cockpit-cli api-service remove <member-accountId>... --json`, using member IDs from the service list. Report the actual added or removed IDs and any skipped accounts.
- After a disconnected or timed-out change, check the resulting state before repeating it. For an explicitly requested switch whose applied state cannot be queried, report the uncertain outcome instead of claiming success.

## T3 Code provider accounts

1. For a named T3 Code instance, resolve its ID with `list_t3code_instances` (`cockpit-cli t3code instances --json`). Omit the instance ID for the default T3 Code instance. Read bindings and eligible accounts with saved quota windows using `list_t3code_providers` (`cockpit-cli t3code providers [--instance <id>] [--driver <driver>] --json`). Filter by `driver` when known. `switch_account` with platform `t3code` is for the T3 Code login itself.
2. For a request such as “switch T3 Code's default Antigravity account to one with quota,” inspect the `antigravity` provider's candidates. When the user delegates the choice, select a different eligible account with confirmed positive quota in the relevant model or quota window. For Antigravity, verify the candidate with `get_account_quota` on platform `antigravity`. Check the other eligible accounts if a candidate has missing, stale, forbidden, or exhausted quota. If necessary, refresh quota to verify the requested condition. If no candidate can be verified, report that and leave the binding alone.
3. Use `switch_t3code_provider_account` (`cockpit-cli t3code switch <driver> <account-id> [--instance <id>] [--provider <id>] --json`). Omit the provider instance ID to change the driver's default account. When the account is already bound to a parallel provider, promotion can be queued until the current reply finishes. Report an applied live switch, a saved binding, or a queued promotion from `effect`. If queued, re-read the provider bindings to verify application. Report `restartRequired` when returned.
