# WorkBuddy ACP coding access from API Service

## Goal and baseline

The user requested full coding support through Cockpit and a PR. Investigation against upstream v1.5.10 (`14896277a`) established that the complete Native DelegateTool runtime is already shipped: fixed-source keys, native tool calls, tool-result continuation, session ownership, cancellation and profile revocation. The older local provider-gateway branch did not contain it. Reintroducing the old feature commits would duplicate or regress the shipped implementation.

Two distinct routes exist:

- `workbuddy-acp://native`: legacy stateless text account route, selected through the shared API key/account pool.
- `workbuddy-delegate://native`: complete coding bridge, selected by an explicitly configured dedicated key and exact public model (`workbuddy/<model>`), with a fixed reasoning effort.

The reported requests used `hy4flash-free` through the shared route; the configured native key instead selects `workbuddy/deepseek-v4.1-flash`. Silently promoting a shared key request would change its account and authorization scope, so the routes remain explicit.

## Implementation

1. Expose the existing Native DelegateTool setup and profile management dialog directly in API Service > Client Keys, in addition to its existing WorkBuddy page entry.
2. Fetch the authoritative WorkBuddy account list only when the entry is opened. Display errors, block repeated concurrent opens, and ignore completion after unmount. An empty list still opens profile management so deleted sources do not prevent revocation.
3. Reuse the existing setup dialog and backend without copying credentials or changing keys automatically.
4. Make legacy text-only rejection identify the full coding setup path and required dedicated key/model/effort.
5. Document the exact-key/model usage and the difference between shared text access and fixed-source coding access.

## Validation

- Behavioral UI tests for opening/closing, deferred loading, errors/retry, disabled state, double clicks, unmount, and empty-source profile management.
- Frontend typecheck and build.
- Rust compilation where environment dependencies allow; report limitations precisely.
- Real installed v1.5.10 verification: dedicated key + `workbuddy/deepseek-v4.1-flash` returned `OK`; a second fresh conversation produced a function call, accepted a random tool result through `previous_response_id`, and returned that random value. No local command or file tool was executed by this probe, and no credential or prompt payload is committed.

## Scope boundary

This PR exposes and verifies existing full ACP coding support. It does not add a second ACP implementation, broaden the shared key's permissions, or automatically migrate legacy clients. Windows and UI interaction in an installed patched app remain separate acceptance checks.
