# Account proxy picker: simple default with advanced policies

## Approved direction

The user asked for the proxy-selection UX improvement as a separate PR after the T3 Antigravity fix (#3410), following the proposed default “group + node” layout with internal policies in advanced settings. This PR is independent of #3410 and changes no backend or live account configuration.

## Approach

- Keep the shared Codex/Antigravity picker rather than introduce a divergent Antigravity-specific editor.
- Default to the group row and one node/member row. When the current selection follows nested manual groups, promote the last manual selector on that explicit path to the node row. Preserve every selector and its saved value; other manual selectors move into a native, keyboard-operable advanced disclosure.
- Keep the existing fixed-node, automatic-group, child-policy, blocking-rule, latency, and save behavior. Opening/closing the disclosure must not choose an exit, reset selections, probe the network, or save anything.
- Automatically expose advanced controls when an advanced selection is missing or invalid, so simplification never hides a required correction. For native profiles, derive display values using the existing pure submission-default projection; an inherited valid empty draft remains simple without writing defaults back into its props or saved binding.
- Preserve existing unavailable/removed-resource warnings and fail-closed restrictions. Do not infer an automatic group's active leaf.
- Reuse the existing theme, controls, focus styles, and spacing. The advanced area is visually subordinate, not a new settings panel competing with the primary selection.

## Alternatives rejected

- Hiding selectors by the literal names GLOBAL/PROXY is brittle: names are subscription-defined and may be required by the selected route.
- Flattening every policy into a fixed node changes semantics for automatic/fallback groups and existing bindings.
- Changing only Antigravity would leave the same full-profile problem in Codex and create two inconsistent pickers.

## Implementation plan

1. Add a pure current-path selector helper and regression fixtures for full profiles, nested groups, nodes, policies, and cycles.
2. Present the primary selector as the node row; place all remaining selectors in an accessible advanced disclosure with translated copy and themed styling.
3. Verify render/interaction behavior using the existing React hook harness and SSR tests. Cover no mutation/probe on opening and preserve current binding identities; run related frontend tests, typecheck, and production build.
4. Review final diff and synthetic-data visual/accessibility behavior, then submit a separate PR against main. No native deployment, account changes, or application restarts are part of this PR.
