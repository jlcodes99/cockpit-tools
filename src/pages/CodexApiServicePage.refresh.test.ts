import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import vm from 'node:vm';
import ts from 'typescript';
import { deferred, loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';
import { formatPriceDraftValue } from '../utils/codexModelPricingDraft';
import { parseModelAliasText, serializeModelAliases } from '../utils/codexServiceModelAliases';
import { parseModelRuleText } from '../utils/codexApiKeyModelRules';
import { isCodexLaunchUnconfirmed } from '../utils/codexLaunchConfirmation';
import { parseContextWindowDrafts } from '../utils/codexModelContextWindows';
import { isCodexAgentIdentityAccount, isCodexApiKeyAccount, isCodexPendingOAuthAccount, isCodexWebSessionAccount } from '../types/codex';

const pendingLaunch = 'CODEX_START_CONFIRMATION_UNCERTAIN:{"beforePids":[41]}';

// Exercise production draft declarations, refresh effects and save handlers using one hook scheduler.
function controller() {
  const file = ts.createSourceFile('page.tsx', readFileSync(new URL('./CodexApiServicePage.tsx', import.meta.url), 'utf8'), ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
  const owner = file.statements.find((node): node is ts.FunctionDeclaration => ts.isFunctionDeclaration(node) && node.name?.text === 'useCodexApiServicePageController');
  assert.ok(owner?.body);
  const values = new Set([
    'state', 'stateRequestSeqRef', 'stateReadsInFlightRef', 'setState', 'collection', 'busy', 'error', 'notice', 'routingSaving', 'portInput', 'proxyInput', 'apiKeyDrafts',
    'modelAliasesText', 'excludedModelsText', 'accountModelRuleError', 'accountModelRulesOpen', 'accountModelRuleDrafts',
    'mappingMemberAccounts', 'accountModelMappingDrafts', 'accountModelMappingError', 'accountModelMappingsOpen',
    'accountModelRuleSelected', 'accountModelRuleBulkText', 'pricingModalOpen', 'pricingDrafts', 'pricingError',
    'pricingRepriceProgress', 'timeoutsModalOpen', 'timeoutDrafts', 'timeoutsError', 'receiveTimeoutError', 'selectedTimeoutPresetId',
    'timeoutPresetNameDraft', 'sessionIdentityMappingEnabledDraft', 'sessionAffinityDraft', 'sessionAffinityTtlDraft',
    'responsesWebsocketsEnabledDraft', 'maxRetryCredentialsDraft', 'maxRetryIntervalDraft', 'disableCoolingDraft',
    'immediateSseResponseDraft', 'maxConcurrentImageRequestsDraft', 'maxAccountConcurrencyDraft', 'accountConcurrencyWaitDraft',
    'filteredStatsResult', 'filteredStatsWindow', 'statsRangeError', 'requestLogError', 'requestLogRefreshNonce',
    'statsDetailsRefreshing', 'statsRequestSeqRef',
    'activating',
  ]);
  const actions = new Set([
    'reloadState', 'runAction', 'runModalAction', 'handleSavePort', 'handleSaveProxy', 'handleSaveApiKeyLabel', 'handleSaveModelRules',
    'resetAccountModelRuleDraftsFromCollection', 'handleOpenAccountModelRules', 'handleCloseAccountModelRules',
    'handleSaveAccountModelRules', 'handleOpenPricingModal', 'updatePricingDraft', 'handleSaveModelPricings',
    'resetAccountModelMappingDrafts', 'handleOpenAccountModelMappings', 'updateAccountModelMappingDraft',
    'handleSaveAccountModelMappings',
    'handleSaveRoutingOptions', 'updateTimeoutDraft', 'parseTimeoutDraftPayload', 'handleSaveTimeouts', 'applyTimeoutPreset',
    'handleRefreshStatsDetails',
    'handleActivateService',
  ]);
  const names: string[] = [];
  function bindings(node: ts.BindingName): string[] {
    return ts.isIdentifier(node) ? [node.text] : node.elements.flatMap((element) => ts.isBindingElement(element) ? bindings(element.name) : []);
  }
  const statements = owner.body.statements.filter((node) => {
    if (ts.isVariableStatement(node)) {
      const found = node.declarationList.declarations.flatMap((decl) => bindings(decl.name));
      if (found.some((name) => values.has(name) || actions.has(name) || name === 'openTimeoutSettings')) {
        names.push(...found); return true;
      }
    }
    // Including reset effects makes a reintroduced background-reset effect fail these tests.
    if (!ts.isExpressionStatement(node) || !ts.isCallExpression(node.expression)
        || node.expression.expression.getText(file) !== 'useEffect') return false;
    const effect = node.expression.arguments[0].getText(file);
    return /set(ApiKeyDrafts|ModelAliasesText|ExcludedModelsText|AccountModelRuleDrafts|TimeoutDrafts|PricingDrafts|FilteredStatsWindow)\(/.test(effect)
      || (effect.includes('state?.refreshingAccounts') && effect.includes('reloadState()'));
  });
  const helpers = file.statements.filter((node) => ts.isFunctionDeclaration(node) && node.pos < owner.pos).map((node) => node.getText(file)).join('\n');
  const h = loadHookModule(new URL('../hooks/useRefreshSafeDraft.ts', import.meta.url), {});
  const navigation = loadHookModule(new URL('../hooks/useCodexTimeoutSettingsNavigation.ts', import.meta.url), { react: h.hooks });
  let server: any = { collection: {
    port: 8317, upstreamProxyUrl: 'http://saved.invalid', apiKeys: [{ id: 'a', label: 'A' }, { id: 'b', label: 'B' }],
    modelAliases: [], excludedModels: [], accountModelRules: [{ accountId: 'account', excludedModels: ['old'] }],
    sessionAffinityTtlMs: 3600000, maxRetryCredentials: 1, timeouts: {}, activeTimeoutPresetId: 'long_wait', timeoutPresets: [],
  } };
  let failure = false;
  let activationError: unknown;
  let pendingStateRead: ReturnType<typeof deferred<any>> | undefined;
  const calls: Array<{ method: string; args: any[] }> = [];
  const statsQueries: Array<ReturnType<typeof deferred<any>> & { startAt: number; endAt: number }> = [];
  const timers = new Map<number, () => void>();
  const intervals = new Map<number, () => void>();
  const pollErrors: unknown[] = [];
  let timerId = 0;
  let stateReads = 0;
  const service = new Proxy({}, { get(_target, method: string) { return async (...args: any[]) => {
    if (method === 'getCodexLocalAccessState') {
      stateReads += 1;
      const pending = pendingStateRead;
      pendingStateRead = undefined;
      return pending ? pending.promise : structuredClone(server);
    }
    if (method === 'activateCodexLocalAccess' && activationError) {
      calls.push({ method, args });
      throw activationError;
    }
    if (method === 'queryCodexLocalAccessStats') {
      const result = deferred<any>();
      statsQueries.push({ ...result, startAt: args[0], endAt: args[1] });
      return result.promise;
    }
    calls.push({ method, args }); if (failure) throw new Error('save failed');
    if (method.endsWith('Port')) server.collection.port = args[0];
    if (method.endsWith('UpstreamProxyConfig')) server.collection.upstreamProxyUrl = args[0];
    if (method.endsWith('ApiKey')) server.collection.apiKeys.find((key: any) => key.id === args[0]).label = args[1].label;
    if (method.endsWith('RoutingOptions')) Object.assign(server.collection, args[0]);
    if (method.endsWith('AccountModelRules')) server.collection.accountModelRules = args[0];
    if (method.endsWith('Timeouts')) server.collection.timeouts = args[0];
    if (method.endsWith('ModelPricings')) server.collection.modelPricings = args[0];
    return structuredClone(server);
  }; } });
  const context: any = {
    ...h.hooks, ...h.exports, useCodexTimeoutSettingsNavigation: navigation.exports.useCodexTimeoutSettingsNavigation,
    codexLocalAccessService: service, mountedRef: { current: true },
    memberAccounts: [{ id: 'account' }], pricingRepriceActive: false,
    isCodexAgentIdentityAccount, isCodexApiKeyAccount, isCodexPendingOAuthAccount, isCodexWebSessionAccount,
    parseContextWindowDrafts, fetchAccounts: async () => {},
    updateCodexAccountApiModelMappings: async (...args: any[]) => {
      calls.push({ method: 'updateCodexAccountApiModelMappings', args });
      if (failure) throw new Error('save failed');
    },
    modelPricingRows: [{ modelId: 'model', inputUsdPerMillion: 1, outputUsdPerMillion: 2, hasPreset: false, custom: false }],
    updateModelPricingDraft: (draft: object, field: string, value: string) => ({ ...draft, [field]: value }),
    formatPriceDraftValue, parseModelAliasText, serializeModelAliases, parseModelRuleText,
    isCodexLaunchUnconfirmed, fetchCurrentAccount: async () => {}, refreshApiServiceCurrent: async () => {},
    statsTimeRange: { startAt: 20, endAt: 30 }, sampledStatsRevision: 0,
    console: { error(_message: string, error: unknown) { pollErrors.push(error); } },
    window: {
      setTimeout(callback: () => void) { timers.set(++timerId, callback); return timerId; },
      clearTimeout(id: number) { timers.delete(id); },
      setInterval(callback: () => void) { intervals.set(++timerId, callback); return timerId; },
      clearInterval(id: number) { intervals.delete(id); },
    },
    t: (key: string) => key, presentWindowsOperationError: () => false,
  };
  const source = `${helpers}\n(() => { ${statements.map((node) => node.getText(file)).join('\n')}\nreturn { ${names.join(',')} }; })`;
  const render = vm.runInNewContext(ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ES2022 } }).outputText, context);
  h.render(render);
  return { h, context, calls, read: () => h.flush(), async refresh() { await h.flush().reloadState(); return h.flush(); },
    change(patch: object) { Object.assign(server.collection, patch); }, fail(value: boolean) { failure = value; },
    delayStateRead() { pendingStateRead = deferred<any>(); return pendingStateRead; },
    stateReads: () => stateReads,
    firePoll() { for (const poll of intervals.values()) poll(); },
    pollErrors,
    failActivation(error: unknown) { activationError = error; },
    statsQueries, fireStatsTimer() { const pending = Array.from(timers.values()); timers.clear(); pending.forEach((callback) => callback()); },
  };
}

test('official-account notifications refresh accounts without duplicating the paired service-state read', () => {
  const file = ts.createSourceFile('page.tsx', readFileSync(new URL('./CodexApiServicePage.tsx', import.meta.url), 'utf8'), ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
  let listener: ts.Expression | undefined;
  function visit(node: ts.Node) {
    if (ts.isVariableDeclaration(node) && node.name.getText(file) === 'onChatgptPlanUpdated') {
      listener = node.initializer;
    }
    ts.forEachChild(node, visit);
  }
  visit(file);
  assert.ok(listener);
  const calls: string[] = [];
  const onAccountChanged = vm.runInNewContext(`(${listener.getText(file)})`, {
    fetchAccounts: () => calls.push('accounts'),
    reloadState: () => calls.push('service state'),
  });
  onAccountChanged();
  assert.deepEqual(calls, ['accounts']);
});

test('API service polling skips ticks while a state read is pending', async () => {
  const p = controller();
  p.change({ enabled: true });
  await p.refresh();
  const foreground = p.delayStateRead();
  const foregroundRefresh = p.read().reloadState();
  p.firePoll();
  assert.equal(p.stateReads(), 2);
  foreground.resolve({ collection: { enabled: true, port: 8317 }, preparing: true });
  await foregroundRefresh;
  p.read();

  const poll = p.delayStateRead();
  p.firePoll();
  p.firePoll();
  assert.equal(p.stateReads(), 3);

  const manual = p.delayStateRead();
  const refresh = p.read().reloadState();
  p.firePoll();
  assert.equal(p.stateReads(), 4);
  manual.resolve({ collection: { enabled: true, port: 9900 }, running: true });
  await refresh;
  poll.resolve({ collection: { enabled: true, port: 8317 }, preparing: true });
  await settlePromises();
  assert.equal(p.read().state.collection.port, 9900);
  p.firePoll();
  assert.equal(p.stateReads(), 4);
  p.h.unmount();
});

test('a failed status poll reports its error and allows the next tick', async () => {
  const p = controller();
  p.change({ enabled: true });
  await p.refresh();
  const poll = p.delayStateRead();
  p.firePoll();
  const failure = new Error('status read failed');
  poll.reject(failure);
  await settlePromises();
  assert.deepEqual(p.pollErrors, [failure]);
  p.firePoll();
  await settlePromises();
  assert.equal(p.stateReads(), 3);
  p.h.unmount();
});

test('API Service activation refreshes state and leaves pending client confirmation to the launch dialog', async () => {
  const p = controller();
  p.change({ enabled: true });
  await p.refresh();
  p.failActivation(new Error(pendingLaunch));
  p.change({ port: 9901 });
  p.context.presentWindowsOperationError = () => assert.fail('pending launch must not open a retry dialog');
  await p.read().handleActivateService();
  await settlePromises();
  assert.equal(p.read().state.collection.port, 9901);
  assert.equal(p.read().error, '');
  assert.equal(p.read().notice, '');
  assert.equal(p.read().activating, false);
  assert.equal(p.calls.filter(({ method }) => method === 'activateCodexLocalAccess').length, 1);
  p.h.unmount();
});

test('account overview API activation reveals the shared confirmation dialog without retrying the launch', async () => {
  const path = new URL('./useCodexAccountsLocalAccessController.tsx', import.meta.url);
  const source = ts.createSourceFile(path.pathname, readFileSync(path, 'utf8'), ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
  let callback = '';
  ts.forEachChild(source, function visit(node) {
    if (ts.isVariableDeclaration(node) && node.name.getText(source) === 'handleExecuteLocalAccessLaunchPreview'
        && node.initializer && ts.isCallExpression(node.initializer)) {
      callback = node.initializer.arguments[0].getText(source);
    }
    ts.forEachChild(node, visit);
  });
  assert.ok(callback);
  const compiled = ts.transpileModule(`globalThis.execute = ${callback};`, {
    compilerOptions: { target: ts.ScriptTarget.ES2022 },
  }).outputText;
  for (const instanceId of ['__default__', 'managed']) {
    const calls: string[] = [];
    const context: Record<string, any> = {
      isCodexLaunchUnconfirmed, launchPreviewInstanceId: instanceId,
      DEFAULT_CODEX_INSTANCE_ID: '__default__', CODEX_API_SERVICE_BIND_ID: '__api_service__',
      CODEX_LAUNCH_PREVIEW_API_SERVICE_CARD_KEY: 'service',
      persistCodexLaunchPreviewLastInstanceId() {},
      codexInstanceStore: { updateInstance: async () => { calls.push('bind'); } },
      handleActivateLocalAccess: async () => { calls.push('activate'); throw new Error(pendingLaunch); },
      setLocalAccessLaunchPreviewOpen: (open: boolean) => { assert.equal(open, false); calls.push('close-preview'); },
      reloadLocalAccessState: async () => { calls.push('read-state'); },
      presentWindowsOperationError: () => assert.fail('pending launch must not open a retry dialog'),
    };
    vm.runInNewContext(compiled, context);
    assert.equal(await context.execute(), false);
    assert.deepEqual(calls, instanceId === '__default__'
      ? ['activate', 'close-preview', 'read-state']
      : ['bind', 'activate', 'close-preview', 'read-state']);
  }
});

test('a manual refresh from a previous interval cannot replace a newer custom stats result', async () => {
  for (const fail of [false, true]) {
    const p = controller();
    const oldRefresh = p.read().handleRefreshStatsDetails();
    assert.equal(p.statsQueries[0].startAt, 20);
    p.context.statsTimeRange = { startAt: 10, endAt: 30 };
    p.read();
    p.fireStatsTimer();
    assert.equal(p.statsQueries[1].startAt, 10);
    const wideWindow = { totals: { cachedTokens: 2_800_000_000 } };
    p.statsQueries[1].resolve(wideWindow);
    await settlePromises();
    assert.equal(p.read().filteredStatsWindow, wideWindow);
    if (fail) p.statsQueries[0].reject(new Error('older range timed out'));
    else p.statsQueries[0].resolve({ totals: { cachedTokens: 241_600_000 } });
    await oldRefresh;
    assert.equal(p.read().filteredStatsWindow, wideWindow);
    assert.equal(p.read().statsRangeError, '');
    assert.equal(p.read().statsDetailsRefreshing, false);
    p.h.unmount();
  }
});

test('status refresh preserves port/proxy edits and independently hydrates untouched fields; saves use the draft', async () => {
  const p = controller(); await p.refresh();
  p.read().setPortInput('9000'); await p.refresh(); assert.equal(p.read().portInput, '9000');
  p.change({ upstreamProxyUrl: 'http://updated.invalid' }); await p.refresh();
  assert.equal(p.read().proxyInput, 'http://updated.invalid');
  p.read().setProxyInput('http://edited.invalid'); p.change({ port: 8318 }); await p.refresh();
  assert.equal(p.read().portInput, '9000'); assert.equal(p.read().proxyInput, 'http://edited.invalid');
  p.fail(true); await p.read().handleSavePort(); await p.refresh();
  assert.equal(p.read().portInput, '9000'); assert.match(p.read().error, /save failed/);
  p.fail(false); await p.read().handleSavePort(); await p.read().handleSaveProxy();
  assert.equal(p.calls[p.calls.length - 2].args[0], 9000);
  assert.equal(p.calls[p.calls.length - 1].args[0], 'http://edited.invalid'); p.h.unmount();
});

test('API Key label edits survive refresh, preserve other key updates and save the edited value', async () => {
  const p = controller(); await p.refresh();
  p.read().setApiKeyDrafts((drafts: object) => ({ ...drafts, a: 'Edited A' }));
  p.change({ apiKeys: [{ id: 'a', label: 'A' }, { id: 'b', label: 'Updated B' }, { id: 'c', label: 'New C' }] });
  await p.refresh(); assert.equal(p.read().apiKeyDrafts.a, 'Edited A');
  assert.equal(p.read().apiKeyDrafts.b, 'Updated B'); assert.equal(p.read().apiKeyDrafts.c, 'New C');
  p.fail(true); await p.read().handleSaveApiKeyLabel('a', 'A'); await p.refresh(); assert.equal(p.read().apiKeyDrafts.a, 'Edited A');
  p.fail(false); await p.read().handleSaveApiKeyLabel('a', 'A');
  assert.equal(p.calls[p.calls.length - 1].args[1].label, 'Edited A'); p.h.unmount();
});

test('unrelated and changed configuration refreshes preserve model rules and routing edits independently', async () => {
  const p = controller(); await p.refresh();
  p.read().setModelAliasesText('source => alias'); p.read().setExcludedModelsText('blocked');
  p.read().setSessionAffinityTtlDraft('120'); p.read().setSessionAffinityDraft(false);
  p.change({ modelAliases: [], excludedModels: [], sessionAffinityTtlMs: 1800000, maxRetryCredentials: 3 });
  await p.refresh(); assert.equal(p.read().modelAliasesText, 'source => alias'); assert.equal(p.read().excludedModelsText, 'blocked');
  assert.equal(p.read().sessionAffinityTtlDraft, '120'); assert.equal(p.read().sessionAffinityDraft, false);
  assert.equal(p.read().maxRetryCredentialsDraft, '3');
  await p.read().handleSaveRoutingOptions(); assert.equal(p.calls[p.calls.length - 1].args[0].sessionAffinityTtlMs, 120000);
  assert.equal(p.calls[p.calls.length - 1].args[0].sessionAffinity, false);
  await p.read().handleSaveModelRules(); assert.equal(p.calls[p.calls.length - 1].args[0][0].alias, 'alias');
  assert.equal(p.calls[p.calls.length - 1].args[1][0], 'blocked'); p.h.unmount();
});

test('account model rules retain draft, bulk input and selection on refresh and failure, then reset on reopen', async () => {
  const p = controller(); await p.refresh(); p.read().handleOpenAccountModelRules();
  p.read().setAccountModelRuleDrafts({ account: 'edited' }); p.read().setAccountModelRuleSelected(new Set(['account']));
  p.read().setAccountModelRuleBulkText('bulk'); await p.refresh();
  assert.equal(p.read().accountModelRuleDrafts.account, 'edited'); assert.equal(p.read().accountModelRuleBulkText, 'bulk');
  assert.equal(p.read().accountModelRuleSelected.has('account'), true);
  p.fail(true); await p.read().handleSaveAccountModelRules(); await p.refresh();
  assert.equal(p.read().accountModelRulesOpen, true); assert.equal(p.read().accountModelRuleDrafts.account, 'edited');
  assert.equal(p.read().accountModelRuleError, 'save failed'); assert.equal(p.read().error, '');
  p.fail(false); await p.read().handleSaveAccountModelRules(); assert.equal(p.read().accountModelRulesOpen, false);
  assert.equal(p.calls[p.calls.length - 1].args[0][0].excludedModels[0], 'edited');
  p.change({ accountModelRules: [{ accountId: 'account', excludedModels: ['latest'] }] }); await p.refresh();
  p.read().handleOpenAccountModelRules(); assert.equal(p.read().accountModelRuleDrafts.account, 'latest');
  assert.equal(p.read().accountModelRuleSelected.size, 0); p.h.unmount();
});

test('OAuth member mappings save only edited accounts and keep failed edits in the dialog', async () => {
  const p = controller();
  p.context.memberAccounts = [
    { id: 'oauth', tokens: { access_token: 'synthetic' } },
    { id: 'relay', auth_mode: 'apikey' },
    { id: 'web', token_source_mode: 'chatgpt_web_session' },
  ];
  await p.refresh();
  p.read().handleOpenAccountModelMappings();
  assert.deepEqual(Array.from(p.read().mappingMemberAccounts, (account: any) => account.id), ['oauth', 'relay']);
  p.read().updateAccountModelMappingDraft('oauth', 0, 'clientModel', 'friendly-model');
  p.read().updateAccountModelMappingDraft('oauth', 0, 'upstreamModel', 'gpt-5.6-sol');
  p.fail(true);
  await p.read().handleSaveAccountModelMappings();
  assert.equal(p.read().accountModelMappingsOpen, true);
  assert.equal(p.read().accountModelMappingError, 'save failed');
  assert.equal(p.read().accountModelMappingDrafts.oauth[0].clientModel, 'friendly-model');
  assert.equal(p.read().error, '');
  p.fail(false);
  await p.read().handleSaveAccountModelMappings();
  assert.equal(p.read().accountModelMappingsOpen, false);
  assert.equal(p.read().accountModelMappingError, '');
  const saves = p.calls.filter(({ method }) => method === 'updateCodexAccountApiModelMappings');
  assert.deepEqual(saves.map(({ args }) => args[0]), ['oauth', 'oauth']);
  assert.equal(saves[1].args[1][0].upstream_model, 'gpt-5.6-sol');
  p.h.unmount();
});

test('price edits and validation errors survive refreshed model objects; save and reopen use correct values', async () => {
  const p = controller(); await p.refresh(); p.read().handleOpenPricingModal();
  p.read().updatePricingDraft('model', 'inputUsdPerMillion', 'invalid'); await p.read().handleSaveModelPricings();
  const error = p.read().pricingError; assert.ok(error);
  p.context.modelPricingRows = structuredClone(p.context.modelPricingRows); await p.refresh();
  assert.equal(p.read().pricingModalOpen, true); assert.equal(p.read().pricingDrafts[0].inputUsdPerMillion, 'invalid');
  assert.equal(p.read().pricingError, error);
  p.read().updatePricingDraft('model', 'inputUsdPerMillion', '9');
  p.fail(true); await p.read().handleSaveModelPricings(); await p.refresh();
  assert.equal(p.read().pricingModalOpen, true); assert.equal(p.read().pricingDrafts[0].inputUsdPerMillion, '9');
  assert.equal(p.read().pricingError, 'save failed'); assert.equal(p.read().error, '');
  p.fail(false); await p.read().handleSaveModelPricings(); assert.equal(p.calls[p.calls.length - 1].args[0][0].inputUsdPerMillion, 9);
  assert.equal(p.read().pricingDrafts[0].custom, true);
  p.read().setPricingModalOpen(false); p.h.flush(); p.context.modelPricingRows[0].inputUsdPerMillion = 7;
  p.read().handleOpenPricingModal(); assert.equal(p.read().pricingDrafts[0].inputUsdPerMillion, '7');
  assert.equal(p.read().pricingError, ''); p.h.unmount();
});

test('Fast and Ultrafast long rates save independently, including an explicit zero and a derived rate', async () => {
  const p = controller(); await p.refresh(); p.read().handleOpenPricingModal();
  p.read().updatePricingDraft('model', 'longContextThresholdTokens', '272000');
  p.read().updatePricingDraft('model', 'fastLongCachedInput', '0');
  p.read().updatePricingDraft('model', 'ultrafastLongOutput', '18');
  await p.read().handleSaveModelPricings();
  const saved = p.calls[p.calls.length - 1]?.args[0][0];
  assert.deepEqual(structuredClone(saved.fastLongOverride), { input: null, cachedInput: 0, output: null });
  assert.deepEqual(structuredClone(saved.ultrafastLongOverride), { input: null, cachedInput: null, output: 18 });
  p.read().setPricingModalOpen(false); p.h.flush();
  Object.assign(p.context.modelPricingRows[0], saved);
  p.read().handleOpenPricingModal();
  assert.equal(p.read().pricingDrafts[0].fastLongCachedInput, '0');
  assert.equal(p.read().pricingDrafts[0].ultrafastLongOutput, '18');
  assert.equal(p.read().pricingDrafts[0].ultrafastLongInput, '');
  p.h.unmount();
});

test('timeout drafts and selected presets survive refresh and failed save; reopen hydrates latest timeouts', async () => {
  const p = controller(); await p.refresh(); p.read().openTimeoutSettings();
  p.read().updateTimeoutDraft('sidecarStreamOpenTimeoutMs', 'invalid'); await p.read().handleSaveTimeouts();
  const error = p.read().timeoutsError; assert.ok(error);
  p.read().setSelectedTimeoutPresetId('custom'); await p.refresh();
  assert.equal(p.read().timeoutDrafts.sidecarStreamOpenTimeoutMs, 'invalid');
  assert.equal(p.read().timeoutsError, error); assert.equal(p.read().selectedTimeoutPresetId, 'custom');
  p.read().updateTimeoutDraft('sidecarStreamOpenTimeoutMs', '25'); p.fail(true);
  await p.read().handleSaveTimeouts(); await p.refresh();
  assert.equal(p.read().timeoutsModalOpen, true); assert.equal(p.read().timeoutDrafts.sidecarStreamOpenTimeoutMs, '25');
  assert.equal(p.read().timeoutsError, 'save failed'); assert.equal(p.read().error, '');
  p.fail(false); await p.read().handleSaveTimeouts(); assert.equal(p.read().timeoutsModalOpen, false);
  assert.equal(p.calls[p.calls.length - 1].args[0].sidecarStreamOpenTimeoutMs, 25000);
  p.change({ timeouts: { sidecarStreamOpenTimeoutMs: 45000 }, activeTimeoutPresetId: 'short_wait' }); await p.refresh();
  p.read().openTimeoutSettings(); assert.equal(p.read().timeoutDrafts.sidecarStreamOpenTimeoutMs, '45');
  assert.equal(p.read().selectedTimeoutPresetId, 'short_wait'); assert.equal(p.read().timeoutsError, ''); p.h.unmount();
});

test('built-in wait presets save the current long defaults and the original short values', async () => {
  const p = controller();
  await p.refresh();

  const fields = [
    'sidecarStreamOpenTimeoutMs', 'sidecarStreamIdleTimeoutMs',
    'upstreamSendRetryAttempts', 'upstreamSendRetryBaseDelayMs', 'upstreamSendRetryMaxDelayMs',
    'singleAccountStatusRetryAttempts', 'singleAccountStatusRetryBaseDelayMs',
    'singleAccountStatusRetryMaxDelayMs', 'sidecarStreamingBootstrapRetries',
  ];
  for (const [preset, expected] of [
    ['long_wait', [120000, 300000, 4, 500, 5000, 3, 1000, 5000, 2]],
    ['short_wait', [10000, 60000, 3, 200, 1200, 2, 300, 1500, 1]],
  ] as const) {
    p.read().openTimeoutSettings();
    p.read().applyTimeoutPreset(preset);
    await p.read().handleSaveTimeouts();
    const [saved, presetId] = p.calls[p.calls.length - 1].args;
    assert.equal(presetId, preset);
    assert.deepEqual(fields.map((field) => saved[field]), expected);
  }

  p.h.unmount();
});

test('image header timeout defaults to ten minutes and preserves a saved shorter wait', async () => {
  const p = controller();
  await p.refresh();
  p.read().openTimeoutSettings();
  assert.equal(p.read().timeoutDrafts.sidecarImageStreamOpenTimeoutMs, '600');
  assert.equal(p.read().timeoutDrafts.sidecarStreamOpenTimeoutMs, '120');
  await p.read().handleSaveTimeouts();
  assert.equal(p.calls[p.calls.length - 1].args[0].sidecarImageStreamOpenTimeoutMs, 600_000);

  p.change({ timeouts: { sidecarImageStreamOpenTimeoutMs: 60_000 } });
  await p.refresh();
  p.read().openTimeoutSettings();
  assert.equal(p.read().timeoutDrafts.sidecarImageStreamOpenTimeoutMs, '60');
  await p.read().handleSaveTimeouts();
  assert.equal(p.calls[p.calls.length - 1].args[0].sidecarImageStreamOpenTimeoutMs, 60_000);
  p.h.unmount();
});

test('receive timeout settings preserve legacy connect and millisecond precision on save', async () => {
  const p = controller();
  p.change({ timeouts: {
    legacyRequestReadTimeoutMs: 180_500,
    legacyUpstreamConnectTimeoutMs: 91_250,
    websocketFragmentTimeoutMs: 90_125,
  } });
  await p.refresh();
  p.read().openTimeoutSettings();
  assert.equal(p.read().timeoutDrafts.legacyRequestReadTimeoutMs, '180.5');
  assert.equal(p.read().timeoutDrafts.websocketFragmentTimeoutMs, '90.125');
  p.read().updateTimeoutDraft('websocketFragmentTimeoutMs', '600.001');
  const callCount = p.calls.length;
  await p.read().handleSaveTimeouts();
  assert.equal(p.calls.length, callCount);
  assert.equal(p.read().timeoutsModalOpen, true);
  p.read().updateTimeoutDraft('websocketFragmentTimeoutMs', '300');
  await p.read().handleSaveTimeouts();
  const [payload] = p.calls[p.calls.length - 1].args;
  assert.equal(payload.legacyRequestReadTimeoutMs, 180_500);
  assert.equal(payload.legacyUpstreamConnectTimeoutMs, 91_250);
  assert.equal(payload.websocketFragmentTimeoutMs, 300_000);
  p.h.unmount();
});

test('usage from the previous end date is hidden while a new range loads', async () => {
  const p = controller();
  p.fireStatsTimer();
  const previous = { totals: { requestCount: 3, inputText: { characters: 30, measuredRequests: 1 } } };
  p.statsQueries[0].resolve(previous);
  await settlePromises();
  assert.equal(p.read().filteredStatsWindow, previous);

  p.context.statsTimeRange = { startAt: 20, endAt: 40 };
  assert.equal(p.read().filteredStatsWindow, null);
  p.fireStatsTimer();
  const current = { totals: { requestCount: 4, inputText: { characters: 50, measuredRequests: 2 } } };
  p.statsQueries[1].resolve(current);
  await settlePromises();
  assert.equal(p.read().filteredStatsWindow, current);
  p.h.unmount();
});
