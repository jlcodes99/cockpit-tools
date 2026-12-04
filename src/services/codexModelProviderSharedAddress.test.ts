import assert from 'node:assert/strict';
import test from 'node:test';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import type { CodexAccount } from '../types/codex';
import { buildCodexModelProviderAccountSnapshot } from '../utils/codexModelProviderAccountSync';
import {
  createCodexModelProvider,
  findCodexModelProviderAccountIds,
  findCodexModelProviderForAccount,
  invalidateCodexModelProviderCache,
  listCodexModelProviders,
  mergeCodexModelProviderApiKeysFromAccounts,
  updateCodexModelProvider,
  upsertCodexModelProviderFromCredential,
} from './codexModelProviderService';

test('providers at the same address persist and Key settings follow the selected provider', async (t) => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: {} });
  let saved = '[]';
  mockIPC((command, args) => {
    if (command === 'load_codex_model_providers') return saved;
    if (command === 'save_codex_model_providers') {
      saved = (args as { data: string }).data;
      return;
    }
    assert.fail(`Unexpected command: ${command}`);
  });
  t.after(() => {
    clearMocks();
    invalidateCodexModelProviderCache();
    Reflect.deleteProperty(globalThis, 'window');
  });

  const baseUrl = 'https://relay.example.test/v1';
  const sharedKey = 'fixture-key';
  const first = await createCodexModelProvider({
    name: 'First', baseUrl, initialApiKey: sharedKey, wireApi: 'responses',
  });
  const second = await createCodexModelProvider({
    name: 'Second', baseUrl: `${baseUrl}/`, initialApiKey: sharedKey, wireApi: 'chat_completions',
  });
  const third = await createCodexModelProvider({
    name: 'Third', baseUrl: 'https://other.example.test/v1', initialApiKey: 'another-fixture-key',
  });
  await updateCodexModelProvider(third.id, { baseUrl });
  await updateCodexModelProvider(first.id, {
    keyModelConfig: { apiKeyId: first.apiKeys[0].id, config: { modelCatalog: ['first-model'] } },
  });
  await upsertCodexModelProviderFromCredential({
    providerId: second.id, previousProviderId: first.id, apiBaseUrl: baseUrl,
    apiKey: sharedKey, modelCatalog: ['second-model'],
  });

  invalidateCodexModelProviderCache();
  const providers = await listCodexModelProviders();
  assert.deepEqual(providers.map(provider => provider.id), [first.id, second.id, third.id]);
  assert.ok(providers.every(provider => provider.baseUrl === baseUrl));
  const firstSnapshot = buildCodexModelProviderAccountSnapshot(providers[0], null, sharedKey);
  const secondSnapshot = buildCodexModelProviderAccountSnapshot(providers[1], null, sharedKey);
  assert.deepEqual(firstSnapshot.apiModelCatalog, ['first-model']);
  assert.deepEqual(secondSnapshot.apiModelCatalog, ['second-model']);
  assert.equal(firstSnapshot.apiWireApi, 'responses');
  assert.equal(secondSnapshot.apiWireApi, 'chat_completions');
  assert.equal(secondSnapshot.apiProviderId, second.id);

  const account: CodexAccount = {
    id: 'account', email: 'fixture@example.test', auth_mode: 'apikey', openai_api_key: sharedKey,
    api_base_url: baseUrl, api_provider_id: second.id, tokens: { id_token: '', access_token: '' },
    created_at: 1, last_used: 1,
  };
  assert.equal(findCodexModelProviderForAccount(providers, account)?.id, second.id);
  assert.equal(findCodexModelProviderForAccount(providers, { ...account, api_provider_id: undefined }), null);
  assert.equal(findCodexModelProviderForAccount(providers, {
    ...account, api_provider_id: undefined, openai_api_key: 'another-fixture-key',
  })?.id, third.id);
  assert.deepEqual(findCodexModelProviderAccountIds([providers[0]], [account], providers), []);

  const refreshed = await mergeCodexModelProviderApiKeysFromAccounts([{
    ...account, openai_api_key: 'new-fixture-key',
  }]);
  assert.deepEqual(refreshed.map(provider => provider.apiKeys.length), [1, 2, 1]);
});
