import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import vm from 'node:vm';
import ts from 'typescript';

// Exercise the production handlers without mounting their unrelated page UI.
function handler(file: string, name: string, context: Record<string, unknown>) {
  const source = ts.createSourceFile(file, readFileSync(new URL(file, import.meta.url), 'utf8'),
    ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
  let initializer: ts.Expression | undefined;
  function visit(node: ts.Node) {
    if (ts.isVariableDeclaration(node) && node.name.getText(source) === name) {
      initializer = node.initializer;
    }
    ts.forEachChild(node, visit);
  }
  visit(source);
  assert.ok(initializer, `Missing production handler: ${name}`);
  const callback = ts.isCallExpression(initializer) ? initializer.arguments[0] : initializer;
  const compiled = ts.transpileModule(`(${callback.getText(source)})`, {
    compilerOptions: { target: ts.ScriptTarget.ES2022 },
  }).outputText;
  return vm.runInNewContext(compiled, context) as (...args: unknown[]) => Promise<unknown>;
}

function harness(file: string, name: string, enabled: boolean, confirmResult = true) {
  const calls: { enabled: boolean[]; activate: unknown[]; confirm: string[]; busy: boolean[] } = {
    enabled: [], activate: [], confirm: [], busy: [],
  };
  const next = { collection: { enabled: !enabled } };
  const state: { value: unknown } = { value: null };
  const chat: { sessionRef: { current: string | null }; running: boolean; messages: unknown[]; error: string } = {
    sessionRef: { current: 'fixture-session' }, running: true, messages: ['fixture-message'], error: 'fixture-error',
  };
  const context: Record<string, unknown> = {
    collection: { enabled }, localAccessCollection: { enabled },
    mountedRef: { current: true },
    t: (key: string) => key,
    console: { info() {}, error() {} }, performance: { now: () => 0 },
    confirmDialog: async (message: string) => { calls.confirm.push(message); return confirmResult; },
    codexLocalAccessService: {
      setCodexLocalAccessEnabled: async (value: boolean) => { calls.enabled.push(value); return next; },
      activateCodexLocalAccess: async (instanceId?: unknown) => { calls.activate.push(instanceId); return next; },
    },
    setState: (value: unknown) => { state.value = value; },
    setLocalAccessState: (value: unknown) => { state.value = value; },
    setLocalAccessSaving: (value: boolean) => calls.busy.push(value),
    setLocalAccessStarting: (value: boolean) => calls.busy.push(value),
    setActivating: (value: boolean) => calls.busy.push(value),
    setLocalAccessLaunchCurrent() {}, setMessage() {}, setError() {}, setNotice() {},
    fetchCurrentAccount: async () => {}, refreshApiServiceCurrent: async () => {},
    runAction: async (action: () => Promise<void>) => { await action(); return true; },
    presentWindowsOperationError: () => false,
    testChatSessionRef: chat.sessionRef,
    setTestDialogRunning: (value: boolean) => { chat.running = value; },
    setTestChatMessages: (value: unknown[]) => { chat.messages = value; },
    setTestDialogError: (value: string) => { chat.error = value; },
  };
  if (file === './CodexApiServicePage.tsx') {
    context.resetTestChat = handler(file, 'resetTestChat', context);
  }
  return { action: handler(file, name, context), calls, state, next, chat };
}

for (const [file, toggleName, activateName] of [
  ['./useCodexAccountsLocalAccessController.tsx', 'handleToggleLocalAccessEnabled', 'handleActivateLocalAccess'],
  ['./CodexApiServicePage.tsx', 'handleToggleEnabled', 'handleActivateService'],
]) {
  test(`${file}: enabling and disabling call the service without the retired risk prompt`, async () => {
    for (const enabled of [false, true]) {
      const h = harness(file, toggleName, enabled, false);
      await h.action();
      assert.deepEqual(h.calls.enabled, [!enabled]);
      assert.deepEqual(h.calls.confirm, []);
      assert.equal(h.state.value, h.next);
      if (file === './CodexApiServicePage.tsx') {
        assert.equal(h.chat.sessionRef.current, enabled ? null : 'fixture-session');
        assert.equal(h.chat.running, !enabled);
        assert.equal(h.chat.messages.length, enabled ? 0 : 1);
        assert.equal(h.chat.error, enabled ? '' : 'fixture-error');
      }
    }
  });

  test(`${file}: activating an enabled service proceeds without risk acknowledgement`, async () => {
    const h = harness(file, activateName, true, false);
    await h.action({ instanceId: 'instance-a' });
    assert.equal(h.calls.activate.length, 1);
    assert.deepEqual(h.calls.confirm, []);
    assert.equal(h.state.value, h.next);
    assert.deepEqual(h.calls.busy, [true, false]);
  });

  test(`${file}: declining enable-and-switch still prevents activation`, async () => {
    const h = harness(file, activateName, false, false);
    await h.action();
    assert.deepEqual(h.calls.confirm, ['codex.localAccess.enableBeforeActivateMessage']);
    assert.deepEqual(h.calls.activate, []);
    assert.deepEqual(h.calls.busy, []);
  });

  test(`${file}: accepting enable-and-switch activates without a second prompt`, async () => {
    const h = harness(file, activateName, false);
    await h.action();
    assert.deepEqual(h.calls.confirm, ['codex.localAccess.enableBeforeActivateMessage']);
    assert.equal(h.calls.activate.length, 1);
    assert.equal(h.state.value, h.next);
    assert.deepEqual(h.calls.busy, [true, false]);
  });
}

test('saving routing options sends the mapping draft and accepts the persisted state', async () => {
  for (const enabled of [false, true]) {
    const calls: any[] = [];
    const next = { collection: { sessionIdentityMappingEnabled: enabled } };
    let saved: unknown;
    const busy: boolean[] = [];
    const action = handler('./CodexApiServicePage.tsx', 'handleSaveRoutingOptions', {
      sessionIdentityMappingEnabledDraft: enabled,
      sessionAffinityDraft: true, sessionAffinityTtlDraft: '3600',
      responsesWebsocketsEnabledDraft: false, maxRetryCredentialsDraft: '0', maxRetryIntervalDraft: '3',
      disableCoolingDraft: false, immediateSseResponseDraft: false,
      maxConcurrentImageRequestsDraft: '1', maxAccountConcurrencyDraft: '2', accountConcurrencyWaitDraft: '120',
      parseIntegerDraft: Number, routingSaving: false,
      setRoutingSaving: (value: boolean) => busy.push(value),
      setError: (error: string) => assert.fail(error),
      setState: (value: unknown) => { saved = value; },
      t: (key: string) => key,
      runAction: async (run: () => Promise<void>) => run(),
      codexLocalAccessService: { updateCodexLocalAccessRoutingOptions: async (payload: unknown) => { calls.push(payload); return next; } },
    });
    await action();
    assert.equal(calls.length, 1);
    assert.equal(calls[0].sessionIdentityMappingEnabled, enabled);
    assert.equal(calls[0].sessionAffinity, true);
    assert.equal(saved, next);
    assert.deepEqual(busy, [true, false]);
  }
});
