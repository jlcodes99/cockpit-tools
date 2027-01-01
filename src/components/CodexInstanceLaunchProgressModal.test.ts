import assert from 'node:assert/strict';
import test from 'node:test';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';
import { CODEX_API_SERVICE_BIND_ID, buildCodexProviderGatewayBindId } from '../types/instance';
import ts from 'typescript';
import { codexLaunchExcludedPids, isCodexLaunchUnconfirmed } from '../utils/codexLaunchConfirmation.ts';
import { codexCountryErrorKey, codexCountryErrorValues } from '../utils/codexProxyCountry';
import { codexLaunchCanEditProxy, codexLaunchErrorKey, mapCodexSwitchProgressToLaunch } from '../utils/codexLaunchProgress.ts';

// Execute the production event reducer without opening an application or dialog.
const source = ts.createSourceFile('modal.tsx', readFileSync(new URL('./CodexInstanceLaunchProgressModal.tsx', import.meta.url), 'utf8'), ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
let reducer = '';
let factory = '';
let desktopResumeWarning = '';
let retryDesktopResume = '';
let skipCandidate = '';
let progressEffect = '';
ts.forEachChild(source, function visit(node) {
  if (ts.isCallExpression(node) && node.expression.getText(source) === 'useEffect'
      && node.arguments[0].getText(source).includes('const handleWindowLaunchProgress')) {
    progressEffect = node.arguments[0].getText(source);
  }
  if (ts.isFunctionDeclaration(node) && node.name?.text === 'createState') factory = node.getText(source);
  if (ts.isFunctionDeclaration(node) && node.name?.text === 'isDesktopResumeWarning') desktopResumeWarning = node.getText(source);
  if (ts.isVariableDeclaration(node) && node.name.getText(source) === 'applyPayload') reducer = node.initializer!.getText(source);
  if (ts.isVariableDeclaration(node) && node.name.getText(source) === 'retryDesktopResume') retryDesktopResume = node.initializer!.getText(source);
  if (ts.isVariableDeclaration(node) && node.name.getText(source) === 'failedStepId') skipCandidate = node.initializer!.getText(source);
  ts.forEachChild(node, visit);
});
assert.ok(reducer && factory);
assert.ok(desktopResumeWarning, 'Missing production desktop resume warning helper');
const compiled = ts.transpileModule(`${desktopResumeWarning}\n${factory}\nglobalThis.applyPayload = ${reducer};`, { compilerOptions: { target: ts.ScriptTarget.ES2022 } }).outputText;

function harness() {
  let state: any = null;
  let actionError: unknown = 'old action error';
  const context: Record<string, any> = {
    disposed: false, buildCodexProviderGatewayBindId, STEP_IDS: ['checkInstance', 'writeProfile', 'checkProxyCountry', 'startClient'],
    setState(update: (previous: unknown) => unknown) { state = update(state); },
    setActionError(value: unknown) { actionError = value; }, setRetryBusy() {},
    proxyEnginePrerequisiteKey: () => null, presentProxyEnginePrerequisite() {},
    codexCountryErrorKey, codexCountryErrorValues, codexLaunchCanEditProxy, codexLaunchErrorKey, codexLaunchExcludedPids, isCodexLaunchUnconfirmed,
    parseCodexSwitchAuthFailure: () => null, t: (key: string) => key,
  };
  vm.runInNewContext(compiled, context);
  const send = (payload: Record<string, unknown>) => context.applyPayload({ instanceId: '__default__', ...payload });
  return { send, state: () => state, error: () => actionError, context, dismiss: () => { state = null; } };
}

test('cancelling a switch-and-start detaches its listener before a switch-only retry for the same account', () => {
  const h = harness();
  const window = new EventTarget();
  const listeners = new Map<string, (event: { payload: object }) => void>();
  Object.assign(h.context, {
    window, mapCodexSwitchProgressToLaunch, switchAndStartAccountId: { current: null },
    listen: async (name: string, callback: (event: { payload: object }) => void) => {
      listeners.set(name, callback);
      return () => listeners.delete(name);
    },
  });
  const install = ts.transpileModule('(' + progressEffect + ')()', { compilerOptions: { target: ts.ScriptTarget.ES2022 } });
  const dispose = vm.runInNewContext(install.outputText, h.context);
  const launchEvent = (type: string) => window.dispatchEvent(new CustomEvent('codex:instance-launch-progress', {
    detail: { type, instanceId: '__default__', operation: 'switch-and-start', accountId: 'B', source: 'switch-service' },
  }));
  const nativeStep = () => listeners.get('codex:switch-progress')!({
    payload: { accountId: 'B', step: 'credentials', stepStatus: 'running', progress: 14 },
  });
  launchEvent('start');
  nativeStep();
  assert.equal(h.state().progress, 14);
  launchEvent('cancelled');
  h.dismiss();
  window.dispatchEvent(new CustomEvent('codex-switch-progress', {
    detail: { type: 'start', accountId: 'B', launchAfterSwitch: false },
  }));
  nativeStep();
  assert.equal(h.state(), null);
  launchEvent('start');
  nativeStep();
  assert.equal(h.state().progress, 14);
  dispose();
});

test('uncertain confirmation becomes a warning and keeps the launch baseline', () => {
  const h = harness();
  h.send({ type: 'start' });
  h.send({ step: 'startClient', stepStatus: 'running', progress: 84 });
  h.send({ type: 'error', error: 'CODEX_START_CONFIRMATION_UNCERTAIN:{"beforePids":[19]}' });
  assert.equal(h.state().status, 'unconfirmed');
  assert.equal(h.state().error, undefined);
  assert.equal(h.state().steps.find((step: any) => step.id === 'startClient').status, 'warning');
  assert.equal(h.state().excludedPids[0], 19);
});

test('completion clears a previous error and its failed start step', () => {
  const h = harness();
  h.send({ type: 'start' });
  h.send({ step: 'startClient', stepStatus: 'running' });
  h.send({ type: 'error', error: 'explicit launch failure' });
  assert.equal(h.state().status, 'error');
  h.send({ type: 'complete' });
  assert.equal(h.state().status, 'completed');
  assert.equal(h.state().error, undefined);
  assert.equal(h.error(), null);
  assert.equal(h.state().steps.find((step: any) => step.id === 'startClient').status, 'completed');
  assert.equal(h.state().steps.find((step: any) => step.id === 'startClient').details.error, undefined);
});

test('successful launch retains project recovery deferral details', () => {
  const h = harness();
  const message = 'Quick project scan reached its limit. Largest state file: 2542520 bytes.';
  h.send({ type: 'start' });
  h.send({
    step: 'writeProfile',
    stepStatus: 'warning',
    details: { sessionMaintenanceDeferred: true, projectRecoveryDeferredMessage: message },
  });
  h.send({ type: 'complete' });
  const step = h.state().steps.find((item: any) => item.id === 'writeProfile');
  assert.equal(h.state().status, 'completed');
  assert.equal(step.status, 'warning');
  assert.equal(step.details.projectRecoveryDeferredMessage, message);
});

test('retrying the same account starts clean instead of carrying failed steps forward', () => {
  const h = harness();
  h.send({ type: 'start', operation: 'switch-and-start', accountId: 'a' });
  h.send({ step: 'startClient', stepStatus: 'running' });
  h.send({ type: 'error', error: 'explicit launch failure' });
  h.send({ type: 'start', operation: 'switch-and-start', accountId: 'a' });
  assert.equal(h.state().status, 'running');
  assert.equal(h.state().error, undefined);
  assert.equal(h.state().steps.find((step: any) => step.id === 'startClient').status, 'pending');
});

test('a committed switch retains its separate CLI resume warning', () => {
  const h = harness();
  h.send({ type: 'start', operation: 'switch-and-start' });
  h.send({
    step: 'startClient',
    stepStatus: 'warning',
    details: { launchMode: 'cli', cliResumeError: 'Profile already owns a CLI process' },
  });
  h.send({ type: 'complete' });
  h.send({ step: 'startClient', stepStatus: 'completed', details: { error: null } });
  h.send({ type: 'complete' });
  const step = h.state().steps.find((item: any) => item.id === 'startClient');
  assert.equal(h.state().status, 'completed');
  assert.equal(step.status, 'warning');
  assert.equal(step.details.cliResumeError, 'Profile already owns a CLI process');
});

test('desktop resume warnings survive later completion updates', () => {
  const h = harness();
  h.send({ type: 'start' });
  h.send({
    step: 'startClient', stepStatus: 'completed',
    details: { desktopResumeStatus: 'unavailable' },
  });
  assert.equal(h.state().steps.find((step: any) => step.id === 'startClient').status, 'warning');
  h.send({ step: 'startClient', stepStatus: 'completed', details: { error: null } });
  h.send({ type: 'complete' });
  const step = h.state().steps.find((item: any) => item.id === 'startClient');
  assert.equal(h.state().status, 'completed');
  assert.equal(step.status, 'warning');
  assert.equal(step.details.desktopResumeStatus, 'unavailable');
});

test('successful, pending, and absent desktop resume outcomes do not create warnings', () => {
  for (const desktopResumeStatus of ['started', 'deduplicated', 'waiting', undefined]) {
    const h = harness();
    h.send({ type: 'start' });
    h.send({ step: 'startClient', stepStatus: 'completed', details: { desktopResumeStatus } });
    assert.equal(h.state().steps.find((step: any) => step.id === 'startClient').status, 'completed');
    h.send({ type: 'complete' });
    assert.equal(h.state().status, 'completed');
    assert.equal(h.state().steps.find((step: any) => step.id === 'startClient').status, 'completed');
  }
});

test('the launch error retains the expected CLI binding for retry', () => {
  const h = harness();
  h.send({ type: 'start', expectedSwitchBinding: 'fixture-provider' });
  h.send({ type: 'error', error: 'launch failed' });
  assert.equal(h.state().expectedSwitchBinding, 'fixture-provider');
  h.send({ type: 'start' });
  assert.equal(h.state().expectedSwitchBinding, undefined);
  h.send({
    type: 'error',
    error: 'CODEX_SWITCH_BINDING_FAILED',
    expectedSwitchBinding: 'fixture-next',
  });
  assert.equal(h.state().expectedSwitchBinding, 'fixture-next');
});

test('a blocked country check does not label client startup or credentials as failed', () => {
  const h = harness(); h.send({ type: 'start', accountId: 'a' });
  h.send({ step: 'checkInstance', stepStatus: 'running' });
  h.send({ step: 'checkProxyCountry', stepStatus: 'error', details: { error: 'PROXY_COUNTRY_MISMATCH:JP:SG' } });
  h.send({ type: 'error', error: 'PROXY_COUNTRY_MISMATCH:JP:SG' });
  assert.equal(h.state().steps.find((step: any) => step.id === 'checkProxyCountry').status, 'error');
  assert.equal(h.state().steps.find((step: any) => step.id === 'checkInstance').status, 'pending');
  assert.equal(h.state().steps.find((step: any) => step.id === 'startClient').status, 'pending');
});

test('country error codes select their own step even if a live evidence event was missed', () => {
  const h = harness(); h.send({ type: 'start', accountId: 'a' });
  h.send({ step: 'startClient', stepStatus: 'running' });
  h.send({ type: 'error', error: 'PROXY_COUNTRY_UNAVAILABLE' });
  assert.equal(h.state().steps.find((step: any) => step.id === 'checkProxyCountry').status, 'error');
  assert.equal(h.state().steps.find((step: any) => step.id === 'startClient').status, 'pending');
});

test('a failed staged switch retains the proposed target for retry and drops it on a fresh start', () => {
  const h = harness();
  const pendingSwitch = { bindAccountId: 'next', launchMode: 'cli', workingDir: '/tmp/repo' };
  h.send({ type: 'start', pendingSwitch });
  h.send({ type: 'error', error: 'retry' });
  assert.deepEqual(h.state().pendingSwitch, pendingSwitch);
  h.send({ type: 'start' });
  assert.equal(h.state().pendingSwitch, undefined);
});

test('overlapping instance progress and cancellation stay on their own instance', async () => {
  const { updateLaunchProgress } = await import('./codex/launchProgressStack');
  type Entry = { instanceId: string; status: string };
  let entries: Entry[] = [];
  entries = updateLaunchProgress(entries, { instanceId: 'a', status: 'starting' }, 'a');
  entries = updateLaunchProgress(entries, { instanceId: 'b', status: 'starting' }, 'b');
  entries = updateLaunchProgress(entries, (prev) => prev && ({ ...prev, status: 'failed' }), 'a');
  assert.deepEqual(entries[entries.length - 1], { instanceId: 'b', status: 'starting' });
  entries = updateLaunchProgress(entries, null, 'b');
  assert.deepEqual(entries, [{ instanceId: 'a', status: 'failed' }]);
  assert.deepEqual(updateLaunchProgress(entries, () => null, 'b'), entries);
});

test('cancel during session resume keeps the verified launch and reports the actual resume result', () => {
  for (const outcome of ['cancelled', 'started']) {
    const h = harness();
    h.send({ type: 'start', operation: 'switch-and-start' });
    h.send({ step: 'startClient', stepStatus: 'running', details: { pid: 1234, desktopResumeStatus: 'waiting' } });
    h.send({ type: 'cancelled', cancelled: true });
    assert.equal(h.state().status, 'running');
    h.send({ step: 'startClient', stepStatus: 'completed', details: { desktopResumeStatus: outcome } });
    h.send({ type: 'complete' });
    assert.equal(h.state().status, 'completed');
    const step = h.state().steps.find((item: any) => item.id === 'startClient');
    assert.equal(step.details.desktopResumeStatus, outcome);
    assert.equal(step.status, outcome === 'cancelled' ? 'warning' : 'completed');
    h.send({ type: 'cancelled', cancelled: true });
    assert.equal(h.state().status, 'completed');
  }
  const h = harness();
  h.send({ type: 'start' });
  h.send({ type: 'cancelled', cancelled: true });
  assert.equal(h.state().status, 'cancelled');
});

test('a dismissed launch stays closed when the session worker finishes', () => {
  const h = harness();
  h.send({ step: 'startClient', stepStatus: 'warning', details: { desktopResumeStatus: 'cancelled' } });
  h.send({ step: 'startClient', stepStatus: 'completed' });
  h.send({ type: 'complete' });
  assert.equal(h.state(), null);
  h.send({ type: 'error', error: 'new launch failed' });
  assert.equal(h.state().status, 'error');
});

test('session retry updates its instance while a different launch is in front', async () => {
  const { updateLaunchProgress } = await import('./codex/launchProgressStack');
  const state = {
    instanceId: 'a',
    steps: [{ id: 'startClient', details: { desktopResumeStatus: 'notReady' } }],
  };
  const other = { instanceId: 'b', steps: [] };
  let entries = [state];
  let finish!: (outcome: string) => void;
  const context = {
    state,
    desktopResumeRetrying: false,
    setDesktopResumeRetrying() {},
    setActionError() {},
    setState(update: (previous: typeof state | null) => typeof state | null, id?: string) {
      entries = updateLaunchProgress(entries, update, id);
    },
    invoke: () => new Promise<string>((resolve) => { finish = resolve; }),
  };
  assert.ok(retryDesktopResume, 'Missing production resume retry action');
  const compiledRetry = ts.transpileModule(
    [desktopResumeWarning, '(' + retryDesktopResume + ')()'].join('\n'),
    { compilerOptions: { target: ts.ScriptTarget.ES2022 } },
  ).outputText;
  const completion = vm.runInNewContext(compiledRetry, context);
  entries = [...entries, other];
  finish('started');
  await completion;
  assert.equal(entries[1], other);
  assert.equal(entries[0].steps[0].details.desktopResumeStatus, 'started');
});

test('a batch retry replaces just its request and a lost response cannot be retried again', async () => {
  const h = harness();
  const rows = [
    { threadId: 'A', status: 'native', actionId: null },
    { threadId: 'B', status: 'notReady', actionId: 'request-B' },
    { threadId: 'C', status: 'turnNotReady', actionId: 'request-C' },
  ];
  h.send({ type: 'start' });
  h.send({ step: 'startClient', stepStatus: 'warning',
    details: { desktopResumeStatus: 'batch', desktopResumeResults: rows } });
  h.send({ step: 'startClient', stepStatus: 'completed', details: { pid: 42 } });
  h.send({ type: 'complete' });
  assert.equal(h.state().steps.find((item: any) => item.id === 'startClient').status, 'warning');
  Object.assign(h.context, {
    state: h.state(), desktopResumeRetrying: null, setDesktopResumeRetrying() {},
    invoke: async (command: string, { instanceId, retryId }: any) => {
      assert.equal(command, 'codex_retry_desktop_resume');
      assert.equal(instanceId, '__default__');
      assert.equal(retryId, 'request-B');
      return 'uncertain';
    },
  });
  const action = ts.transpileModule('(' + retryDesktopResume + ')("request-B")',
    { compilerOptions: { target: ts.ScriptTarget.ES2022 } });
  await vm.runInNewContext(action.outputText, h.context);
  const step = h.state().steps.find((item: any) => item.id === 'startClient');
  assert.equal(step.status, 'warning');
  const results = step.details.desktopResumeResults;
  assert.equal(results[0], rows[0]);
  assert.equal(results[1].status, 'uncertain');
  assert.equal(results[1].actionId, null);
  assert.equal(results[2], rows[2]);
});

test('late batch updates do not reopen a dismissed launch', () => {
  const h = harness();
  h.send({ type: 'start' });
  h.dismiss();
  for (const stepStatus of ['running', 'warning', 'completed']) {
    h.send({ step: 'startClient', stepStatus, details: {
      desktopResumeStatus: 'batch', desktopResumeResults: [{ threadId: 'A', status: 'cancelled' }],
    } });
    assert.equal(h.state(), null);
  }
});

test('an explicit CLI switch retains its original provider through the native start event', () => {
  const h = harness();
  h.send({ type: 'start', operation: 'switch-and-start', source: 'switch-service', accountId: 'provider', launchMode: 'cli' });
  h.send({ type: 'start', operation: 'switch-and-start', accountId: buildCodexProviderGatewayBindId('provider') });
  assert.equal(h.state().accountId, 'provider');
  assert.equal(h.state().launchMode, 'cli');
  h.send({ type: 'start', operation: 'instance-launch', accountId: 'another' });
  assert.equal(h.state().launchMode, undefined);
});

test('default switch keeps a routing draft across native progress, then drops it on a fresh switch', () => {
  const h = harness();
  const modelRouting = { enabled: false, version: 1, routes: [] };
  h.send({ type: 'start', operation: 'switch-and-start', source: 'switch-service', accountId: 'B', modelRouting });
  h.send({ type: 'start', operation: 'switch-and-start', accountId: 'B' });
  h.send({ type: 'error', operation: 'switch-and-start', accountId: 'B', error: 'offline' });
  assert.deepEqual(h.state().modelRouting, modelRouting);
  h.send({ type: 'start', operation: 'switch-and-start', source: 'switch-service', accountId: 'C' });
  assert.equal(h.state().modelRouting, undefined);
});

test('session maintenance warnings never make profile writes skippable on a later launch error', () => {
  const h = harness();
  const skip = ts.transpileModule('(' + skipCandidate + ')', { compilerOptions: { target: ts.ScriptTarget.ES2022 } }).outputText;
  const candidate = () => vm.runInNewContext(skip, { CODEX_API_SERVICE_BIND_ID, state: h.state() });
  h.send({ type: 'start' });
  h.send({ step: 'writeProfile', stepStatus: 'warning', details: { sessionMaintenanceDeferred: true } });
  assert.equal(candidate(), undefined);
  h.send({ step: 'startClient', stepStatus: 'running' });
  h.send({ type: 'error', error: 'client failed' });
  assert.equal(candidate(), 'startClient');
});

test('a pending target cannot skip its credential write and launch the previous account', () => {
  assert.ok(skipCandidate);
  const compiledSkip = ts.transpileModule('(' + skipCandidate + ')', { compilerOptions: { target: ts.ScriptTarget.ES2022 } }).outputText;
  const step = (pendingSwitch: unknown, id: string, binding = {}) => vm.runInNewContext(compiledSkip, {
    CODEX_API_SERVICE_BIND_ID, state: { ...binding, pendingSwitch, steps: [{ id, status: 'error' }] },
  });
  assert.equal(step({ bindAccountId: 'B' }, 'prepareCredentials'), undefined);
  assert.equal(step(undefined, 'prepareCredentials'), 'prepareCredentials');
  assert.equal(step({ bindAccountId: 'B' }, 'writeProfile'), 'writeProfile');
  for (const binding of [{ accountId: CODEX_API_SERVICE_BIND_ID }, { expectedSwitchBinding: CODEX_API_SERVICE_BIND_ID }]) {
    assert.equal(step(undefined, 'prepareCredentials', binding), undefined);
    assert.equal(step(undefined, 'writeProfile', binding), 'writeProfile');
  }
});

test('resume selector labels the default instance even when the stored name is empty', () => {
  const dialog = ts.createSourceFile('resume.tsx',
    readFileSync(new URL('./codex/CodexSessionResumeDialog.tsx', import.meta.url), 'utf8'),
    ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
  let options = '';
  ts.forEachChild(dialog, function visit(node) {
    if (ts.isJsxAttribute(node) && node.name.getText(dialog) === 'options' && node.initializer
      && ts.isJsxExpression(node.initializer) && node.initializer.expression?.getText(dialog).includes('instances.map')) {
      options = node.initializer.expression.getText(dialog);
    }
    ts.forEachChild(node, visit);
  });
  assert.ok(options);
  const result = vm.runInNewContext(options, {
    t: (key: string) => key,
    instances: [{ id: '__default__', isDefault: true, name: '' }, { id: 'other', name: 'Office' }],
  });
  assert.deepEqual(JSON.parse(JSON.stringify(result)), [
    { value: '__default__', label: 'instances.defaultName' }, { value: 'other', label: 'Office' },
  ]);
});

test('new turns confirm only unresolved rows of the current launch without claiming who started them', () => {
  const h = harness();
  h.send({ type: 'start' });
  const rows = [{ threadId: 'A', status: 'started' }, { threadId: 'B', status: 'uncertain' },
    { threadId: 'C', status: 'submitted' }];
  h.send({ step: 'startClient', stepStatus: 'warning', details: {
    desktopResumeStatus: 'batch', desktopResumeBatch: 'current', desktopResumeResults: rows,
  } });
  h.send({ type: 'complete' });
  const observe = (desktopResumeBatch: string, observed: string[]) =>
    h.send({ type: 'resumeObserved', details: { desktopResumeBatch, observed } });
  const step = () => h.state().steps.find((item: any) => item.id === 'startClient');
  observe('old', ['A', 'B']);
  assert.equal(step().details.desktopResumeResults[1].status, 'uncertain');
  observe('current', ['A', 'B']);
  assert.equal(step().details.desktopResumeResults[0].status, 'started');
  assert.equal(step().details.desktopResumeResults[1].status, 'observed');
  assert.equal(step().status, 'warning');
  observe('current', ['C']);
  assert.equal(step().status, 'completed');
  assert.equal(h.state().status, 'completed');
  h.dismiss();
  observe('current', ['B']);
  assert.equal(h.state(), null);
});
