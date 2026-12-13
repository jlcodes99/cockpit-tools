import assert from 'node:assert/strict';
import test from 'node:test';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { deferred } from '../../tests/helpers/reactHookHarness';
import type { ClaudeAccount } from '../types/claude';
import {
  getClaudeApiKeyUsageState,
  readClaudeApiKeyUsageCache,
  requestClaudeApiKeyUsage,
  setClaudeApiKeyUsageStateForAccount,
  writeClaudeApiKeyUsageCache,
} from './claudeApiKeyUsage';

test('editing a Gateway cannot carry the previous key or endpoint balance into the replacement', (t) => {
  const original = { id: 'gateway', api_base_url: 'https://example.invalid/v1', api_key: 'fixture-secret' } as ClaudeAccount;
  const oldUsage = { loading: false, summary: { balance: 87, modelStatsCount: 1, latencyMs: 50 }, updatedAt: 1 };
  const legacy = { gateway: oldUsage, 'api_key:old:old': oldUsage };
  let stored = JSON.stringify(legacy);
  Object.defineProperty(globalThis, 'localStorage', {
    configurable: true, value: { getItem: () => stored, setItem: (_: string, value: string) => { stored = value; } },
  });
  t.after(() => { Reflect.deleteProperty(globalThis, 'localStorage'); });
  let cache = readClaudeApiKeyUsageCache();
  assert.equal(getClaudeApiKeyUsageState(cache, original), undefined);
  cache = setClaudeApiKeyUsageStateForAccount(cache, original, oldUsage);
  for (const edited of [
    { ...original, api_key: 'different' },
    { ...original, api_base_url: 'https://another.invalid/v1' },
    { ...original, api_base_url: 'https://example.invalid/v1?tenant=two' },
  ]) {
    assert.equal(getClaudeApiKeyUsageState(cache, edited), undefined);
    const failed = { loading: false, error: 'HTTP 503', updatedAt: 2 };
    cache = setClaudeApiKeyUsageStateForAccount(cache, edited, failed);
    cache = setClaudeApiKeyUsageStateForAccount(cache, original, { ...oldUsage, updatedAt: 3 });
    assert.equal(getClaudeApiKeyUsageState(cache, edited)?.summary, undefined);
    assert.equal(getClaudeApiKeyUsageState(cache, { ...edited, id: 'other' })?.error, 'HTTP 503');
  }
  writeClaudeApiKeyUsageCache(cache);
  assert.doesNotMatch(stored, /fixture-secret|different|gateway|api_key:old/);
  const restored = readClaudeApiKeyUsageCache();
  assert.equal(getClaudeApiKeyUsageState(restored, { ...original, api_key: undefined }), undefined);
  const same = { ...original, id: 'copy', api_base_url: 'https://EXAMPLE.invalid/v1/' };
  assert.equal(getClaudeApiKeyUsageState(restored, same)?.summary?.balance, 87);
});

test('Claude shares concurrent usage reads, permits retry after failure and retains the successful refresh interval', async (t) => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: {} });
  t.after(() => { clearMocks(); Reflect.deleteProperty(globalThis, 'window'); });
  const account = { id: 'a', api_base_url: 'https://example.invalid/v1', api_key: 'fixture' } as ClaudeAccount;
  const pending = deferred<never>();
  let reads = 0;
  mockIPC((command) => {
    assert.equal(command, 'codex_query_model_provider_usage');
    return ++reads === 1 ? pending.promise : { mode: 'custom' };
  });
  const first = requestClaudeApiKeyUsage(account);
  const other = requestClaudeApiKeyUsage(account);
  assert.ok(first);
  assert.equal(first, other);
  pending.reject(new Error('read failed'));
  await assert.rejects(first, /read failed/);
  assert.equal(reads, 1);
  const fresh = await requestClaudeApiKeyUsage(account);
  assert.equal(fresh?.mode, 'custom');
  assert.equal(requestClaudeApiKeyUsage(account), undefined);
  assert.equal(reads, 2);

  const cached = setClaudeApiKeyUsageStateForAccount({}, account, { loading: false, summary: fresh });
  assert.equal(getClaudeApiKeyUsageState(cached, { ...account, id: 'b' })?.summary, fresh);
  assert.equal(getClaudeApiKeyUsageState(cached, { ...account, id: 'b', api_key: 'other' }), undefined);
});
