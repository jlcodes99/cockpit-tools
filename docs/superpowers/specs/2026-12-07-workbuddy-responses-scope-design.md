# Keep WorkBuddy and official authorization checks separate

The Native Responses host checks the selected WorkBuddy tenant digest as if it were an official ChatGPT authorization digest, rejecting legitimate requests before ACP dispatch. This fix is for the false `409`, not for model discovery or other upstream inference failures.

Options: give `Route` separate fingerprint fields, which requires updating shared recovery paths and fixture constructors, or limit the official comparison to routes that actually use official authorization. Use the latter for this focused fix. Preserve both direct ChatGPT plan and official-to-local fallback checks, and leave the WorkBuddy adapter's current-account and selected-tenant checks intact.

Test request preparation with a scoped WorkBuddy route and stale official fingerprints for both official cases. Run targeted Rust tests without a listener or desktop packaging.
