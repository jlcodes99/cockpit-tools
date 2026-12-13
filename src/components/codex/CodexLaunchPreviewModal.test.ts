import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import vm from 'node:vm';
import ts from 'typescript';
import { isStandardCodexOAuthAccount } from '../../types/codex';
import * as binding from '../../utils/codexLaunchPreviewRoutingBinding';
import * as routing from '../../utils/codexModelRoutingValue';

// Evaluate the actual preview's routing decisions and event handlers together.
// Mock the React state and IPC boundaries without opening a desktop window.
const source = readFileSync(new URL('./CodexLaunchPreviewModal.tsx', import.meta.url), 'utf8');
const file = ts.createSourceFile('preview.tsx', source, ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
const declarations: string[] = [];
let inRouting = false;
ts.forEachChild(file, function visit(node) {
  if (ts.isVariableStatement(node)) {
    const name = node.declarationList.declarations[0].name.getText(file);
    if (name === 'normalizedRoutingRoutes') inRouting = true;
    if (inRouting || name === 'handleExecute' || name === 'handleInstanceChange') {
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

function preview(target: 'oauth' | 'apikey' | 'apiService', edited = false, instanceId = 'managed') {
  const noop = () => {};
  const events: unknown[] = [];
  const oauth = (id: string) => ({ id, tokens: { access_token: 'access', id_token: 'id', refresh_token: 'refresh' } });
  const accounts = [oauth('A'), oauth('B'), { id: 'provider', auth_mode: 'apikey' }];
  const routes = [{ id: 'route', enabled: true, namespace: 'custom', providerAccountId: 'provider' }];
  const selectedInstance = { id: instanceId, bindAccountId: 'A', modelRouting: routing.buildCodexModelRoutingValue(true, routes) };
  const current = { experimental_model_catalog_enabled: false, experimental_model_catalog_models: [] };
  const ctx: Record<string, unknown> = {
    ...binding, ...routing, isStandardCodexOAuthAccount, accounts, selectedInstance, instanceId,
    mode: target === 'apiService' ? target : 'account', currentAccount: accounts[0],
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
    syncExperimentalModelsWithRouting: (m: unknown) => m, t: (key: string) => key, busy: false, checkingConfig: false,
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
  return { events, ...run.runInNewContext(ctx) };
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
  assert.deepEqual(dialog.events, [['save', 'B', 'changed']]);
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
