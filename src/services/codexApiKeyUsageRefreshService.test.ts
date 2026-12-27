import assert from 'node:assert/strict';
import test from 'node:test';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { deferred, settlePromises } from '../../tests/helpers/reactHookHarness';
import type { CodexAccount } from '../types/codex';
import { resolveDashboardCodexBalance } from '../pages/dashboardAccountHelpers';
import { refreshCodexCardAccounts } from '../utils/accountRefreshBatch';
import { providerUsageKey, selectedProviderUsage } from '../utils/codexModelProviderUsage';
import {
  CODEX_API_KEY_USAGE_REFRESHED_EVENT,
  isImportedCodexUsagePending,
  readCodexApiKeyUsageCache,
  refreshCodexApiKeyUsageForAccounts,
  syncImportedCodexApiKeys,
} from './codexApiKeyUsageRefreshService';
import {
  createCodexModelProvider, findCodexModelProviderForAccount, invalidateCodexModelProviderCache,
  listCodexModelProviders, mergeCodexModelProviderApiKeysFromAccounts, removeApiKeyFromCodexModelProvider,
  updateCodexModelProvider, type CodexModelProvider,
} from './codexModelProviderService';

function importedKey(id: string, overrides: Partial<CodexAccount> = {}): CodexAccount {
  return {
    id, email: id + '@example.test', auth_mode: 'apikey', openai_api_key: 'fixture-' + id,
    api_base_url: 'https://yunmoor.example.test/v1/', api_provider_id: 'yunmoor',
    api_provider_name: 'Yunmoor', api_provider_mode: 'custom', api_wire_api: 'responses',
    tokens: { id_token: '', access_token: '' }, created_at: 1, last_used: 1, ...overrides,
  };
}

type UsageQuery = {
  apiKey: string; baseUrl: string; accountId: string; integrationType: string | null;
  usageApiKey: string | null; customUsage: { endpoint: string } | null; respectRelayBalanceSwitch: boolean;
};

function importStorage(t: test.TestContext, query: (request: UsageQuery) => unknown) {
  const target = new EventTarget();
  let cache = '{}';
  let disk = '[]';
  const writes: CodexModelProvider[][] = [];
  const queries: UsageQuery[] = [];
  const publications: string[] = [];
  target.addEventListener(CODEX_API_KEY_USAGE_REFRESHED_EVENT, () => publications.push(cache));
  Object.defineProperty(globalThis, 'window', { configurable: true, value: target });
  Object.defineProperty(globalThis, 'localStorage', {
    configurable: true, value: { getItem: () => cache, setItem: (_: string, raw: string) => { cache = raw; } },
  });
  invalidateCodexModelProviderCache();
  t.after(() => {
    clearMocks();
    invalidateCodexModelProviderCache();
    Reflect.deleteProperty(globalThis, 'window');
    Reflect.deleteProperty(globalThis, 'localStorage');
  });
  mockIPC((command, args) => {
    if (command === 'load_codex_model_providers') return disk;
    if (command === 'save_codex_model_providers') {
      disk = (args as { data: string }).data;
      writes.push(JSON.parse(disk));
      return;
    }
    if (command === 'codex_query_model_provider_usage') {
      const request = args as UsageQuery;
      queries.push(request);
      return query(request);
    }
    assert.fail('Unexpected command ' + command);
  });
  return { writes, queries, publications };
}

test('import persists only provider credentials once and publishes matching balances without waiting for the network', async t => {
  const first = deferred<unknown>();
  const { writes, queries, publications } = importStorage(t, request =>
    request.accountId === 'a' ? first.promise : { mode: 'balance', remaining: 0, todayRequests: 0 });
  const a = importedKey('a', { account_name: 'primary', api_model_catalog: ['model-a'] });
  const b = importedKey('b', { account_name: 'secondary', api_model_catalog: ['model-b'] });
  const oauth = importedKey('oauth', { auth_mode: 'oauth', openai_api_key: undefined });
  const plan = importedKey('plan', { api_provider_id: 'cockpit_chatgpt_plan' });
  const grok = importedKey('grok', { upstream_grok_account_id: 'managed' });
  await syncImportedCodexApiKeys([oauth, plan, grok]);
  assert.equal(writes.length, 0);
  await syncImportedCodexApiKeys([a, b, a, oauth, plan, grok]);
  await settlePromises();
  assert.equal(writes.length, 1);
  assert.equal(writes[0].length, 1);
  const saved = writes[0][0];
  assert.equal(saved.name, 'Yunmoor');
  assert.equal(saved.baseUrl, 'https://yunmoor.example.test/v1');
  assert.deepEqual(saved.apiKeys.map(item => [item.apiKey, item.name, item.modelCatalog]), [
    ['fixture-a', 'primary', ['model-a']], ['fixture-b', 'secondary', ['model-b']],
  ]);
  assert.equal(isImportedCodexUsagePending({ ...a }), true);
  await syncImportedCodexApiKeys([a]);
  assert.equal(writes.length, 1);
  assert.equal(queries.filter(item => item.accountId === 'a').length, 1);
  first.resolve({ mode: 'balance', balance: 45.95, todayRequests: 3, todayTotalTokens: 130 });
  await settlePromises();
  assert.equal(isImportedCodexUsagePending(a), false);
  assert.deepEqual(queries.map(item => [item.accountId, item.apiKey, item.baseUrl, item.respectRelayBalanceSwitch]), [
    ['a', 'fixture-a', saved.baseUrl, true], ['b', 'fixture-b', saved.baseUrl, true],
  ]);
  assert.ok(publications.length);
  assert.ok(publications.every(value => !value.includes('fixture-')));
  const cache = readCodexApiKeyUsageCache();
  assert.equal(cache.a.summary?.balance, 45.95);
  assert.equal(cache.a.summary?.mode, 'sub2api');
  assert.equal(cache.b.summary?.remaining, 0);
  invalidateCodexModelProviderCache();
  const reloaded = await listCodexModelProviders();
  assert.equal(reloaded.length, 1);
  assert.equal(findCodexModelProviderForAccount(reloaded, a)?.integrationType, 'sub2api');
  assert.equal(reloaded[0].apiKeys.length, 2);

  // A newer manual result for A must not hide B's older reading when switching keys.
  const keyA = providerUsageKey(saved, saved.apiKeys[0]);
  assert.ok(!keyA.includes('fixture-a'));
  const manual = { [keyA]: { ...cache.a, updatedAt: Date.now() + 1000 } };
  const selected = (index: number) => selectedProviderUsage(
    reloaded, provider => provider.apiKeys[index], manual, [a, b], cache,
  )[saved.id];
  assert.equal(selected(0), manual[keyA]);
  assert.equal(selected(1), cache.b);
  assert.equal(selectedProviderUsage(reloaded, provider => provider.apiKeys[1],
    { [saved.id]: cache.a }, [a], cache)[saved.id], undefined);
});

test('explicit reimport restores a removed key on the selected provider and retries a failed balance independently', async t => {
  let failed = true;
  const { queries } = importStorage(t, () => {
    if (failed) throw Error('PROVIDER_USAGE_HTTP_404');
    return { mode: 'custom', balance: 24 };
  });
  const baseUrl = 'https://relay.example.test/v1';
  const first = await createCodexModelProvider({ name: 'One', baseUrl, initialApiKey: 'other' });
  const second = await createCodexModelProvider({
    name: 'Two', baseUrl, initialApiKey: 'fixture-chat', wireApi: 'chat_completions',
    customUsage: { endpoint: '/balance', mappings: { balance: 'amount' } },
  });
  await removeApiKeyFromCodexModelProvider(second.id, second.apiKeys[0].id);
  const chat = importedKey('chat', { api_base_url: baseUrl, api_provider_id: second.id, api_wire_api: 'chat_completions' });
  await syncImportedCodexApiKeys([chat]);
  await settlePromises();
  assert.equal(readCodexApiKeyUsageCache().chat?.unavailable, true);
  failed = false;
  await syncImportedCodexApiKeys([chat]);
  await settlePromises();
  assert.deepEqual(queries.map(query => query.customUsage?.endpoint), [
    'https://relay.example.test/balance', 'https://relay.example.test/balance',
  ]);
  assert.equal(readCodexApiKeyUsageCache().chat?.summary?.balance, 24);
  const providers = await listCodexModelProviders();
  assert.deepEqual(providers.map(provider => [provider.id, provider.name, provider.apiKeys.map(key => key.apiKey)]), [
    [first.id, 'One', ['other']], [second.id, 'Two', ['fixture-chat']],
  ]);
});

test('new Chat providers discover usage while OpenAI organization costs require a separate configured key', async t => {
  const { queries } = importStorage(t, () => ({ mode: 'new_api', quotaRemaining: 19 }));
  const chat = importedKey('chat', { api_wire_api: 'chat_completions' });
  const official = importedKey('openai', {
    api_base_url: undefined, api_provider_id: undefined, api_provider_name: undefined, api_provider_mode: 'openai_builtin',
  });
  await syncImportedCodexApiKeys([chat, official]);
  await settlePromises();
  assert.deepEqual(queries.map(request => [request.accountId, request.integrationType]), [['chat', null]]);
  const providers = await listCodexModelProviders();
  assert.equal(findCodexModelProviderForAccount(providers, official)?.apiKeys[0].apiKey, 'fixture-openai');
  assert.equal(findCodexModelProviderForAccount(providers, chat)?.integrationType, 'new_api');
  assert.equal(readCodexApiKeyUsageCache().chat.summary?.quotaRemaining, 19);
  await refreshCodexApiKeyUsageForAccounts([chat]);
  assert.equal(queries[1].integrationType, 'new_api');
});

test('a reused provider ID cannot redirect an imported key or a balance request to a different endpoint', async t => {
  const { queries } = importStorage(t, () => ({ mode: 'balance', balance: 9, todayRequests: 0 }));
  const local = await createCodexModelProvider({
    name: 'Local', baseUrl: 'https://different.example.test/v1', initialApiKey: 'local-only',
  });
  const account = importedKey('import', { api_provider_id: local.id });
  await syncImportedCodexApiKeys([account]);
  await settlePromises();
  const providers = await mergeCodexModelProviderApiKeysFromAccounts([account]);
  assert.equal(providers.length, 2);
  assert.deepEqual(providers[0].apiKeys.map(key => key.apiKey), ['local-only']);
  assert.notEqual(providers[1].id, local.id);
  assert.deepEqual(providers[1].apiKeys.map(key => key.apiKey), ['fixture-import']);
  assert.equal(findCodexModelProviderForAccount(providers, account)?.id, providers[1].id);
  assert.deepEqual(queries.map(query => query.baseUrl), ['https://yunmoor.example.test/v1']);
  assert.equal(providers[0].integrationType, undefined);
  assert.equal(providers[1].integrationType, 'sub2api');
});

test('a late import response cannot overwrite an edited provider or publish a removed key’s quota', async t => {
  const delayed = deferred<unknown>();
  const { queries, publications } = importStorage(t, () => delayed.promise);
  const accounts = ['changed', 'removed'].map(id => importedKey(id, {
    api_provider_id: 'cmp_' + id, api_base_url: 'https://' + id + '.example.test/v1',
  }));
  await syncImportedCodexApiKeys(accounts);
  await settlePromises();
  assert.equal(queries.length, 2);
  const [changed, removed] = await listCodexModelProviders();
  await updateCodexModelProvider(changed.id, {
    customUsage: { endpoint: '/new-balance', mappings: { balance: 'amount' } },
  });
  await removeApiKeyFromCodexModelProvider(removed.id, removed.apiKeys[0].id);
  delayed.resolve({ mode: 'sub2api', balance: 42 });
  await settlePromises();
  assert.deepEqual(publications, []);
  assert.equal(isImportedCodexUsagePending(accounts[0]), false);
  const providers = await listCodexModelProviders();
  assert.equal(providers[0].customUsage?.endpoint, '/new-balance');
  assert.equal(providers[1].apiKeys.length, 0);
  assert.ok(providers.every(provider => !provider.integrationType));
});

test('import batches bound concurrent queries and save detected protocols together', async t => {
  const block = deferred<void>();
  let active = 0;
  let peak = 0;
  const { queries, writes } = importStorage(t, async () => {
    peak = Math.max(peak, ++active);
    await block.promise;
    active--;
    return { mode: 'new_api', quotaRemaining: 10 };
  });
  const accounts = Array.from({ length: 8 }, (_, n) => importedKey(String(n), {
    api_provider_id: 'cmp_' + n, api_base_url: 'https://relay' + n + '.example.test/v1',
  }));
  await syncImportedCodexApiKeys(accounts);
  await settlePromises();
  assert.equal(queries.length, 3);
  block.resolve();
  await settlePromises();
  assert.equal(peak, 3);
  assert.equal(queries.length, accounts.length);
  assert.equal(writes.length, 2);
  assert.ok(writes[1].every(item => item.integrationType === 'new_api'));
});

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

test('a late balance or failure cannot replace a newer reading for the same credential', async t => {
  const slow = deferred<unknown>();
  let calls = 0;
  const { publications } = importStorage(t, () => ++calls === 1 ? slow.promise : { mode: 'deepseek', balance: 42 });
  const account = importedKey('one', { api_base_url: 'https://api.deepseek.com/v1' });
  const refresh = () => refreshCodexApiKeyUsageForAccounts([account], { force: true });
  const first = refresh();
  await settlePromises();
  // Switch back to this credential and retry before the first request finishes.
  assert.equal((await refresh()).one.summary?.balance, 42);
  slow.reject(new Error('HTTP 503'));
  assert.deepEqual(await first, {});
  assert.equal(publications.length, 1);
  assert.equal(readCodexApiKeyUsageCache().one.error, undefined);
  assert.equal(readCodexApiKeyUsageCache().one.summary?.balance, 42);
});

test('the same key text in two providers keeps the matching account balance for each', async t => {
  importStorage(t, () => assert.fail('must use cache'));
  const a = await createCodexModelProvider({ name: 'A', baseUrl: 'https://a.example.test/v1', initialApiKey: 'fixture' });
  const b = await createCodexModelProvider({ name: 'B', baseUrl: 'https://b.example.test/v1', initialApiKey: 'fixture' });
  const accounts = [a, b].map(p => importedKey(p.id, {
    api_base_url: p.baseUrl, api_provider_id: p.id, openai_api_key: 'fixture',
  }));
  const cache = {
    [a.id]: { loading: false, updatedAt: 1, summary: { mode: 'deepseek', balance: 10, modelStatsCount: 0, latencyMs: 1 } },
    [b.id]: { loading: false, updatedAt: 2, error: 'HTTP 503' },
  };
  const selected = selectedProviderUsage([a, b], p => p.apiKeys[0], {}, accounts, cache);
  assert.equal(selected[a.id], cache[a.id]);
  assert.equal(selected[b.id], cache[b.id]);
});
