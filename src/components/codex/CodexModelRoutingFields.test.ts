import test from 'node:test';
import { codexServiceModelScope } from '../../utils/codexModelRoutingValue';
import assert from 'node:assert/strict';
import { loadHookModule } from '../../../tests/helpers/reactHookHarness';

const { createCodexModelSourceResolver: resolve } = loadHookModule(
  new URL('./CodexModelRoutingFields.tsx', import.meta.url),
  {
    '../../utils/platformMeta': {
      getPlatformLabel: (platform: string) => ({ antigravity: 'Antigravity', workbuddy: 'WorkBuddy' })[platform],
    },
    '../../utils/codexAccountDisplayName': {},
    '../../hooks/useEscClose': {},
    '../../services/codexService': {},
    '../../services/modelProviderUsageService': {},
    '../../types/instance': {},
    '../../utils/codexModelRoutingValue': {},
    '../SingleSelectDropdown': {},
    '../ModalErrorMessage': {},
  },
).exports;
const t = (key: string) => key;
const provider = {
  id: 'a', email: 'a@example.invalid', auth_mode: 'apikey', api_provider_name: 'Provider A',
  api_model_catalog: ['gemini-4-neon', 'vendor/custom'],
};
const route = { id: 'r', namespace: 'antigravity', providerAccountId: 'a', enabled: true };

test('API Service uses platform sources even with a retained route of the same name', () => {
  for (const routes of [[], [route]]) {
    const source = resolve(routes, [provider], t, { serviceModelScope: { accountIds: [] } });
    for (const [id, platform, label] of [
      ['antigravity/gemini-4-neon', 'antigravity', 'Antigravity'],
      ['antigravity/claude-opus-5-5', 'antigravity', 'Antigravity'],
      ['workbuddy/hy4std', 'workbuddy', 'WorkBuddy'],
    ]) {
      assert.deepEqual({ ...source(id) }, { label, platform, kind: 'api', managed: false });
    }
  }
});

test('API Service only names an unambiguous provider from the service pool', () => {
  const accounts = [provider, { ...provider, id: 'b', api_provider_name: 'Provider B' }];
  const source = (accountIds: string[]) => resolve([], accounts, t, { serviceModelScope: { accountIds } });
  assert.equal(source(['a'])('vendor/custom').label, 'Provider A');
  const mapped = { ...provider, api_model_mappings: [{ client_model: 'old-name' }] };
  const options = { serviceModelScope: { accountIds: ['a'] } };
  assert.equal(resolve([], [mapped], t, options)('old-name').label, 'codex.localAccess.title');
  assert.equal(resolve([], [{ ...mapped, api_model_catalog: [] }], t, options)('old-name').label, 'Provider A');
  assert.equal(source(['a', 'b'])('vendor/custom').label, 'codex.localAccess.title');
  assert.equal(source([])('vendor/custom').label, 'codex.localAccess.title');
  assert.equal(source([])('gpt-5.6').label, 'instances.form.modelRouting.chatgptSubscription');
});

test('mixed routes keep their provider, editing rules and genuine errors', () => {
  const source = (routes: unknown[], accounts = [provider]) => resolve(routes, accounts, t, { routingEnabled: true });
  const id = 'antigravity/gemini-4-neon';
  assert.deepEqual({ ...source([route])(id) }, { label: 'Provider A', kind: 'api', managed: true });
  assert.equal(source([{ ...route, enabled: false }])(id).label, 'instances.form.modelRouting.disabledSource');
  assert.equal(source([route], [])(id).label, 'instances.form.modelRouting.unavailableSource');
  assert.equal(source([route])('antigravity/removed').label, 'instances.form.modelRouting.modelUnavailable');
  assert.equal(source([])('removed/model').label, 'instances.form.modelRouting.missingSource');
  assert.equal(source([])('gpt-5.6').kind, 'subscription');
  assert.equal(resolve([], [], t)('workbuddy/hy4std').platform, 'workbuddy');
  assert.notEqual(resolve([], [], t)('custom/model').kind, 'missing');
});

test('API key prefix is stripped only for the selected service, and direct API models keep their provider', () => {
  const serviceModelScope = { accountIds: ['a'], modelPrefix: 'team/' };
  const service = resolve([], [provider], t, { serviceModelScope });
  assert.equal(service('team/antigravity/gemini-4-neon').platform, 'antigravity');
  assert.equal(service('other/antigravity/gemini-4-neon').label, 'codex.localAccess.title');
  assert.equal(service('team/vendor/custom').label, 'Provider A');
  const direct = resolve([], [], t, { directAccount: provider });
  assert.equal(direct('antigravity/gemini-4-neon').label, 'Provider A');
  assert.equal(direct('gpt-5.6').label, 'Provider A');
});

test('service source scope uses the active key pool without exposing the key in display data', () => {
  const key = {
    id: 'k', key: 'test-key', label: 'team', enabled: true, accountIds: ['a'], modelPrefix: 'team',
    allowedModels: [], excludedModels: [], tokenUsed: 0, createdAt: 0, updatedAt: 0,
  };
  const collection = { accountIds: ['b'], apiKey: key.key, apiKeys: [key] };
  assert.deepEqual(codexServiceModelScope(collection), { accountIds: ['a'], modelPrefix: 'team' });
  assert.deepEqual(codexServiceModelScope({
    ...collection, apiKeys: [{ ...key, inheritAccountPool: true }],
  }).accountIds, ['b']);
  assert.deepEqual(codexServiceModelScope({ ...collection, apiKeys: [] }).accountIds, ['b']);
});
