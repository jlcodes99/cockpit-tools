# ApiKeyFunPage test mock compatibility

## Context

The upstream `ApiKeyFunPage` now derives Gemini-capable models with
`apiKeyFunModelCatalog.filter(isApiKeyFunGeminiModel)`. The corresponding
`ApiKeyFunPage.test.ts` module mock provides `resolveApiKeyFunGrokModel` but
omits `isApiKeyFunGeminiModel`, so the test runtime calls `Array.filter` with an
undefined predicate. Both Linux and Windows CI fail in the same two deletion
and vault-recovery tests.

## Approved approach

Update only the `apikeyFunClientConfigs` mock in `ApiKeyFunPage.test.ts` to
provide `isApiKeyFunGeminiModel: () => false` alongside the existing Grok
resolver mock.

This keeps production behavior unchanged, makes the fixture match the current
module contract, and preserves the test scenario's intended model catalog
(which does not include Gemini models).

## Validation

Run the focused ApiKeyFunPage test, then run the repository TypeScript test
suite if the local dependency environment permits it. Review the diff to
ensure no production code or unrelated tests are changed.
