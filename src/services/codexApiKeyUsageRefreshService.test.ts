import assert from 'node:assert/strict';
import test from 'node:test';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import type { CodexAccount } from '../types/codex';
import { resolveDashboardCodexBalance } from '../pages/dashboardAccountHelpers';
import { refreshCodexCardAccounts } from '../utils/accountRefreshBatch';
import {
  readCodexApiKeyUsageCache,
  refreshCodexApiKeyUsageForAccounts,
} from './codexApiKeyUsageRefreshService';
import { createCodexModelProvider, invalidateCodexModelProviderCache, listCodexModelProviders } from './codexModelProviderService';

test('a failed dashboard balance query preserves the previous amount, skips disabled keys and reports the batch result', async (t) => {
  let stored = JSON.stringify({ failing: { loading: false, summary: { balance: 87 }, updatedAt: 1 } });
  Object.defineProperty(globalThis, 'window', { configurable: true, value: new EventTarget() });
  Object.defineProperty(globalThis, 'localStorage', {
    configurable: true, value: { getItem: () => stored, setItem: (_: string, raw: string) => { stored = raw; } },
  });
  t.after(() => {
    clearMocks();
    invalidateCodexModelProviderCache();
    Reflect.deleteProperty(globalThis, 'window');
    Reflect.deleteProperty(globalThis, 'localStorage');
  });
  mockIPC((command, args) => {
    if (command === 'load_codex_model_providers') return '[]';
    if (command === 'codex_query_model_provider_usage') {
      const id = (args as { accountId: string }).accountId;
      if (id === 'disabled') throw new Error('PROVIDER_RELAY_BALANCE_DISABLED');
      if (id === 'failing') throw new Error('HTTP 503');
      if (id === 'unavailable') throw new Error('PROVIDER_USAGE_HTTP_404');
      return { mode: 'deepseek', balance: 42 };
    }
    assert.fail('Unexpected command ' + command);
  });

  const provider = (id: string) => ({
    id, auth_mode: 'apikey', openai_api_key: 'fixture', api_base_url: 'https://api.deepseek.com/v1',
  } as CodexAccount);
  let reloads = 0;
  const actions = {
    refreshProvider: async (account: CodexAccount) =>
      (await refreshCodexApiKeyUsageForAccounts([account], { force: true }))[account.id],
    refreshQuota: async () => {},
    reload: async () => { reloads++; },
    unavailable: 'usage unavailable',
  };
  const partial = await refreshCodexCardAccounts([provider('failing'), provider('success'), provider('disabled')], actions);
  assert.deepEqual(partial, { succeeded: 1, failed: 1, firstError: 'HTTP 503' });
  const persisted = readCodexApiKeyUsageCache();
  assert.equal(persisted.failing.summary?.balance, 87);
  assert.equal(persisted.failing.error, 'HTTP 503');
  assert.equal(persisted.success.summary?.balance, 42);
  assert.equal(persisted.disabled, undefined);
  const full = await refreshCodexCardAccounts([provider('disabled'), provider('unavailable')], actions);
  assert.deepEqual(full, { succeeded: 0, failed: 1, firstError: 'usage unavailable' });
  assert.equal(reloads, 0);
  const mixed = await refreshCodexCardAccounts([
    { id: 'first' } as CodexAccount, { id: 'second' } as CodexAccount, provider('failing'),
  ], actions);
  assert.equal(mixed.succeeded, 2);
  assert.equal(mixed.failed, 1);
  assert.equal(reloads, 1);
});

test('dashboard refreshes configured Chat and Anthropic balances and Moonshot even before the first snapshot', async (t) => {
  let stored = '{}';
  Object.defineProperty(globalThis, 'window', { configurable: true, value: new EventTarget() });
  Object.defineProperty(globalThis, 'localStorage', {
    configurable: true, value: { getItem: () => stored, setItem: (_: string, raw: string) => { stored = raw; } },
  });
  t.after(() => {
    clearMocks();
    invalidateCodexModelProviderCache();
    Reflect.deleteProperty(globalThis, 'window');
    Reflect.deleteProperty(globalThis, 'localStorage');
  });
  const queries: { accountId: string; customUsage: { endpoint: string } | null }[] = [];
  mockIPC((command, args) => {
    if (command === 'load_codex_model_providers') return '[]';
    if (command === 'save_codex_model_providers') return;
    if (command === 'codex_query_model_provider_usage') {
      queries.push(args as typeof queries[number]);
      return { mode: 'custom', balance: 42 };
    }
    assert.fail('Unexpected command ' + command);
  });
  const baseUrl = 'https://relay.example.test/v1';
  const provider = await createCodexModelProvider({
    name: 'Relay', baseUrl, initialApiKey: 'fixture', wireApi: 'chat_completions',
    customUsage: { endpoint: '/balance', mappings: { balance: 'amount' } },
  });
  const providers = await listCodexModelProviders();
  const chat = {
    id: 'chat', auth_mode: 'apikey', openai_api_key: 'fixture', api_base_url: baseUrl,
    api_wire_api: 'chat_completions', api_provider_id: provider.id,
  } as CodexAccount;
  const anthropic: CodexAccount = { ...chat, id: 'anthropic', api_wire_api: 'anthropic', api_base_url: undefined };
  const moonshot = { ...anthropic, id: 'moonshot', api_base_url: 'https://api.moonshot.cn/anthropic', api_provider_id: undefined };
  const unsupported = { ...chat, id: 'unknown', api_provider_id: 'cmp_other' };
  const balance = (account: CodexAccount, disabled = false) =>
    resolveDashboardCodexBalance(account, disabled, providers, readCodexApiKeyUsageCache()[account.id]);
  const refresh = async (account: CodexAccount) =>
    (await refreshCodexApiKeyUsageForAccounts([account], { force: true }))[account.id];
  assert.equal(balance(chat).visible, true);
  assert.equal(balance(chat, true).visible, false);
  assert.equal(balance(moonshot, true).visible, true);
  assert.equal((await refresh(chat)).summary?.balance, 42);
  assert.equal(balance(chat).usage?.summary?.balance, 42);
  const targets = [chat, anthropic, moonshot, unsupported].filter((account) => balance(account).visible);
  assert.deepEqual(targets.map(account => account.id), ['chat', 'anthropic', 'moonshot']);
  const batch = await refreshCodexCardAccounts(targets, {
    refreshProvider: refresh, refreshQuota: async () => assert.fail(), reload: async () => assert.fail(),
    unavailable: 'unavailable',
  });
  assert.equal(batch.succeeded, 3);
  assert.equal(batch.failed, 0);
  assert.deepEqual(queries.map(query => query.customUsage?.endpoint), [
    'https://relay.example.test/balance', 'https://relay.example.test/balance',
    'https://relay.example.test/balance', undefined,
  ]);
  const removed = resolveDashboardCodexBalance(chat, false, [], balance(chat).usage);
  assert.equal(removed.visible, false);
  assert.equal(removed.usage, undefined);
});
