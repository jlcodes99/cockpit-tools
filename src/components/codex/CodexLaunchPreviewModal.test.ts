import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import vm from 'node:vm';
import ts from 'typescript';
import { isStandardCodexOAuthAccount } from '../../types/codex';
import * as binding from '../../utils/codexLaunchPreviewRoutingBinding';
import * as routing from '../../utils/codexModelRoutingValue';
import type { saveCodexInstanceConfiguration, updateInstance } from '../../services/codexInstanceService';

// Evaluate the actual preview's routing decisions and event handlers together.
// Mock the React state and IPC boundaries without opening a desktop window.
const source = readFileSync(new URL('./CodexLaunchPreviewModal.tsx', import.meta.url), 'utf8');

test('the launch preview passes the selected account to the shared quota rows', () => {
  assert.match(source, /<CodexQuotaMiniRows\s+items=\{displayQuotaItems\}\s+account=\{account \?\? undefined\}\s+t=\{t\}\s*\/>/);
});

const file = ts.createSourceFile('preview.tsx', source, ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
const declarations: string[] = [];
let inRouting = false;
ts.forEachChild(file, function visit(node) {
  if (ts.isVariableStatement(node)) {
    const name = node.declarationList.declarations[0].name.getText(file);
    if (name === 'normalizedRoutingRoutes') inRouting = true;
    if (inRouting || ['effectiveLaunchAccount', 'routingEnabledForSave',
      'handleExecute', 'handleInstanceChange'].includes(name)) {
      declarations.push(node.getText(file));
      if (name === 'persistDraft') inRouting = false;
      return;
    }
  }
  ts.forEachChild(node, visit);
});
const run = new vm.Script(ts.transpileModule(
  declarations.join('\n') + '\nvoid 0; ({ handleExecute, handleInstanceChange, persistDraft })',
  { compilerOptions: { target: ts.ScriptTarget.ES2022 } },
).outputText);

function preview(target: 'oauth' | 'apikey' | 'apiService', edited = false, instanceId = 'managed',
  overrides: Record<string, unknown> = {}) {
  const noop = () => {};
  const events: unknown[] = [];
  const oauth = (id: string) => ({ id, tokens: { access_token: 'access', id_token: 'id', refresh_token: 'refresh' } });
  const accounts = [oauth('A'), oauth('B'), { id: 'provider', auth_mode: 'apikey' }];
  const routes = [{ id: 'route', enabled: true, namespace: 'custom', providerAccountId: 'provider' }];
  const selectedInstance = { id: instanceId, bindAccountId: 'A', modelRouting: routing.buildCodexModelRoutingValue(true, routes) };
  const current = { experimental_model_catalog_enabled: false, experimental_model_catalog_models: [] };
  const ctx: Record<string, unknown> = {
    ...binding, ...routing, isStandardCodexOAuthAccount, accounts, selectedInstance, instanceId,
    accountId: target === "apiService" ? null : target === "oauth" ? "B" : "provider",
    mode: target === 'apiService' ? target : 'account', currentAccount: accounts[0],
    remoteLabel: undefined, launchBlockedReason: undefined,
    account: target === 'apiService' ? null : accounts[target === 'oauth' ? 1 : 2],
    useMemo: (fn: () => unknown) => fn(), useCallback: (fn: unknown) => fn,
    routingEnabled: true, routingRoutes: edited ? [{ ...routes[0], namespace: 'changed' }] : routes,
    normalizeCodexModelRoutingRoutes: (items: unknown) => items, DEFAULT_CODEX_INSTANCE_ID: '__default__',
    configBusy: false, configReady: true, configWritePending: { current: false }, loadedConfig: current,
    configSession: { current: 1 }, instanceConfigChanged: false, configLoadError: null, loadedInstanceKey: null,
    configLoadInputs: { current: { selectedInstance } }, loadCodexLaunchPreviewConfig: async () => current,
    codexLaunchPreviewQuickConfigKey: () => '', codexLaunchPreviewInstanceConfigKey: () => '',
    contextOverrideEnabled: false, contextWindowInput: '', compactLimitInput: '', catalogEnabled: false,
    models: [], defaultModelId: null, modelsError: null, isDeepSeekAccount: () => false,
    isCodexApiKeyAccount: (a: { auth_mode: string }) => a.auth_mode === 'apikey',
    platformLaunch: null, providerAccessMode: null, eligibleCodexModelRoutingAccounts: () => [accounts[2]],
    mixedCatalog: undefined, usesServiceCatalog: target === 'apiService',
    t: (key: string) => key, busy: false, checkingConfig: false,
    updateCodexInstance: async (body: { bindAccountId: string; modelRouting: typeof selectedInstance.modelRouting }) => {
      events.push(['routeOnly', body.bindAccountId, body.modelRouting.routes[0].namespace]);
      return selectedInstance;
    },
    saveCodexInstanceConfiguration: async (body: { bindAccountId: string; modelRouting: typeof selectedInstance.modelRouting }) => {
      events.push(['save', body.bindAccountId, body.modelRouting.routes[0].namespace]);
      return { quickConfig: current, instance: selectedInstance };
    },
    saveCodexInstanceQuickConfig: async () => { events.push('quickWrite'); return current; },
    useCodexInstanceStore: { setState: noop, getState: () => ({ instances: [selectedInstance] }) },
    onExecute: async (_launch: boolean, options?: {
      saveAfterConfirmation?: () => Promise<boolean>;
      modelRouting?: typeof selectedInstance.modelRouting;
    }) => {
      if (options?.saveAfterConfirmation && !(await options.saveAfterConfirmation())) return;
      if (options?.modelRouting) events.push(['draft', options.modelRouting.routes[0].namespace]);
      events.push('preflight');
      throw Error('failed');
    },
    isCodexLaunchCancelled: () => false, onInstanceChange: (id: string) => events.push(id),
    setError: (message: string) => { if (message) events.push(message); },
    CODEX_LAUNCH_PREVIEW_CONFIG_TIMEOUT: 'timeout', getCodexExperimentalModelErrorMessage: String,
  };
  for (const name of [
    'resolveCodexContextOverridePreset', 'setExecuting', 'setCheckingConfig', 'setNotice', 'setSaving',
    'setRoutingRoutes', 'setLoadedInstanceKey', 'rememberCodexLaunchPreviewConfig', 'applyLoadedConfig',
    'setChangingInstance', 'loadedTarget', 'previewTargetKey', 'onClose', 'imageGenAccountIds',
    'imageGenAccountModels', 'imageModelConfig', 'imageGenEnabled', 'setImageGenPickerOpen',
  ]) ctx[name] = noop;
  return { events, ...run.runInNewContext({ ...ctx, ...overrides }) };
}

test('preview never writes implicit account or route changes on failed preflight or instance selection', async () => {
  for (const target of ['oauth', 'apikey', 'apiService'] as const) {
    for (const instance of ['__default__', 'managed']) {
      const dialog = preview(target, false, instance);
      await dialog.handleExecute(true);
      await dialog.handleExecute(false);
      await dialog.handleInstanceChange('other');
      assert.deepEqual(dialog.events, ['preflight', 'failed', 'preflight', 'failed', 'other'], target + instance);
    }
  }
});

test('saving a deliberate route edit keeps the selected OAuth account and new route', async () => {
  const dialog = preview('oauth', true);
  assert.equal(await dialog.persistDraft(), true);
  assert.deepEqual(dialog.events, [['routeOnly', 'B', 'changed']]);
});

test('edited routes follow the switch, while failed preflight and changing the selected instance leave A intact', async () => {
  for (const launch of [true, false]) {
    for (const id of ['__default__', 'managed']) {
      const dialog = preview('oauth', true, id);
      await dialog.handleExecute(launch);
      await dialog.handleInstanceChange('other');
      assert.deepEqual(dialog.events, [['draft', 'changed'], 'preflight', 'failed', 'other']);
    }
  }
});

test('save for later and context edits never send the mixed picker as a profile catalog', async () => {
  const models = [
    { model_id: 'vendor/nested/name', display_name: 'First', context_window: 45000 },
    { model_id: 'antigravity/model', display_name: 'AG' },
  ];
  const mixedCatalog = { models: [{ model_id: 'changed/model', display_name: 'Route' }], defaultModelId: 'changed/model' };
  const current = {
    experimental_model_catalog_enabled: true,
    experimental_model_catalog_models: models,
    experimental_model_catalog_default_model_id: 'vendor/nested/name',
  };
  const writes: Parameters<typeof saveCodexInstanceConfiguration>[0][] = [];
  const dialog = preview('oauth', true, '__default__', {
    catalogEnabled: true, models, defaultModelId: 'vendor/nested/name', mixedCatalog,
    loadedConfig: current, loadCodexLaunchPreviewConfig: async () => current,
    contextOverrideEnabled: true, contextWindowInput: '500000', compactLimitInput: '450000',
    saveCodexInstanceConfiguration: async (payload: Parameters<typeof saveCodexInstanceConfiguration>[0]) => {
      writes.push(payload);
      return { instance: { id: '__default__' }, quickConfig: current };
    },
  });
  assert.equal(await dialog.persistDraft(), true);
  assert.equal(writes.length, 1);
  assert.equal(writes[0].deferBindAccountApplication, true);
  assert.deepEqual(writes[0].experimentalModelCatalogModels, models);
  assert.equal(writes[0].experimentalModelCatalogDefaultModelId, 'vendor/nested/name');
  assert.deepEqual(writes[0].modelRouting?.catalog, mixedCatalog);
});

test('turning off a mixed route writes no model catalog, including for a pool-only default', async () => {
  const models = [{ model_id: 'workbuddy/deepseek', display_name: 'My default' }];
  const current = {
    experimental_model_catalog_enabled: true,
    experimental_model_catalog_models: models,
    experimental_model_catalog_default_model_id: models[0].model_id,
  };
  const writes: Parameters<typeof updateInstance>[0][] = [];
  const dialog = preview('oauth', false, 'managed', {
    routingEnabled: false, catalogEnabled: true, models, defaultModelId: models[0].model_id,
    loadedConfig: current, loadCodexLaunchPreviewConfig: async () => current,
    updateCodexInstance: async (payload: Parameters<typeof updateInstance>[0]) => {
      writes.push(payload);
      return { id: 'managed', modelRouting: payload.modelRouting };
    },
  });
  assert.equal(await dialog.persistDraft(), true);
  assert.equal(writes.length, 1);
  assert.equal(writes[0].modelRouting?.enabled, false);
  assert.equal(writes[0].deferBindAccountApplication, true);
  assert.equal('experimentalModelCatalogModels' in writes[0], false);
  assert.deepEqual(dialog.events, []);
});

test('removing the last prefixed model in API Service is a real edit, not a route toggle', async () => {
  const models = [{ model_id: 'gpt-6.3-astra', display_name: 'GPT' }];
  const current = {
    experimental_model_catalog_enabled: true,
    experimental_model_catalog_models: [...models, { model_id: 'custom/model', display_name: 'Custom' }],
    experimental_model_catalog_default_model_id: models[0].model_id,
  };
  const writes: unknown[] = [];
  const dialog = preview('apiService', false, 'managed', {
    catalogEnabled: true, models, defaultModelId: models[0].model_id,
    loadedConfig: current, loadCodexLaunchPreviewConfig: async () => current,
    saveCodexInstanceModelCatalog: async (_id: string, _enabled: boolean, rows: unknown) => {
      writes.push(rows);
      return { ...current, experimental_model_catalog_models: rows };
    },
  });
  assert.equal(await dialog.persistDraft('save', { enabled: true, reportError: () => {} }), true);
  assert.deepEqual(writes, [models]);
  assert.deepEqual(dialog.events, []);
});

test('remote previews switch the target without persisting a local instance draft', async () => {
  for (const start of [false,true]) {
    const argumentsSeen: unknown[][] = [];
    const dialog = preview('oauth', true, 'managed', {
      remoteLabel: 'SSH-A', configBusy: true,
      onExecute: async (...args: unknown[]) => { argumentsSeen.push(args); return true; },
    });
    await dialog.handleExecute(start);
    assert.deepEqual(argumentsSeen, [[false]]);
    assert.deepEqual(dialog.events, []);
  }
});
