import assert from 'node:assert/strict';
import test from 'node:test';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import type { CodexAccount } from '../types/codex';
import { buildCodexModelProviderAccountSnapshot, buildLinkedCodexAccountSnapshot, resolveCodexModelProviderForAccount } from '../utils/codexModelProviderAccountSync';
import {
  createCodexModelProvider,
  findCodexModelProviderAccountIds,
  findCodexModelProviderForAccount,
  invalidateCodexModelProviderCache,
  listCodexModelProviders,
  mergeCodexModelProviderApiKeysFromAccounts,
  syncImportedCodexModelProviders,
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
    keyModelConfig: { apiKeyId: first.apiKeys[0].id, config: {
      modelCatalog: ['first-model'], responsesTools: 'code_mode_only',
      modelCapabilities: { ' FIRST-model ': { supportsVision: false, supportsAudio: true } },
    } },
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
  assert.equal(firstSnapshot.apiResponsesTools, 'code_mode_only');
  assert.deepEqual(firstSnapshot.apiModelAudioSupport, {'first-model':true});
  assert.deepEqual(firstSnapshot.apiModelVisionSupport, {'first-model':false});
  assert.deepEqual(secondSnapshot.apiModelAudioSupport, {});
  assert.deepEqual(buildCodexModelProviderAccountSnapshot(providers[0], null, 'different-key').apiModelAudioSupport, {});
  assert.deepEqual(buildCodexModelProviderAccountSnapshot({ ...providers[0], wireApi: 'chat_completions' }, null, sharedKey).apiModelAudioSupport, {});
  assert.equal(secondSnapshot.apiResponsesTools, 'auto');
  assert.equal(buildCodexModelProviderAccountSnapshot(providers[0], null, 'different-key').apiResponsesTools, 'auto');
  assert.equal(buildCodexModelProviderAccountSnapshot({ ...providers[0], wireApi: 'chat_completions' }, null, sharedKey).apiResponsesTools, 'auto');
  assert.equal(secondSnapshot.apiWireApi, 'chat_completions');
  assert.equal(secondSnapshot.apiProviderId, second.id);

  const account: CodexAccount = {
    id: 'account', email: 'fixture@example.test', auth_mode: 'apikey', openai_api_key: sharedKey,
    api_base_url: baseUrl, api_provider_id: second.id, tokens: { id_token: '', access_token: '' },
    created_at: 1, last_used: 1,
  };
  assert.equal(findCodexModelProviderForAccount(providers, account)?.id, second.id);
  assert.equal(findCodexModelProviderForAccount(providers, { ...account, api_provider_id: undefined }), null);
  const unassigned = { ...account, api_provider_id: undefined };
  await syncImportedCodexModelProviders([unassigned]);
  const unchanged = await mergeCodexModelProviderApiKeysFromAccounts([unassigned]);
  assert.deepEqual(unchanged.map(provider => provider.id), [first.id, second.id, third.id]);
  assert.equal(findCodexModelProviderForAccount(unchanged, unassigned), null);
  assert.equal(findCodexModelProviderForAccount(providers, {
    ...account, api_provider_id: undefined, openai_api_key: 'another-fixture-key',
  })?.id, third.id);
  assert.deepEqual(findCodexModelProviderAccountIds([providers[0]], [account], providers), []);

  const refreshed = await mergeCodexModelProviderApiKeysFromAccounts([{
    ...account, openai_api_key: 'new-fixture-key',
  }]);
  assert.deepEqual(refreshed.map(provider => provider.apiKeys.length), [1, 2, 1]);
});

test('saving one Responses key does not project its provider catalog onto a generic sibling', () => {
  const provider = {
    id: 'cmp_qa', name: 'Relay', baseUrl: 'http://127.0.0.1:52373/v1',
    modelCatalog: ['model-a'], responsesTools: 'code_mode_only' as const,
    wireApi: 'responses' as const, supportsWebsockets: true, createdAt: 1, updatedAt: 1,
    apiKeys: [
      { id: 'one', name: 'same', apiKey: 'first', modelCatalog: ['model-a'], responsesTools: 'search' as const, createdAt: 1, updatedAt: 1 },
      { id: 'two', name: 'same', apiKey: 'second', responsesTools: 'auto' as const, createdAt: 1, updatedAt: 1 },
    ],
  };
  // The Rust account record omits empty catalogs when serialized.
  const sibling: CodexAccount = {
    id: 'b', email: 'b@example.test', auth_mode: 'apikey', openai_api_key: 'second',
    api_base_url: provider.baseUrl, api_provider_id: provider.id, api_provider_name: provider.name,
    api_wire_api: 'responses', api_supports_websockets: true,
    tokens: { id_token: '', access_token: '' }, created_at: 1, last_used: 1,
  };
  // Opening the sibling for its own tool edit must show the live catalog. A
  // provider key without a linked account still inherits provider defaults.
  assert.deepEqual(resolveCodexModelProviderForAccount(provider, 'second', sibling).modelCatalog, []);
  assert.deepEqual(resolveCodexModelProviderForAccount(provider, 'second').modelCatalog, ['model-a']);
  assert.deepEqual(resolveCodexModelProviderForAccount(provider, 'second', {
    ...sibling, api_base_url: 'https://other.example.test/v1',
  }).modelCatalog, ['model-a']);
  assert.deepEqual(resolveCodexModelProviderForAccount(provider, 'first', {
    ...sibling, openai_api_key: 'first',
  }).modelCatalog, ['model-a']);
  assert.deepEqual(resolveCodexModelProviderForAccount({ ...provider, wireApi: 'chat_completions' }, 'second', sibling).modelCatalog, ['model-a']);
  assert.equal(buildLinkedCodexAccountSnapshot(provider, sibling, 'one'), null);
  const edited = buildLinkedCodexAccountSnapshot(provider, { ...sibling, openai_api_key: ' first ' }, 'one');
  assert.equal(edited?.apiResponsesTools, 'search');
  assert.deepEqual(edited?.apiModelCatalog, ['model-a']);
  const all = buildLinkedCodexAccountSnapshot(provider, sibling, null);
  assert.deepEqual(all?.apiModelCatalog, ['model-a']);
  assert.equal(all?.apiResponsesTools, 'auto');

  const changed = { ...provider, name: 'Renamed', supportsWebsockets: false };
  const shared = buildLinkedCodexAccountSnapshot(changed, sibling, 'one');
  assert.equal(shared?.apiProviderName, 'Renamed');
  assert.equal(shared?.apiSupportsWebsockets, false);
  assert.deepEqual(shared?.apiModelCatalog, []);
  assert.equal(shared?.apiResponsesTools, 'auto');
  const local = buildLinkedCodexAccountSnapshot(changed, {
    ...sibling, api_model_catalog: ['model-b'], api_model_context_windows: { 'model-b': 100000 },
    api_responses_tools: 'code_mode_only', api_supports_vision: true,
    api_model_vision_support: { 'model-b': true }, api_model_audio_support: { 'model-b': false },
    api_vision_routing_model: 'model-b',
  }, '__new__');
  assert.deepEqual(local?.apiModelCatalog, ['model-b']);
  assert.deepEqual(local?.apiModelContextWindows, { 'model-b': 100000 });
  assert.equal(local?.apiResponsesTools, 'code_mode_only');
  assert.equal(local?.apiSupportsVision, true);
  assert.deepEqual(local?.apiModelVisionSupport, { 'model-b': true });
  assert.deepEqual(local?.apiModelAudioSupport, { 'model-b': false });
  assert.equal(local?.apiVisionRoutingModel, 'model-b');
  assert.equal(buildLinkedCodexAccountSnapshot({ ...provider, wireApi: 'chat_completions' },
    { ...sibling, api_responses_tools: 'search' }, 'one')?.apiResponsesTools, 'auto');
});
