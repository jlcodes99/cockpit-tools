import { guideAdded, guideUsed } from '../components/account-guide/model';
import assert from 'node:assert/strict';
import test, { type TestContext } from 'node:test';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';
import ts from 'typescript';
import { requestCodexOpenAddAccount, takePendingCodexOpenAddAccountRequest } from '../utils/codexAddAccountRequest';
import { isCodexLaunchUnconfirmed } from '../utils/codexLaunchConfirmation';
import { isCodexLaunchCancelled } from '../utils/codexLaunchCancellation';
import { shouldDispatchSwitchedCli } from '../utils/codexLaunchProgress';
import { CODEX_API_SERVICE_BIND_ID } from '../types/instance';
import { oauthProxyUseAfterStart, oauthStartProxyArgs } from '../utils/codexOAuthReauthProxy';
import { CodexSwitchAccountError, normalizeCodexSwitchError } from '../utils/codexSwitchAuthFailure';
import { deferred, settlePromises } from '../../tests/helpers/reactHookHarness';

// Exercise the handlers on both sides of the cross-page request. The DOM,
// account store and Tauri command boundaries are simulated in memory.
function handlers(path: string, names: string[]) {
  const url = new URL(path, import.meta.url);
  const source = ts.createSourceFile(path, readFileSync(url, 'utf8'), ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
  const scripts = new Map<string, vm.Script>();
  ts.forEachChild(source, function visit(node) {
    if (ts.isVariableDeclaration(node) && node.initializer && names.includes(node.name.getText(source))) {
      let expression = node.initializer;
      if (ts.isCallExpression(expression) && expression.expression.getText(source) === 'useCallback') {
        expression = expression.arguments[0];
      }
      const code = ts.transpileModule('(' + expression.getText(source) + ')', {
        compilerOptions: { target: ts.ScriptTarget.ES2022 },
      }).outputText;
      scripts.set(node.name.getText(source), new vm.Script(code));
    }
    ts.forEachChild(node, visit);
  });
  return (name: string, context: object) => scripts.get(name)!.runInNewContext(context);
}

const progress = handlers('../components/CodexInstanceLaunchProgressModal.tsx', [
  'reauthorizeAccount', 'continueInstanceLaunch', 'retryLaunch',
]);
const switchOnly = handlers('../components/CodexSwitchProgressModal.tsx', ['handleReauthorize', 'retrySwitch']);
const base = handlers('./useCodexAccountsBaseController.tsx', ['openFromRequest', 'openCodexAddModal']);
const oauth = handlers('./useCodexAccountsOAuthController.ts', [
  'resolveCompletedOauthAccount', 'cancelOauthSession',
  'completeOauthSuccess', 'prepareOauthUrl', 'handleOpenOauthIncognitoWindow', 'handleStartDeviceAuth',
]);
const manager = handlers('../components/InstancesManager.tsx', ['handleTransferredLaunch']);
const instancesPage = handlers('./CodexInstancesPage.tsx', ['handleInstanceStarted']);

test('a failed WebView startup can only report an error to its own open login', async () => {
  for (const outcome of ['replaced', 'closed', 'changed-tab', 'current']) {
    const opening = deferred<void>();
    const errors: string[] = [];
    const login = { current: 'first' };
    const modal = { current: true };
    const tab = { current: 'oauth' };
    const open = oauth('handleOpenOauthIncognitoWindow', {
      oauthLoginIdRef: login, showAddModalRef: modal, addTabRef: tab, oauthUrl: 'https://example.invalid', oauthMethod: 'browser',
      codexService: { openCodexOAuthIncognitoWindow: () => opening.promise },
      setAddStatus() {}, setAddMessage: (text: string) => { if (text) errors.push(text); },
      describeOauthProxyError: () => 'failed', t: () => 'OAuth',
    });
    const task = open();
    if (outcome === 'replaced') login.current = 'next';
    if (outcome === 'closed') modal.current = false;
    if (outcome === 'changed-tab') tab.current = 'device';
    opening.reject(new Error('failed'));
    await task;
    assert.deepEqual(errors, outcome === 'current' ? ['OAuth: failed'] : [], outcome);
  }
});

test('device authorization keeps the chosen proxy and does not start with an empty selection', async () => {
  const noop = () => {};
  for (const mode of ['explicit', 'account', 'missing', 'default']) {
    const calls: unknown[][] = [];
    const errors: string[] = [];
    const id = { current: null };
    const ctx = {
      oauthStartProxyArgs, oauthProxyUseAfterStart, reauthProxyDefault: false,
      oauthProxyEnabled: mode !== 'default', oauthProxyInput: mode === 'explicit' ? ' http://proxy.invalid:8888 ' : '',
      oauthAttemptTargetRef: { current: 'account' },
      oauthProxyUsesAccountExit: mode === 'account', reauthTargetAccountId: 'account', oauthProxySupported: true,
      oauthMethod: 'browser', oauthCompletingRef: { current: false }, deviceAuthStarting: false,
      oauthProxyChanging: { current: false }, oauthAttemptSeqRef: { current: 0 }, oauthLoginIdRef: id,
      oauthStartTask: { current: null }, oauthActiveRef: { current: false }, oauthCancelLoginId: { current: null },
      showAddModalRef: { current: true }, addTabRef: { current: 'oauth' },
      setOauthMethod: noop, setDeviceAuthStarting: noop, setDeviceAuthError: (error: string) => { if (error) errors.push(error); },
      setOauthProxyFieldError: (error: string) => errors.push(error), t: (s: string) => s,
      setOauthPrepareError: noop, setOauthUrl: noop, setOauthProxyEnabled: noop, setOauthProxyReady: noop,
      setOauthProxyUsesAccountExit: noop, setOauthProxyExitLabel: noop, setDeviceAuthInfo: noop,
      setDeviceCodeCopied: noop, setAddStatus: noop, setAddMessage: noop, setOauthSessionRevision: noop,
      codexService: { startCodexDeviceAuth: async (...args: unknown[]) => {
        calls.push(args);
        return { loginId: 'device', proxy: mode === 'default' ? null : { source: mode, summary: { protocol: 'HTTP' } } };
      } },
    };
    await oauth('handleStartDeviceAuth', ctx)();
    assert.deepEqual(calls, mode === 'missing' ? [] : [[mode === 'explicit' ? 'http://proxy.invalid:8888' : undefined,
      mode === 'account' ? 'account' : undefined]]);
    assert.equal(id.current, mode === 'missing' ? null : 'device');
    assert.deepEqual(errors, mode === 'missing' ? ['codex.oauthProxy.required'] : []);
  }
});

test('an unresolved browser capability cannot start a direct Codex reauthorization', async () => {
  const noop = () => {};
  const starts: unknown[][] = [];
  const ctx = {
    showAddModalRef: { current: true }, addTabRef: { current: 'oauth' },
    reauthTargetAccountId: 'account', oauthProxySupported: null as boolean | null,
    oauthActiveRef: { current: false }, oauthProxyChanging: { current: false },
    oauthStartTask: { current: null as Promise<void> | null }, oauthCancelLoginId: { current: null },
    oauthLoginIdRef: { current: null }, oauthAttemptSeqRef: { current: 0 },
    oauthAttemptTargetRef: { current: '' },
    oauthProxyEnabled: false, oauthProxyInput: '', oauthProxyUsesAccountExit: false,
    oauthStartProxyArgs, oauthProxyUseAfterStart,
    setOauthPrepareError: noop, setOauthPortInUse: noop, setOauthTimeoutInfo: noop,
    setOauthCallbackInput: noop, setOauthCallbackSubmitting: noop, setOauthCallbackError: noop,
    setOauthRetryAction: noop, setOauthSessionRevision: noop, setOauthUrl: noop,
    setOauthProxyEnabled: noop, setOauthProxyUsesAccountExit: noop, setOauthProxyExitLabel: noop,
    codexService: { startCodexOAuthLogin: async (...args: unknown[]) => {
      starts.push(args);
      return { loginId:'example', authUrl:'https://example.invalid' };
    } },
  };
  oauth('prepareOauthUrl', ctx)();
  assert.equal(starts.length, 0);
  assert.equal(ctx.oauthActiveRef.current, false);
  ctx.oauthProxySupported = true;
  ctx.oauthProxyEnabled = true;
  ctx.oauthProxyUsesAccountExit = true;
  oauth('prepareOauthUrl', ctx)();
  await ctx.oauthStartTask.current;
  assert.deepEqual(starts, [[undefined, 'account']]);
});

test('failed cancellation keeps the previous login visible to retry without cancelling a newer login', async () => {
  const attempt = deferred<void>();
  const calls: string[] = [];
  let visibleError: string | null = null;
  const ctx = {
    oauthCancelTask: { current: null }, oauthCancelLoginId: { current: null },
    oauthLoginIdRef: { current: 'next' }, oauthCompletedAccountRef: { current: null },
    setOauthCancelError: (message: string | null) => { visibleError = message; },
    setOauthSessionRevision: () => {},
    codexService: { cancelCodexOAuthLogin: async (loginId: string) => {
      calls.push(loginId);
      if (calls.length === 1) await attempt.promise;
    } },
  };
  const cancel = oauth('cancelOauthSession', ctx);
  const pending = cancel('previous', 'tab_changed');
  assert.equal(cancel('previous', 'modal_closed'), pending);
  attempt.reject(new Error('cancel failed'));
  await assert.rejects(pending, /cancel failed/);
  await settlePromises();
  assert.equal(ctx.oauthCancelLoginId.current, 'previous');
  assert.equal(visibleError, 'Error: cancel failed');
  await cancel('previous', 'proxy_changed');
  assert.equal(ctx.oauthCancelLoginId.current, null);
  assert.equal(visibleError, null);
  assert.equal(ctx.oauthLoginIdRef.current, 'next');
  assert.deepEqual(calls, ['previous', 'previous']);
});

test('a callback cannot complete an earlier login for a newly selected reauthorization target', async () => {
  const exchange = deferred<{ id: string }>();
  const exchanges: unknown[][] = [];
  const ctx = {
    oauthAttemptTargetRef: { current: 'original-account' },
    currentReauthTargetRef: { current: 'replacement-account' },
    oauthCompletedAccountRef: { current: null },
    oauthLoginIdRef: { current: 'original-login' },
    showAddModalRef: { current: true },
    addTabRef: { current: 'oauth' },
    codexService: { completeCodexOAuthLogin: (...args: unknown[]) => {
      exchanges.push(args);
      return exchange.promise;
    } },
  };
  const complete = oauth('resolveCompletedOauthAccount', ctx);
  assert.equal(await complete('original-login'), null);
  assert.deepEqual(exchanges, []);

  ctx.currentReauthTargetRef.current = 'original-account';
  const completion = complete('original-login');
  assert.deepEqual(exchanges, [['original-login', 'original-account']]);
  ctx.currentReauthTargetRef.current = 'replacement-account';
  exchange.resolve({ id: 'original-account' });
  assert.equal(await completion, null);
  assert.equal(ctx.oauthCompletedAccountRef.current, null);
});

async function retry(t: TestContext, state: object, onlySwitch = false, launchResult?: string | { launchMode: 'cli' }) {
  const noop = () => {};
  const window = new EventTarget();
  Object.defineProperty(globalThis, 'window', { configurable: true, value: window });
  t.after(() => { Reflect.deleteProperty(globalThis, 'window'); });
  const account = { id: 'authorized', token_generation: 42 };
  const events: any[] = [];
  const onInstanceStarted = instancesPage('handleInstanceStarted', {
    selectedTerminal: 'terminal', accountMap: new Map(), CODEX_PROVIDER_GATEWAY_BIND_PREFIX: '__provider_gateway__:',
    CODEX_API_SERVICE_BIND_ID: '__api_service__', t: (key: string) => key,
    codexInstanceService: {
      getCodexInstanceLaunchCommand: async (id: string) => {
        events.push(['get-command', id]);
        return { launchCommand: 'simulated' };
      },
    },
    setLaunchModal: (modal: { instanceId: string }) => events.push(['open-modal', modal.instanceId]),
  });
  window.addEventListener('codex:instance-launch-transferred', manager('handleTransferredLaunch', {
    onInstanceStarted, setMessage: (message: unknown) => events.push(['error', message]),
  }));
  const notification = deferred<void>();
  const oauthLoginIdRef = { current: 'login-id' };
  const store = {
    accounts: [account],
    switchAccount: async (...args: unknown[]) => {
      events.push(['switch', ...args]);
      if (typeof launchResult === 'string') throw normalizeCodexSwitchError(launchResult);
    },
  };
  const request = onlySwitch
    ? switchOnly('handleReauthorize', { state, authFailure: { accountId: account.id }, window, CustomEvent, setState: noop, requestCodexOpenAddAccount })
    : progress('reauthorizeAccount', { state, accountId: account.id, window, CustomEvent, setState: noop, requestCodexOpenAddAccount });
  request();
  const detail = takePendingCodexOpenAddAccountRequest();
  assert.equal(detail?.targetAccountId, account.id);
  const context: Record<string, any> = {
    guideAdded, guideUsed,
    EMPTY_CODEX_ACCOUNT_NOTE_FORM: {},
    setPendingOAuthEmailInput: (value: string) => { context.emailDraft = value; },
    setPendingOAuthNoteForm: (value: unknown) => { context.noteDraft = value; },
    window, CustomEvent, Error, isCodexLaunchUnconfirmed, shouldDispatchSwitchedCli,
    codexAccountsRef: { current: [account] }, explicitApiServiceChoiceRef: {},
    oauthAttemptSeqRef: { current: 1 }, addStatusRef: { current: 'idle' },
    oauthLoginIdRef, showAddModalRef: { current: true }, addTabRef: { current: 'oauth' },
    oauthCompletedAccountRef: {}, oauthActiveRef: {}, oauthCompletingRef: {},
    buildPendingOAuthNoteUpdate: () => ({}), oauthProxyEnabled: false,
    useCodexAccountStore: { getState: () => store },
    codexInstanceService: {
      startInstance: async (...args: unknown[]) => {
        events.push(['start', ...args]);
        if (typeof launchResult === 'string') throw launchResult;
        return { id: args[0], launchMode: launchResult?.launchMode ?? 'app', bindAccountId: account.id };
      },
      executeCodexInstanceLaunchCommand: async (id: string, _terminal: unknown, _custom: unknown, options: unknown) => {
        events.push(['terminal', id, options]);
      },
    },
    currentReauthTargetRef: { current: '' },
    setReauthTargetAccount: (target: typeof account) => {
      context.reauthTargetAccountId = target.id;
      context.currentReauthTargetRef.current = target.id;
    },
    emitAccountsChanged: () => notification.promise, t: (key: string) => key,
    setAddStatus: (value: string) => { context.status = context.addStatusRef.current = value; },
    setShowAddModal: (show: boolean) => { events.push(['show', show]); },
    resetAddModalState: () => { events.push(['reset', oauthLoginIdRef.current]); },
    setAddMessage: (message: string) => { context.message = message; }, oauthLog: noop, applyAccountSnapshot: noop, fetchAccounts: noop,
    fetchCurrentAccount: noop, reloadLocalAccessState: noop, rememberNewAccount: noop,
    setTimeout: (fn: () => void) => { context.autoClose = fn; }, openAddModal: noop,
  };
  for (const name of ['Switch', 'Instance', 'OAuthBinding']) {
    context['setReauthRetry' + name] = (next: unknown) => { context['reauthRetry' + name] = next; };
  }
  for (const name of [
    'AccountNotePausedForReauth', 'CodexAddTargetGroupId', 'ReauthEmailCopied', 'PendingOAuthFieldErrors',
    'PendingOAuthNoteModalOpen', 'PendingWebSessionImport', 'OauthUrl', 'OauthUrlCopied', 'OauthPrepareError',
    'OauthPortInUse', 'OauthTimeoutInfo', 'OauthCallbackInput', 'OauthCallbackSubmitting', 'OauthCallbackError',
    'OauthRetryAction', 'DeviceAuthInfo', 'DeviceAuthError', 'OauthMethod', 'DeviceCodeCopied',
  ]) context['set' + name] = noop;
  context.openCodexAddModal = base('openCodexAddModal', context);
  await base('openFromRequest', context)(detail);
  assert.equal(context.emailDraft, '');
  assert.equal(context.noteDraft, context.EMPTY_CODEX_ACCOUNT_NOTE_FORM);
  const pending = oauth('completeOauthSuccess', context)(account);
  await settlePromises();
  return {
    cancel: () => { oauthLoginIdRef.current = 'another-login'; },
    autoClose: (reopened: boolean) => {
      if (reopened) context.oauthAttemptSeqRef.current++;
      context.autoClose();
      return events.filter(entry => entry[0] === 'show');
    },
    message: () => context.message,
    finish: async () => {
      notification.resolve();
      await pending;
      await settlePromises();
      return { events: JSON.parse(JSON.stringify(events)), status: context.status };
    },
  };
}

test('OAuth retry on another instance carries the staged provider, CLI directory and speed', async (t) => {
  const pendingSwitch = { bindAccountId: '__provider_gateway__:source', launchMode: 'cli', appSpeed: 'fast', workingDir: '/project' };
  const flow = await retry(t, { instanceId: 'second', operation: 'instance-launch', pendingSwitch }, false, { launchMode: 'cli' });
  assert.deepEqual(await flow.finish(), { events: [
    ['start', 'second', { pendingSwitch }], ['terminal', 'second', { afterSwitch: true }],
  ], status: 'success' });
});

test('OAuth retry carries the chosen account for a normal desktop switch on another instance', async (t) => {
  const pendingSwitch = { bindAccountId: 'authorized', appSpeed: 'standard' };
  const flow = await retry(t, { instanceId: 'second', operation: 'instance-launch', pendingSwitch });
  assert.deepEqual((await flow.finish()).events, [['start', 'second', { pendingSwitch }]]);
  assert.deepEqual(flow.autoClose(false), [['show', false]]);
});

test('a completed login only closes its own dialog after the success delay', async (t) => {
  const flow = await retry(t, { instanceId: 'second', operation: 'instance-launch', pendingSwitch: { bindAccountId: 'authorized' } });
  await flow.finish();
  assert.deepEqual(flow.autoClose(true), []);
});

test('a canceled OAuth handoff does not launch the previously requested instance', async (t) => {
  const flow = await retry(t, { instanceId: 'second', operation: 'instance-launch', pendingSwitch: { bindAccountId: 'authorized' } });
  flow.cancel();
  assert.deepEqual((await flow.finish()).events, []);
});

test('default ACP retries the provider, without applying its OAuth credential generation to the provider', async (t) => {
  const flow = await retry(t, { instanceId: '__default__', accountId: 'provider', operation: 'switch-and-start', launchMode: 'cli' });
  assert.deepEqual((await flow.finish()).events, [
    ['switch', 'provider', { reconcileAfterSwitch: true, launchAfterSwitch: true, launchMode: 'cli' }],
    ['terminal', '__default__', { afterSwitch: true }],
  ]);
});

test('default OAuth switches still carry the new generation', async (t) => {
  const flow = await retry(t, { instanceId: '__default__', accountId: 'authorized', operation: 'switch-and-start' });
  assert.deepEqual((await flow.finish()).events, [
    ['switch', 'authorized', { reauthTokenGeneration: 42, reconcileAfterSwitch: true, launchAfterSwitch: true }],
  ]);
});

test('switch-only reauthorization keeps the API key target and does not dispatch a terminal', async (t) => {
  const flow = await retry(t, { accountId: 'provider', launchAfterSwitch: false, launchMode: 'cli' }, true);
  assert.deepEqual((await flow.finish()).events, [
    ['switch', 'provider', { reconcileAfterSwitch: true, launchAfterSwitch: false, launchMode: 'cli' }],
  ]);
});

test('an ordinary instance launch uses the existing binding without staging a switch', async (t) => {
  const flow = await retry(t, { instanceId: 'plain', operation: 'instance-launch' });
  assert.deepEqual((await flow.finish()).events, [['start', 'plain', null]]);
  assert.equal(flow.message(), 'codex.switchAuth.reauthorizedAndStartedInstance');
});

test('a plain CLI instance reopens its command dialog after OAuth without replaying start or executing a terminal', async (t) => {
  const flow = await retry(t, { instanceId: 'second', operation: 'instance-launch', accountId: CODEX_API_SERVICE_BIND_ID }, false, { launchMode: 'cli' });
  assert.deepEqual((await flow.finish()).events, [
    ['start', 'second', null], ['get-command', 'second'], ['open-modal', 'second'],
  ]);
  assert.equal(flow.message(), 'instances.messages.launchPrepared');
});

test('an API Service activation resumes the prepared CLI exactly once after reauthorization', async (t) => {
  const expectedSwitchBinding = CODEX_API_SERVICE_BIND_ID;
  const flow = await retry(t, { instanceId: 'second', operation: 'instance-launch', expectedSwitchBinding }, false, { launchMode: 'cli' });
  assert.deepEqual((await flow.finish()).events, [
    ['start', 'second', { expectedSwitchBinding }], ['terminal', 'second', { afterSwitch: true }],
  ]);
});

const unconfirmed = 'CODEX_START_CONFIRMATION_UNCERTAIN:{"beforePids":[101]}';

test('a delayed default launch after OAuth leaves confirmation to the launch dialog', async (t) => {
  const flow = await retry(t, { instanceId: '__default__', accountId: 'authorized', operation: 'switch-and-start' }, false, unconfirmed);
  const { events, status } = await flow.finish();
  assert.deepEqual(events, [
    ['switch', 'authorized', { reauthTokenGeneration: 42, reconcileAfterSwitch: true, launchAfterSwitch: true }],
    ['show', false], ['reset', null],
  ]);
  assert.equal(status, 'loading');
});

test('a delayed secondary launch after OAuth closes the login without replaying the switch', async (t) => {
  const pendingSwitch = { bindAccountId: 'authorized', appSpeed: 'standard' };
  const flow = await retry(t, { instanceId: 'second', operation: 'instance-launch', pendingSwitch }, false, unconfirmed);
  const { events, status } = await flow.finish();
  assert.deepEqual(events, [['start', 'second', { pendingSwitch }], ['show', false], ['reset', null]]);
  assert.equal(status, 'loading');
});

test('a real launch failure after OAuth remains visible and does not retry', async (t) => {
  const flow = await retry(t, { instanceId: 'second', operation: 'instance-launch' }, false, 'APP_PATH_NOT_FOUND:codex');
  assert.deepEqual(await flow.finish(), { events: [['start', 'second', null]], status: 'error' });
});

const overview = handlers('./useCodexAccountsAccessController.tsx', ['handleExecuteLaunchPreview', 'executeCodexAccountSwitch']);
const providers = handlers('../components/codex/CodexModelProviderManager.tsx', ['executeProviderLaunchPreview']);

function preview(instanceId: string, launchMode = 'cli', failure?: string) {
  const events: any[] = [];
  const notices: any[] = [];
  const noop = () => {};
  const account = { id: 'authorized', app_speed: 'fast' };
  const instances = [
    { id: instanceId, launchMode }, { id: 'other', launchMode: launchMode === 'cli' ? 'app' : 'cli' },
  ];
  const startInstance = async (id: string, options: any) => {
    events.push(['start', id, options.pendingSwitch ?? { expectedSwitchBinding: options.expectedSwitchBinding }]);
    if (failure) throw failure;
    return instances[0];
  };
  const switchAccount = async (id: string, options: any) => {
    events.push(['switch', id, options]);
    if (failure) throw normalizeCodexSwitchError(failure);
    return account;
  };
  const executeCodexInstanceLaunchCommand = async (id: string, _terminal: unknown, _custom: unknown, options: unknown) => {
    events.push(['terminal', id, options]);
  };
  const switchInstanceAccount = async (id: string, target: string, _speed: unknown, _mode: unknown, _dir: unknown, modelRouting: unknown) => {
    events.push(['bind', id, target, modelRouting]);
    return false;
  };
  const window = new EventTarget();
  window.addEventListener('codex:instance-launch-transferred', () => events.push(['transfer', instanceId]));
  const context: Record<string, any> = {
    guideAdded, guideUsed,
    window, CustomEvent, shouldDispatchSwitchedCli,
    activeLaunchPreviewAccount: account, launchPreviewInstanceId: instanceId, launchPreviewCliIntent: false,
    LOCAL_ENVIRONMENT_ID:'local', launchPreviewEnvironmentId:'local', useRemoteEnvironmentStore:{getState:()=>({activeEnvironmentId:'local'})},
    codexInstanceStore: { instances, fetchInstances: noop }, displayInstances: instances,
    DEFAULT_CODEX_INSTANCE_ID: '__default__', setLaunchPreviewAccount: noop, setSwitching: noop,
    persistCodexLaunchPreviewLastInstanceId: noop, isCodexApiKeyAccount: () => false,
    resolveCodexProviderBindAccountId: (item: any, fallback?: string) => fallback ?? item.id,
    codexInstanceService: { startInstance, switchInstanceAccount, executeCodexInstanceLaunchCommand },
    switchAccount, useCodexAccountStore: { getState: () => ({ switchAccount }) },
    isCodexLaunchCancelled, isCodexLaunchUnconfirmed, CodexSwitchAccountError,
    setMessage: noop, setLocalAccessLaunchCurrent: noop, maskAccountText: noop,
    resolveCodexAccountDisplayName: noop, t: (key: string) => key, performance, console: { info: noop },
    providerLaunchPreview: { instanceId, account: { id: 'provider' }, provider: { id: 'gateway' } },
    resolveCodexApiProviderPresetId: () => 'custom', resolveGatewayModeByWireApi: () => 'gateway',
    resolveProviderWireApi: () => 'chat', buildCodexProviderGatewayBindId: (id: string) => '__provider_gateway__:' + id,
    setNotice: (notice: any) => { if (notice) notices.push(notice.tone); }, parseServiceError: String,
    setProviderLaunchPreview: (state: unknown) => { context.providerLaunchPreview = state; },
    reloadCurrentAccount: noop, reloadLocalAccessState: noop, reloadCodexInstances: noop,
    setLastEnabledProviderId: noop, startCodexInstance: startInstance, executeCodexInstanceLaunchCommand, switchInstanceAccount,
    setRetryBusy: noop, setActionError: noop, retryBusy: false,
  };
  context.executeCodexAccountSwitch = overview('executeCodexAccountSwitch', context);
  return {
    launch: overview('handleExecuteLaunchPreview', context),
    provider: providers('executeProviderLaunchPreview', context),
    async retry(state: object, onlySwitch = false) {
      context.state = { instanceId, ...state };
      if (onlySwitch) return switchOnly('retrySwitch', context)();
      context.continueInstanceLaunch = progress('continueInstanceLaunch', context);
      await progress('retryLaunch', context)();
    },
    events: () => JSON.parse(JSON.stringify(events)), notices, closed: () => context.providerLaunchPreview === null,
  };
}

test('ordinary preview switches the default CLI and dispatches one terminal on each explicit launch and retry', async () => {
  const f = preview('__default__');
  await f.launch(true);
  const expected = [
    ['switch', 'authorized', { launchAfterSwitch: true, launchMode: 'cli' }],
    ['terminal', '__default__', { afterSwitch: true }],
  ];
  assert.deepEqual(f.events(), expected);
  await f.retry({ operation: 'switch-and-start', accountId: 'authorized', launchMode: 'cli' });
  assert.deepEqual(f.events(), [...expected, ...expected]);
});

test('ordinary CLI preview preserves the selected account and speed for an instance retry', async () => {
  const f = preview('second');
  await f.launch(true);
  const pendingSwitch = { bindAccountId: 'authorized', appSpeed: 'fast', launchMode: 'cli' };
  const expected = [['start', 'second', pendingSwitch], ['terminal', 'second', { afterSwitch: true }]];
  assert.deepEqual(f.events(), expected);
  await f.retry({ operation: 'instance-launch', pendingSwitch });
  assert.deepEqual(f.events(), [...expected, ...expected]);
});

test('CLI retry distinguishes activation from a direct launch of an instance bound to the same API Service', async () => {
  const expectedSwitchBinding = CODEX_API_SERVICE_BIND_ID;
  for (const id of ['__default__', 'second']) {
    const activation = preview(id);
    await activation.retry({ operation: 'instance-launch', expectedSwitchBinding });
    assert.deepEqual(activation.events(), [
      ['start', id, { expectedSwitchBinding }], ['terminal', id, { afterSwitch: true }],
    ]);
    const direct = preview(id);
    await direct.retry({ operation: 'instance-launch', accountId: expectedSwitchBinding });
    assert.deepEqual(direct.events(), [['start', id, {}], ['transfer', id]]);
    const desktop = preview(id, 'app');
    await desktop.retry({ operation: 'instance-launch', expectedSwitchBinding });
    assert.deepEqual(desktop.events(), [['start', id, { expectedSwitchBinding }], ['transfer', id]]);
  }
});

test('provider preview retains the gateway and CLI for the selected default or secondary instance', async () => {
  for (const id of ['__default__', 'second']) {
    const f = preview(id);
    await f.provider(true);
    assert.deepEqual(f.events(), [
      ['start', id, { bindAccountId: '__provider_gateway__:provider', launchMode: 'cli' }],
      ['terminal', id, { afterSwitch: true }],
    ]);
  }
});

test('switch-only and desktop previews do not dispatch a terminal', async () => {
  for (const id of ['__default__', 'second']) {
    for (const method of ['launch', 'provider'] as const) {
      const cli = preview(id);
      await cli[method](false);
      assert.deepEqual(cli.events().map(([name]: string[]) => name), [method === 'launch' && id === '__default__' ? 'switch' : 'bind']);
      const desktop = preview(id, 'app');
      await desktop[method](true);
      assert.deepEqual(desktop.events().map(([name]: string[]) => name), [method === 'launch' && id === '__default__' ? 'switch' : 'start']);
    }
  }
});

test('provider preview hands delayed Windows confirmation to progress without claiming success or failure', async () => {
  const f = preview('second', 'app', unconfirmed);
  await f.provider(true);
  assert.deepEqual(f.events(), [['start', 'second', { bindAccountId: '__provider_gateway__:provider' }]]);
  assert.equal(f.closed(), true);
  assert.deepEqual(f.notices, []);
});

const authRequired = 'CODEX_SWITCH_AUTH_REQUIRED:{"accountId":"authorized","message":"expired","reasonCode":"refresh_token_expired"}';

test('an interrupted default CLI switch dispatches only after the selected OAuth account is reauthorized', async (t) => {
  const f = preview('__default__', 'cli', authRequired);
  await f.launch(true);
  const [[, accountId, options]] = f.events();
  assert.equal(f.events().length, 1);
  const flow = await retry(t, { instanceId: '__default__', accountId, operation: 'switch-and-start', ...options });
  assert.deepEqual((await flow.finish()).events, [
    ['switch', 'authorized', { reauthTokenGeneration: 42, reconcileAfterSwitch: true, launchAfterSwitch: true, launchMode: 'cli' }],
    ['terminal', '__default__', { afterSwitch: true }],
  ]);
});

test('provider reauthorization restores the original CLI and gateway without opening an extra terminal', async (t) => {
  const f = preview('second', 'cli', authRequired);
  await f.provider(true);
  const [[, instanceId, pendingSwitch]] = f.events();
  assert.equal(f.events().length, 1);
  const flow = await retry(t, { instanceId, pendingSwitch, operation: 'instance-launch' });
  assert.deepEqual((await flow.finish()).events, [
    ['start', 'second', { pendingSwitch: { bindAccountId: '__provider_gateway__:provider', launchMode: 'cli' } }],
    ['terminal', 'second', { afterSwitch: true }],
  ]);
});

const modelRouting = {
  enabled: true, version: 1,
  routes: [{ id: 'route', namespace: 'extra', providerAccountId: 'provider', enabled: true, selectedModels: ['model'] }],
};

for (const launchAfterSwitch of [true, false]) {
  test(`default switch keeps draft routes on retry and OAuth (launch=${launchAfterSwitch})`, async (t) => {
    const f = preview('__default__', 'app');
    await f.launch(launchAfterSwitch, { modelRouting });
    const expected = ['switch', 'authorized', { launchAfterSwitch, modelRouting }];
    assert.deepEqual(f.events(), [expected]);
    const [[, accountId, options]] = f.events();
    const state = { instanceId: '__default__', accountId, operation: 'switch-and-start', ...options };
    await f.retry(state, !launchAfterSwitch);
    assert.deepEqual(f.events(), [expected, expected]);
    const flow = await retry(t, state, !launchAfterSwitch);
    assert.deepEqual((await flow.finish()).events, [
      ['switch', 'authorized', { launchAfterSwitch, modelRouting, reauthTokenGeneration: 42, reconcileAfterSwitch: true }],
    ]);
  });
}

test('secondary switches stage the route change with the new binding, including on OAuth recovery', async (t) => {
  const f = preview('second', 'app');
  const disabled = { enabled: false, version: 1, routes: [] };
  await f.launch(false, { modelRouting: disabled });
  assert.deepEqual(f.events(), [['bind', 'second', 'authorized', disabled]]);
  await f.launch(true, { modelRouting });
  const pendingSwitch = { bindAccountId: 'authorized', appSpeed: 'fast', modelRouting };
  assert.deepEqual(f.events()[1], ['start', 'second', pendingSwitch]);
  const flow = await retry(t, { instanceId: 'second', operation: 'instance-launch', pendingSwitch: f.events()[1][2] });
  assert.deepEqual((await flow.finish()).events, [['start', 'second', { pendingSwitch }]]);
});

for (const retryLaunchAfterSwitch of [true, false]) {
  test(`failed automatic switch retry preserves explicit launch=${retryLaunchAfterSwitch} when launchAfterSwitch is unset`, async (t) => {
    const f = preview('__default__', 'app');
    const state = { accountId: 'authorized', retryLaunchAfterSwitch };
    await f.retry(state, true);
    assert.deepEqual(f.events(), [['switch', 'authorized', { launchAfterSwitch: retryLaunchAfterSwitch }]]);
    const flow = await retry(t, state, true);
    assert.deepEqual((await flow.finish()).events, [
      ['switch', 'authorized', { reauthTokenGeneration: 42, reconcileAfterSwitch: true, launchAfterSwitch: retryLaunchAfterSwitch }],
    ]);
  });
}
