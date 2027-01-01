import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';

test('only the intended platform consumes an import once, without echoing credentials or private links', () => {
  const logs: unknown[][] = [];
  const log = (...args: unknown[]) => logs.push(args);
  const { exports: api } = loadHookModule(new URL('./externalProviderImport.ts', import.meta.url), {
    '../types/platform': { PLATFORM_PAGE_MAP: { codex: 'codex' } },
  }, { console: { log, info: log, warn: log, error: log, debug: log } });
  const marker = 'demo-private-marker';
  const request = api.normalizeExternalProviderImportPayload({
    providerId: 'codex',
    token: marker,
    rawUrl: 'example://import?token=' + marker,
    importUrl: 'https://example.invalid/' + marker,
    apiBaseUrl: 'https://example.invalid/base/' + marker,
  });
  assert.equal(request.token, marker);
  api.queueExternalProviderImport(request);
  assert.equal(api.consumeQueuedExternalProviderImportForPlatform('kiro'), null);
  assert.equal(api.consumeQueuedExternalProviderImportForPlatform('codex'), request);
  assert.equal(api.consumeQueuedExternalProviderImportForPlatform('codex'), null);
  assert.ok(!JSON.stringify(logs).includes(marker));
});
