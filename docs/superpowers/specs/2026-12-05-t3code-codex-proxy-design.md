# T3 Code Codex managed proxy environment

Approved direction: extend Cockpit's existing T3 provider proxy projection, not T3 or the system proxy. Tracks https://github.com/jlcodes99/cockpit-tools/issues/3492 .

## Intent

A ChatGPT-authenticated `codex app-server` still needs ChatGPT workspace routing discovery during `account/read`, even when model traffic uses Cockpit API Service. T3-spawned Codex must receive the same managed local proxy ingress as Cockpit's Codex client.

## Approaches

- **Chosen:** reuse T3's encrypted original-environment snapshots, write reservations, atomic settings/metadata writes and live provider control. This preserves user settings and gives reversible ownership.
- An independent settings writer would duplicate concurrency and recovery logic and risk replacing user configuration.
- Changing T3 or globally setting a system proxy would work around, rather than repair, the missing Cockpit synchronization.

## Design

- Resolve the effective account/client proxy through `codex_instance::resolve_egress_proxy_for_bind_account`. API Service keeps its synthetic client route; never substitute the backing OAuth account's upstream port.
- For a managed nonzero port, export a credential-free `http://127.0.0.1:<port>` in six uppercase/lowercase proxy variables. Use the existing canonical loopback `NO_PROXY`/`no_proxy` pairs for API Service and local MCP.
- The stable ingress supports SOCKS5 and HTTP CONNECT, sufficient for ChatGPT HTTPS. This change does not add ordinary HTTP forwarding or alter Desktop proxy formatting.
- Inherit, Direct and ClientDefaults do not export Cockpit's system/process environment. Restore only an existing Cockpit-owned projection.
- Preserve Codex entry/config/custom environment fields. Use existing on-disk home/account detection for implicit default and explicitly configured instances; do not guess an API-key identity that existing detection cannot identify. Explicitly unlinked providers are never readopted automatically.
- Use the same write-ahead snapshot/recovery mechanism for Codex binding, live switching, offline persistence and unlinking as Antigravity. Changed offline Codex environments also carry the existing generation marker; unchanged environments do not trigger provider reloads.
- Schedule coalesced asynchronous reconciliation after proxy restoration and successful account/client/unified proxy or API Service changes, and from the existing T3 integration sync action. Reconcile before T3 launch as well. Never await full reconciliation from a Codex token/gateway lock or hook the scheduler into its own resolver.
- Read the account store strictly before destructive reconciliation. If a previously known account is still present but the T3 home cannot be resolved, fail closed rather than reverting the provider to inherited/direct routing.

## Non-goals

No new UI, translations, authentication discovery rules, T3 patch, proxy protocol changes or changes to users' real account files for testing. Do not claim real ChatGPT or Windows acceptance without executing it.

## Implementation / verification plan

1. Share existing provider projection and binding recovery with Codex.
2. Add Codex account-aware reconciliation and coalescing scheduler; wire lifecycle notifications.
3. Test first injection, changed ports, idempotency, config/env preservation, reversible cleanup, manual edits, loopback bypass, implicit/multi-instance account selection, explicit unlink, corrupt metadata and fail-closed account resolution using pure projection and temporary directories.
4. Run locked Rust library checks and focused tests, inspect the final diff and independently review concurrency/ownership behavior.
5. Submit a focused PR with `Closes #3492`, exact verification results and outstanding manual integration steps.
