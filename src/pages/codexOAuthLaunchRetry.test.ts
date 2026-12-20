import { parseCodexLoginSecret } from '../utils/codexLoginOtp';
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
import { CodexSwitchAccountError, normalizeCodexSwitchError } from '../utils/codexSwitchAuthFailure';
import { codexLoginEmailKey, isCodexLoginEmail, resolveSavedCodexLogin } from "../utils/codexSavedLogin";
import { deferred, loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';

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
const base = handlers('./useCodexAccountsBaseController.tsx', ['openFromRequest', 'openCodexAddModal', 'handleSubmitAccountNote']);
const oauth = handlers('./useCodexAccountsOAuthController.ts', [
  'buildPendingOAuthNoteUpdate', 'handleSavePendingOAuthAccount', 'handlePendingOAuthEmailInputChange',
  'completeOauthSuccess', 'launchPastedAccount', 'selectSavedLogin', 'discardOauthForProxyChoice',
  'handleOpenAuthorizationBrowser', 'openOauthBrowser', 'handleOpenOauthIncognitoWindow',
  'cancelOauthSession', 'prepareOauthUrl', 'handleRetryOauthAfterTimeout',
  'pickedLogin', 'lostSavedLogin', 'retireMissingLogin', 'reportMissingEdge',
]);
const dialog = handlers('./CodexAddAccountDialog.tsx', ['canRetryPreparation', 'editSelectedLogin', 'showOtherImportMethods']);
const manager = handlers('../components/InstancesManager.tsx', ['handleTransferredLaunch']);
const instancesPage = handlers('./CodexInstancesPage.tsx', ['handleInstanceStarted']);

test('saving a typed address only sends fields entered for this draft, preserving existing details', async () => {
  const noop = () => {};
  const email = 'local@example.invalid';
  const sent: object[] = [];
  const form = { note: '', accountPassword: '', twoFactorSecret: '', phoneNumber: '', mailUrl: '' };
  const buildPendingOAuthNoteUpdate = oauth('buildPendingOAuthNoteUpdate', {
    pendingOAuthNoteFormRef: { current: form },
    pendingOAuthDraftOwnerRef: { current: '' }, pendingOAuthEmailRef: { current: email }, codexLoginEmailKey,
    setPendingOAuthFieldErrors: noop, setAccountNoteFieldErrors: noop, setAccountNoteError: noop,
    parseCodexLoginSecret,
    openPendingOAuthNoteModal: noop, t: (key: string) => key,
  });
  const save = oauth('handleSavePendingOAuthAccount', {
    codexAddRevisionRef: { current: 0 }, pendingOAuthSaveRef: { current: null },
    showAddModalRef: { current: true }, addTabRef: { current: 'oauth' },
    savingPendingOAuthAccount: false, oauthProxyChanging: { current: false }, reauthTargetAccountId: '',
    pendingOAuthEmailInput: email, setPendingOAuthFieldErrors: noop, setOauthPrepareError: noop,
    setAddMessage: noop, setAddStatus: noop, setSavingPendingOAuthAccount: noop,
    isCodexLoginEmail: (value: string) => value === email, buildPendingOAuthNoteUpdate,
    codexService: { createPendingCodexOAuthAccount: async (address: string, update: object) => {
      sent.push({ address, ...update });
      return { id: 'fixture', email: address };
    } },
    applyAccountSnapshot: noop, assignCodexAccountsToTargetGroup: async () => true, emitAccountsChanged: noop,
    setReauthTargetAccount: noop, oauthAttemptSeqRef: { current: 1 }, window: { setTimeout: noop },
    t: (key: string) => key,
  });
  await save();
  Object.assign(form, { note: 'local review', accountPassword: '  ', phoneNumber: '\t', mailUrl: ' ' });
  await save();
  Object.assign(form, { note: '', accountPassword: 'fixture-only-', twoFactorSecret: 'jbswy3dpehpk3pxp' });
  await save();
  for (const bad of ['bad!', '234567', 'ABCDEFGH', 'JBSWY3DPEHPK3PXPAB', 'JBSWY3DPEHPK3PXP===']) {
    form.twoFactorSecret = bad;
    await save();
  }
  assert.deepEqual(sent, [
    { address: email },
    { address: email, note: 'local review' },
    { address: email, accountPassword: 'fixture-only-', twoFactorSecret: 'JBSWY3DPEHPK3PXP' },
  ]);
});

const noteFixture = {
  note: 'old', accountPassword: 'original-fixture', twoFactorSecret: 'JBSWY3DPEHPK3PXP',
  phoneNumber: 'fixture', mailUrl: 'https://mail.example.invalid/', chatgptAccountId: 'workspace',
};

function noteEditor(original = noteFixture, personal = false) {
  const form = { ...original };
  const noteEditRef: { current: { id: string; original: typeof form; saving: boolean } | null } = {
    current: { id: 'test', original, saving: false },
  };
  const writes: Array<Partial<typeof form>> = [];
  const errors: string[] = [];
  const ui: unknown[] = [];
  const change = (value: unknown) => ui.push(value);
  let commit = async () => {};
  const save = base('handleSubmitAccountNote', {
    activeAccountNoteMode: 'account', activeAccountNoteSaving: false, accountNoteReadStatus: 'ready',
    activeAccountNoteForm: form, activeAccountUsesPersonalAccessToken: personal, editingAccountNoteId: 'test',
    noteEditRef, parseCodexLoginSecret, setSavingAccountNote: change, setAccountNoteError: change,
    setAccountNoteFieldErrors: (value: { twoFactorSecret?: string }) => {
      if (value.twoFactorSecret) errors.push(value.twoFactorSecret);
    },
    store: { updateAccountNote: (id: string, update: Partial<typeof form>) => {
      assert.equal(id, 'test');
      writes.push({ ...update });
      return commit();
    } },
    setMessage: change, setEditingAccountNoteForm: change, EMPTY_CODEX_ACCOUNT_NOTE_FORM: {},
    setEditingAccountNoteId: change, setPendingOAuthNoteModalOpen: change, setAccountNoteCopiedKey: change,
    setAccountNoteMfaPickerOpen: change, resetAccountNoteMailPreview: change, t: (key: string) => key,
  });
  return { save, form, writes, errors, ui, noteEditRef, onWrite: (fn: typeof commit) => { commit = fn; } };
}

test('editing validates a replacement key before writing and leaves untouched legacy keys alone', async () => {
  const edit = noteEditor({ ...noteFixture, twoFactorSecret: 'legacy!' });
  for (const bad of ['234567', 'ABCDEFGH', 'JBSWY3DPEHPK3PXPAB']) {
    edit.form.twoFactorSecret = bad;
    await edit.save();
  }
  assert.equal(edit.writes.length, 0);
  assert.deepEqual(edit.errors, Array(3).fill('codex.accountNote.twoFactorSecretInvalid'));
  edit.form.twoFactorSecret = 'legacy!';
  edit.form.note = 'fixture';
  await edit.save();
  assert.deepEqual(edit.writes, [{ note: 'fixture' }]);
  const change = noteEditor({ ...noteFixture, twoFactorSecret: '' });
  change.form.twoFactorSecret = 'jbsw-y3dp ehpk 3pxp';
  await change.save();
  assert.deepEqual(change.writes, [{ twoFactorSecret: 'JBSWY3DPEHPK3PXP' }]);
});

test('a stale note edit cannot undo a password change or restore a removed recovery address', async () => {
  const edit = noteEditor(noteFixture, true);
  const latest = { ...noteFixture, accountPassword: 'new-fixture', mailUrl: '', phoneNumber: '' };
  edit.form.note = 'edited';
  await edit.save();
  assert.deepEqual(edit.writes, [{ note: 'edited' }]);
  Object.assign(latest, ...edit.writes);
  assert.equal(latest.accountPassword, 'new-fixture');
  assert.equal(latest.mailUrl, '');
  assert.equal(latest.phoneNumber, '');
  assert.equal(edit.noteEditRef.current, null);
});

test('only explicit clears remove saved fields and unchanged forms never write', async () => {
  for (const field of Object.keys(noteFixture) as Array<keyof typeof noteFixture>) {
    const edit = noteEditor(noteFixture, true);
    edit.form[field] = '';
    await edit.save();
    assert.deepEqual(edit.writes, [{ [field]: '' }]);
  }
  const noop = noteEditor();
  noop.form.chatgptAccountId = 'unavailable';
  await noop.save();
  assert.deepEqual(noop.writes, []);
  assert.equal(noop.noteEditRef.current, null);
});

test('an older note save cannot dismiss, report errors in or unlock a replacement editor', async () => {
  for (const failed of [false, true]) {
    const edit = noteEditor();
    const write = deferred<void>();
    edit.onWrite(() => write.promise);
    edit.form.accountPassword = 'new-fixture';
    const first = edit.save();
    const duplicate = edit.save();
    assert.deepEqual(edit.writes, [{ accountPassword: 'new-fixture' }]);
    edit.ui.length = 0;
    const next = { id: 'test', original: { ...noteFixture }, saving: true };
    edit.noteEditRef.current = next;
    if (failed) write.reject(new Error('old editor'));
    else write.resolve();
    await Promise.all([first, duplicate]);
    assert.deepEqual(edit.ui, []);
    assert.equal(edit.noteEditRef.current, next);
    assert.equal(next.saving, true);
  }
});

test('a failed note save retains edits for retry and rejects the wrong account', async () => {
  const edit = noteEditor();
  edit.form.accountPassword = 'new-fixture';
  const current = edit.noteEditRef.current!;
  current.id = 'unrelated';
  await edit.save();
  assert.equal(edit.writes.length, 0);
  current.id = 'test';
  edit.onWrite(async () => { throw new Error('storage unavailable'); });
  await edit.save();
  assert.equal(current.saving, false);
  assert.ok(edit.ui.includes('codex.accountNote.saveFailed'));
  assert.equal(edit.noteEditRef.current, current);
  edit.onWrite(async () => {});
  await edit.save();
  assert.deepEqual(edit.writes, Array(2).fill({ accountPassword: 'new-fixture' }));
  assert.equal(edit.noteEditRef.current, null);
});

test('the draft editor normalizes one key without writing to an existing account', async () => {
  const noop = () => {};
  const drafts: Array<typeof noteFixture> = [];
  const noteEditRef: { current: null | { id: string; original: typeof noteFixture; saving: boolean } } = { current: null };
  const draft = { ...noteFixture, twoFactorSecret: 'jbsw-y3dp ehpk 3pxp' };
  const save = base('handleSubmitAccountNote', {
    activeAccountNoteMode: 'pendingOAuth', activeAccountNoteSaving: false, accountNoteReadStatus: 'ready',
    activeAccountNoteForm: draft, activeAccountUsesPersonalAccessToken: false, editingAccountNoteId: null,
    pendingOAuthFieldErrors: {}, setPendingOAuthFieldErrors: noop, noteEditRef, parseCodexLoginSecret,
    setPendingOAuthNoteForm: (value: typeof draft) => drafts.push({ ...value }),
    setSavingAccountNote: noop, setAccountNoteFieldErrors: noop, setAccountNoteError: noop,
    setMessage: noop, setEditingAccountNoteId: noop, setPendingOAuthNoteModalOpen: noop,
    setAccountNoteCopiedKey: noop, setAccountNoteMfaPickerOpen: noop, resetAccountNoteMailPreview: noop,
    t: (key: string) => key,
  });
  await save();
  assert.deepEqual(drafts, [noteFixture]);
  const replacement = { id: 'new', original: noteFixture, saving: false };
  noteEditRef.current = replacement;
  await save();
  assert.equal(drafts.length, 1);
  assert.equal(noteEditRef.current, replacement);
});

test('a pending save can finish storage, but cannot change or close a replacement dialog', async () => {
  for (const result of ['success', 'error', 'missing-group'] as const) {
    const commit = deferred<{ id: string }>();
    const noop = () => {};
    const changes: unknown[] = [];
    const revision = { current: 1 };
    let requests = 0;
    const record = (value: unknown) => changes.push(value);
    const save = oauth('handleSavePendingOAuthAccount', {
      codexAddRevisionRef: revision, pendingOAuthSaveRef: { current: null },
      showAddModalRef: { current: true }, addTabRef: { current: 'oauth' },
      savingPendingOAuthAccount: false, oauthProxyChanging: { current: false }, reauthTargetAccountId: '',
      pendingOAuthEmailInput: 'pending@example.invalid', setPendingOAuthFieldErrors: noop,
      setOauthPrepareError: noop, setAddMessage: record, setAddStatus: record, setSavingPendingOAuthAccount: record,
      isCodexLoginEmail, buildPendingOAuthNoteUpdate: () => ({}),
      codexService: { createPendingCodexOAuthAccount: () => { requests++; return commit.promise; } },
      applyAccountSnapshot: noop, assignCodexAccountsToTargetGroup: async () => result !== 'missing-group',
      emitAccountsChanged: noop, setReauthTargetAccount: record, oauthAttemptSeqRef: { current: 1 },
      window: { setTimeout: record }, t: (key: string) => key,
    });
    const first = save();
    const duplicate = save();
    changes.length = 0;
    if (result !== 'missing-group') revision.current++;
    if (result === 'error') commit.reject(new Error('old request'));
    else commit.resolve({ id: 'original' });
    await Promise.all([first, duplicate]);
    assert.equal(requests, 1);
    assert.deepEqual(changes, result === 'missing-group' ? ['error', 'codex.pendingAuth.groupNotSaved', false] : []);
  }
});

test('a draft stays bound to its original address across edits and case changes', () => {
  const noop = () => {};
  const pendingOAuthEmailRef = { current: 'one@example.invalid' };
  const owner = { current: 'one@example.invalid' };
  const errors: string[] = [];
  const prepare = oauth('buildPendingOAuthNoteUpdate', {
    pendingOAuthEmailRef, pendingOAuthDraftOwnerRef: owner, codexLoginEmailKey,
    pendingOAuthNoteFormRef: { current: { note: 'fixture', accountPassword: '', twoFactorSecret: '', phoneNumber: '', mailUrl: '' } },
    setPendingOAuthFieldErrors: (value: { email?: string }) => { if (value.email) errors.push(value.email); },
    setAccountNoteFieldErrors: noop, setAccountNoteError: noop, t: (key: string) => key,
  });
  pendingOAuthEmailRef.current = 'other@example.invalid';
  assert.equal(prepare(), null);
  assert.deepEqual(errors, ['codex.pendingAuth.draftMismatch']);
  pendingOAuthEmailRef.current = ' ONE@example.invalid ';
  assert.equal(prepare().note, 'fixture');
});

test('a mismatched OAuth callback cannot receive a typed draft', async () => {
  const noop = () => {};
  const changes: string[] = [];
  const complete = oauth('completeOauthSuccess', {
    codexAddRevisionRef: { current: 1 }, oauthLoginIdRef: { current: 'login' },
    showAddModalRef: { current: true }, addTabRef: { current: 'oauth' }, reauthTargetAccountId: '',
    buildPendingOAuthNoteUpdate: () => ({ note: 'fixture' }), pendingOAuthEmailRef: { current: 'one@example.invalid' },
    isCodexLoginEmail, codexLoginEmailKey, applyAccountSnapshot: noop, setAddStatus: noop, setOauthRetryAction: noop,
    setAddMessage: (message: string) => changes.push(message), t: (key: string) => key,
    codexService: { updateCodexAccountNote: () => { changes.push('incorrect update'); throw new Error('incorrect update'); } },
  });
  await complete({ id: 'two', email: 'two@example.invalid' });
  assert.deepEqual(changes, ['codex.pendingAuth.callbackMismatch']);
});

test('edit login opens only the selected live record and stops while it is being changed', () => {
  const first = { id: 'first', email: 'shared@example.invalid' };
  const second = { ...first, id: 'second' };
  const opened: unknown[] = [];
  const edit = (changes: object) => dialog('editSelectedLogin', {
    props: { openAccountNoteModal: (account: unknown) => opened.push(account) },
    savedLoginPicker: { account: second }, selectedId: second.id,
    loginBusy: false, unavailable: false, ...changes,
  })();
  edit({ loginBusy: true });
  edit({ unavailable: true });
  edit({ selectedId: first.id });
  edit({ savedLoginPicker: { account: null } });
  assert.equal(opened.length, 0);
  edit({});
  assert.deepEqual(opened, [second]);
});

test('a paste or a pending group retry keeps unrelated file and session import actions out of the way', () => {
  const show = (tokenInput: string, ungroupedPaste: unknown[] = []) =>
    dialog('showOtherImportMethods', { addTab: 'import', tokenInput, props: { ungroupedPaste } });
  assert.equal(show(''), true);
  assert.equal(show('  '), true);
  assert.equal(show('partial----'), false);
  assert.equal(show('', [{ id: 'unassigned' }]), false);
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
    window, CustomEvent, Error, isCodexLaunchUnconfirmed, shouldDispatchSwitchedCli,
    codexAccountsRef: { current: [account] }, explicitApiServiceChoiceRef: {},
    codexAddRevisionRef: { current: 0 }, setSavingPendingOAuthAccount: noop,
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
    setReauthTargetAccount: (target: typeof account) => { context.reauthTargetAccountId = target.id; },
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
    'AccountNotePausedForReauth', 'CodexAddTargetGroupId', 'ReauthEmailCopied', 'PendingOAuthFieldErrors', 'SavedLoginChoice',
    'PendingOAuthNoteModalOpen', 'PendingWebSessionImport', 'OauthUrl', 'OauthUrlCopied', 'OauthPrepareError',
    'OauthPortInUse', 'OauthTimeoutInfo', 'OauthCallbackInput', 'OauthCallbackSubmitting', 'OauthCallbackError',
    'OauthRetryAction', 'DeviceAuthInfo', 'DeviceAuthError', 'OauthMethod', 'DeviceCodeCopied',
  ]) context['set' + name] = noop;
  context.openCodexAddModal = base('openCodexAddModal', context);
  await base('openFromRequest', context)(detail);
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

test('the saved-login dialog keeps a minimal identity and resets it for normal reauthorization', () => {
  const selections: unknown[] = [];
  const noop = () => {};
  const context: Record<string, unknown> = {
    codexAddRevisionRef: { current: 0 }, setSavingPendingOAuthAccount: noop,
    setSavedLoginChoice: (choice: unknown) => selections.push(choice),
    openAddModal: noop, activeGroupId: null, resolveValidCodexGroupId: noop, EMPTY_CODEX_ACCOUNT_NOTE_FORM: {},
  };
  for (const name of [
    'AccountNotePausedForReauth', 'ReauthTargetAccount', 'ReauthRetrySwitch', 'ReauthRetryInstance',
    'ReauthRetryOAuthBinding', 'CodexAddTargetGroupId', 'ReauthEmailCopied', 'PendingOAuthEmailInput',
    'PendingOAuthNoteForm', 'PendingOAuthFieldErrors', 'PendingOAuthNoteModalOpen', 'PendingWebSessionImport',
  ]) context['set' + name] = noop;
  const open = base('openCodexAddModal', context);
  const account = { id: 'picked', email: ' picked@example.invalid ', account_password: 'local-fixture' };
  open('oauth', account, { fromSavedLogin: true });
  open('oauth', account);
  open('import', account, { fromSavedLogin: true });
  open('oauth', null);
  assert.deepEqual(JSON.parse(JSON.stringify(selections)), [
    { id: 'picked', email: 'picked@example.invalid' }, null, null, null,
  ]);
});

test('paste sign-in waits for the selected account and opens its browser once', () => {
  const calls: string[] = [];
  const target = { accountId: 'imported', mode: 'browser' };
  const pastedOAuthTargetRef = { current: target as typeof target | null };
  const state = {
    pastedOAuthTargetRef, oauthSelectedActive: true, reauthTargetAccountId: 'imported',
    lostSavedLogin: false, changingSavedLogin: false,
    oauthMethod: 'browser', oauthPrepareError: null, oauthTimeoutInfo: null,
    oauthUrl: '', oauthLoginIdRef: { current: 'login' }, oauthProxyEnabled: false,
    browser: { id: 'edge' }, openOauthBrowser: (id: string) => calls.push(id),
    handleOpenOauthIncognitoWindow: (id: string) => { assert.equal(id, 'imported'); calls.push('proxy'); },
    handleOpenAuthorizationBrowser: async (kind: string, incognito: boolean) => {
      assert.equal(kind, 'oauth');
      assert.equal(incognito, true);
      calls.push('private');
    },
  };
  const launch = () => oauth('launchPastedAccount', { ...state })();
  launch();
  assert.deepEqual(calls, []);
  state.oauthUrl = 'https://example.org/authorize';
  launch();
  launch();
  assert.deepEqual(calls, ['edge']);
  pastedOAuthTargetRef.current = { ...target, accountId: 'different' };
  launch();
  assert.equal(pastedOAuthTargetRef.current, null);
  pastedOAuthTargetRef.current = { ...target, mode: 'private' };
  launch();
  launch();
  assert.deepEqual(calls, ['edge', 'private']);
  pastedOAuthTargetRef.current = { ...target, mode: 'private' };
  state.oauthProxyEnabled = true;
  launch();
  assert.deepEqual(calls, ['edge', 'private', 'proxy']);
  pastedOAuthTargetRef.current = target;
  state.oauthSelectedActive = false;
  launch();
  assert.equal(pastedOAuthTargetRef.current, null);
  assert.equal(calls.length, 3);
  state.oauthProxyEnabled = false;
  state.oauthSelectedActive = true;
  pastedOAuthTargetRef.current = { ...target, mode: 'cockpit' };
  launch();
  launch();
  assert.deepEqual(calls, ['edge', 'private', 'proxy', 'proxy']);
});
test('an explicit Edge window ignores a different saved browser without changing it', () => {
  const calls: string[] = [];
  const target = { accountId: 'selected', mode: 'edge-private' };
  const state = {
    pastedOAuthTargetRef: { current: target }, oauthSelectedActive: true,
    lostSavedLogin: false, changingSavedLogin: false,
    reauthTargetAccountId: target.accountId, oauthMethod: 'browser', oauthPrepareError: null,
    oauthTimeoutInfo: null, oauthUrl: 'https://example.invalid/authorize',
    oauthLoginIdRef: { current: 'login' }, oauthProxyEnabled: false,
    browser: { id: 'chrome' }, openOauthBrowser: (id: string) => calls.push(id),
    handleOpenAuthorizationBrowser: async (kind: string, privateWindow: boolean, id: string) => {
      calls.push([kind, privateWindow, id].join('/'));
    },
    handleOpenOauthIncognitoWindow: () => assert.fail('must not replace Edge with an embedded window'),
    setAddStatus: (status: string) => assert.equal(status, 'error'),
    setAddMessage: (message: string) => calls.push(message),
    t: (key: string) => key,
  };
  const launch = () => oauth('launchPastedAccount', { ...state })();
  launch();
  launch();
  state.pastedOAuthTargetRef.current = { ...target, mode: 'edge' };
  launch();
  launch();
  assert.deepEqual(calls, ['oauth/true/edge', 'edge']);
  assert.deepEqual(state.browser, { id: 'chrome' });
  state.oauthProxyEnabled = true;
  state.pastedOAuthTargetRef.current = target;
  launch();
  assert.equal(calls[2], 'codex.oauthProxy.deviceUnavailable');
  assert.equal(state.pastedOAuthTargetRef.current, null);
});

test('private launch failures never fall back to a regular window or change a later login', async () => {
  const failures: string[] = [];
  const target = { accountId: 'selected', mode: 'private' };
  const state = {
    pastedOAuthTargetRef: { current: target }, oauthSelectedActive: true,
    lostSavedLogin: false, changingSavedLogin: false,
    reauthTargetAccountId: target.accountId, oauthMethod: 'browser', oauthPrepareError: null,
    oauthTimeoutInfo: null, oauthUrl: 'https://example.org/authorize',
    oauthLoginIdRef: { current: 'first' }, oauthProxyEnabled: false,
    showAddModalRef: { current: true }, addTabRef: { current: 'oauth' },
    handleOpenAuthorizationBrowser: async () => { throw new Error('unavailable'); },
    openOauthBrowser: () => assert.fail('unexpected regular window'),
    setOauthSelectedError: (message: string) => failures.push(message),
    t: (key: string) => key, Error,
  };
  const launch = () => oauth('launchPastedAccount', { ...state })();
  launch();
  await settlePromises();
  assert.deepEqual(failures, ['unavailable']);
  state.pastedOAuthTargetRef.current = target;
  launch();
  state.oauthLoginIdRef.current = 'second';
  await settlePromises();
  assert.deepEqual(failures, ['unavailable']);
});

test('a failed, timed-out or changed sign-in cannot launch later when the URL arrives', () => {
  for (const interruption of [
    { oauthPrepareError: 'failed' }, { oauthTimeoutInfo: { expired: true } },
    { oauthMethod: 'device' }, { oauthSelectedActive: false },
    { reauthTargetAccountId: 'another' }, { lostSavedLogin: true }, { changingSavedLogin: true },
  ]) {
    const pastedOAuthTargetRef = { current: { accountId: 'selected', mode: 'private' } };
    const state = {
      pastedOAuthTargetRef, oauthSelectedActive: true, reauthTargetAccountId: 'selected',
      lostSavedLogin: false, changingSavedLogin: false,
      oauthMethod: 'browser', oauthPrepareError: null, oauthTimeoutInfo: null,
      oauthUrl: '', oauthLoginIdRef: { current: 'test-login' }, oauthProxyEnabled: false,
      openOauthBrowser: () => assert.fail('unexpected regular window'),
      handleOpenAuthorizationBrowser: () => assert.fail('unexpected private window'),
    };
    oauth('launchPastedAccount', { ...state, ...interruption })();
    assert.equal(pastedOAuthTargetRef.current, null);
    oauth('launchPastedAccount', { ...state, oauthUrl: 'https://example.invalid/authorize' })();
  }
});

function savedLoginFlow() {
  const choice = { id: 'a', email: 'a@example.invalid' };
  const row = { ...choice, authorization_status: 'pending', account_password: 'fixture-only' };
  const latest = { accounts: [row] };
  const cancellation = deferred<void>();
  const starting = deferred<void>();
  const calls: unknown[][] = [];
  const ctx: Record<string, any> = {
    accounts: [row], useCodexAccountStore: { getState: () => latest }, resolveSavedCodexLogin, Error,
    codexAddRevisionRef: { current: 1 }, dialogRevision: 1, changingSavedLogin: false,
    oauthProxyEnabled: false, oauthTimeoutInfo: null, oauthPrepareError: null,
    oauthSelectedActive: true, oauthMethod: 'browser', oauthProxyChanging: { current: false },
    openingBrowserLogin: { current: null }, oauthCompletingRef: { current: false },
    oauthCallbackSubmitting: false, savingPendingOAuthAccount: false, addStatus: 'idle',
    reauthTargetAccountId: '', savedLoginChoice: null, oauthProxyChangeSequence: { current: 1 },
    savedLoginChange: { current: null }, pastedOAuthTargetRef: { current: { accountId: 'other' } },
    showAddModalRef: { current: true }, addTabRef: { current: 'oauth' },
    oauthAttemptSeqRef: { current: 3 }, oauthCancelLoginId: { current: null },
    oauthLoginIdRef: { current: 'old' }, oauthActiveRef: { current: true },
    oauthStartTask: { current: starting.promise }, oauthUrl: 'https://example.invalid/oauth',
    EMPTY_CODEX_ACCOUNT_NOTE_FORM: { accountPassword: '', twoFactorSecret: '' },
    t: (key: string) => key,
    cancelOauthSession: (...args: unknown[]) => { calls.push(args); return cancellation.promise; },
  };
  for (const key of [
    'EdgeAttempt', 'ChangingSavedLogin', 'OauthCallbackInput', 'OauthUrlCopied', 'OauthRetryAction', 'OauthPrepareError',
    'OauthUrl', 'OauthTimeoutInfo', 'OauthCallbackError', 'DeviceAuthInfo', 'DeviceAuthError', 'DeviceAuthStarting',
    'OauthProxyDefaultAccountId', 'OauthProxyInput', 'OauthProxyFieldError', 'OauthProxyEnabled', 'OauthProxyReady',
    'OauthProxyUsesAccountExit', 'OauthProxyExitLabel', 'PendingOAuthEmailInput', 'PendingOAuthNoteForm',
    'PendingOAuthFieldErrors', 'AddStatus', 'AddMessage', 'SavedLoginChoice', 'ReauthTargetAccount', 'OauthSessionRevision',
  ]) ctx['set' + key] = (value: unknown) => { ctx[key] = value; };
  ctx.discardOauthForProxyChoice = oauth('discardOauthForProxyChoice', ctx);
  const select = oauth('selectSavedLogin', ctx);
  return { ctx, choice, calls, cancellation, starting, latest, select };
}

test('a restored account cannot revive the old authorization, even with the same id and email', async () => {
  for (const change of ['remove', 'rename', 'duplicate']) {
    const { ctx, choice, calls, starting, cancellation } = savedLoginFlow();
    const original = ctx.accounts[0];
    Object.assign(ctx, {
      savedLoginChoice: choice, reauthTargetAccountId: choice.id, retiredLogin: null,
      setRetiredLogin: (value: unknown) => { ctx.retiredLogin = value; },
      oauthCompletedAccountRef: { current: null },
    });
    const refresh = () => {
      ctx.pickedLogin = oauth('pickedLogin', ctx);
      ctx.lostSavedLogin = oauth('lostSavedLogin', ctx);
      oauth('retireMissingLogin', ctx)();
    };
    refresh();
    assert.equal(ctx.pickedLogin, original);
    ctx.accounts = change === 'remove' ? [] : change === 'rename'
      ? [{ ...original, email: 'another@example.invalid' }] : [original, { ...original }];
    refresh();
    assert.equal(ctx.lostSavedLogin, true);
    assert.equal(ctx.oauthLoginIdRef.current, null);
    assert.equal(ctx.pastedOAuthTargetRef.current, null);
    assert.equal(ctx.OauthUrl, null);
    assert.equal(ctx.OauthCallbackInput, '');
    assert.equal(ctx.oauthAttemptSeqRef.current, 4);
    ctx.accounts = [original];
    refresh();
    assert.equal(ctx.pickedLogin, null);
    assert.equal(ctx.lostSavedLogin, true);
    assert.deepEqual(calls, [['old', 'account_changed']]);
    cancellation.resolve();
    starting.resolve();
    await settlePromises();
    ctx.savedLoginChoice = { ...choice };
    refresh();
    assert.equal(ctx.pickedLogin, original);
    assert.equal(ctx.lostSavedLogin, false);
    assert.equal(ctx.retiredLogin, null);
  }
});

test('an account refresh during successful OAuth finalization does not cancel the exchange', () => {
  for (const change of [{ oauthCompletingRef: { current: true } }, { addStatus: 'success' }]) {
    const { ctx, choice, calls } = savedLoginFlow();
    Object.assign(ctx, change, { savedLoginChoice: choice, retiredLogin: null, lostSavedLogin: true });
    oauth('retireMissingLogin', ctx)();
    assert.deepEqual(calls, []);
    assert.equal(ctx.oauthLoginIdRef.current, 'old');
    assert.equal(ctx.oauthAttemptSeqRef.current, 3);
  }
});

test('a preparation failure has a retry even without a timeout, except when a dedicated action is shown', () => {
  for (const [port, proxy, ready, expected] of [
    [null, false, false, true], [1455, false, false, false],
    [null, true, false, false], [null, true, true, true],
  ]) {
    assert.equal(dialog('canRetryPreparation', {
      oauthPortInUse: port, oauthProxyEnabled: proxy, oauthProxyReady: ready,
    }), expected);
  }
});

test('reopening after a failed close offers retry and waits for cancellation before preparing the current account once', async () => {
  const { ctx, choice, calls, cancellation } = savedLoginFlow();
  const retryCancel = deferred<void>();
  Object.assign(ctx, {
    oauthCancelTask: { current: null }, oauthCompletedAccountRef: { current: null },
    oauthStartTask: { current: null }, lostSavedLogin: false, loginBinding: choice,
    oauthProxyEnabled: false, oauthProxyUsesAccountExit: false, oauthProxyInput: '',
    setOauthCallbackSubmitting() {}, setOauthPortInUse() {},
    oauthStartProxyArgs: () => ({}), oauthProxyUseAfterStart: () => null,
    codexService: {
      cancelCodexOAuthLogin: (id: string) => {
        calls.push(['cancel', id]);
        return calls.length === 1 ? cancellation.promise : retryCancel.promise;
      },
      startCodexOAuthLogin: async (_proxy: unknown, _account: unknown, binding: unknown) => {
        calls.push(['start', binding]);
        return { loginId: 'new', authUrl: 'https://example.invalid/new' };
      },
    },
  });
  ctx.cancelOauthSession = oauth('cancelOauthSession', ctx);
  const prepare = oauth('prepareOauthUrl', ctx);
  const refresh = oauth('handleRetryOauthAfterTimeout', ctx);
  const closing = ctx.cancelOauthSession('old', 'modal_closed');
  ctx.oauthLoginIdRef.current = null;
  ctx.oauthActiveRef.current = false;
  prepare();
  assert.equal(ctx.OauthPrepareError, undefined);
  cancellation.reject(new Error('offline'));
  await assert.rejects(closing, /offline/);
  await settlePromises();
  prepare();
  assert.equal(ctx.OauthPrepareError, 'codex.oauth.browserMode.sessionInvalid');
  assert.deepEqual(calls, [['cancel', 'old']]);
  const refreshing = refresh();
  await refresh();
  prepare();
  assert.deepEqual(calls, [['cancel', 'old'], ['cancel', 'old']]);
  retryCancel.resolve();
  await refreshing;
  assert.equal(ctx.OauthPrepareError, null);
  assert.equal(ctx.oauthCancelLoginId.current, null);
  // The effect rechecks a disappeared selection before it can start anything.
  ctx.lostSavedLogin = true;
  prepare();
  assert.equal(calls.length, 2);
  ctx.lostSavedLogin = false;
  prepare();
  prepare();
  await settlePromises();
  assert.deepEqual(calls, [['cancel', 'old'], ['cancel', 'old'], ['start', choice]]);
  assert.equal(ctx.oauthLoginIdRef.current, 'new');
  assert.equal(ctx.OauthUrl, 'https://example.invalid/new');
});

test('changing the OAuth email retires the active and in-flight requests and discards unsaved notes', async () => {
  const flow = savedLoginFlow();
  const { ctx, choice, calls, cancellation, starting, latest, select } = flow;
  const switching = select(choice);
  assert.equal(ctx.ChangingSavedLogin, true);
  assert.equal(ctx.OauthUrl, null);
  assert.equal(ctx.pastedOAuthTargetRef.current, null);
  assert.equal(ctx.oauthAttemptSeqRef.current, 4);
  assert.equal(ctx.OauthCallbackInput, '');
  await select(choice);
  assert.deepEqual(calls, [['old', 'account_changed']]);
  cancellation.resolve();
  await settlePromises();
  assert.equal(ctx.ReauthTargetAccount, undefined);
  latest.accounts = [{ ...latest.accounts[0], account_password: 'new-value' }];
  starting.resolve();
  await switching;
  assert.equal(ctx.ReauthTargetAccount, latest.accounts[0]);
  assert.deepEqual({ ...ctx.SavedLoginChoice }, choice);
  assert.equal(ctx.PendingOAuthNoteForm, ctx.EMPTY_CODEX_ACCOUNT_NOTE_FORM);
  assert.equal(ctx.PendingOAuthEmailInput, '');
  assert.equal(ctx.ChangingSavedLogin, false);
  assert.equal(ctx.oauthProxyChanging.current, false);
  ctx.reauthTargetAccountId = choice.id;
  ctx.savedLoginChoice = choice;
  await select(null);
  assert.equal(ctx.ReauthTargetAccount, null);
  assert.equal(ctx.SavedLoginChoice, null);
});

test('a late choice cannot replace a different request, removed account or same-email replacement', async () => {
  for (const change of ['close', 'switch', 'remove', 'replace', 'rename', 'error']) {
    const { ctx, choice, cancellation, starting, latest, select } = savedLoginFlow();
    const switching = select(choice);
    starting.resolve();
    if (change === 'close') ctx.showAddModalRef.current = false;
    if (change === 'switch') ctx.oauthProxyChangeSequence.current++;
    if (change === 'remove') latest.accounts = [];
    if (change === 'replace') latest.accounts[0].id = 'different';
    if (change === 'rename') latest.accounts[0].email = 'different@example.invalid';
    if (change === 'error') cancellation.reject(new Error('private-detail'));
    else cancellation.resolve();
    await switching;
    assert.equal(ctx.ChangingSavedLogin, false);
    assert.equal(ctx.ReauthTargetAccount, undefined);
    assert.equal(ctx.SavedLoginChoice, undefined);
    if (['remove', 'replace', 'rename'].includes(change)) {
      assert.equal(ctx.OauthPrepareError, 'codex.token.selectionGone');
    }
    if (change === 'error') assert.equal(ctx.OauthPrepareError, 'codex.token.selectionFailed');
    if (change === 'switch') assert.equal(ctx.oauthProxyChanging.current, true);
  }
});

test('a fixed account, proxy change, exchange or device flow cannot be replaced from the email dropdown', async () => {
  for (const condition of [
    { reauthTargetAccountId: 'fixed' }, { oauthProxyChanging: { current: true } },
    { oauthCompletingRef: { current: true } }, { oauthMethod: 'device' }, { addStatus: 'loading' },
    { openingBrowserLogin: { current: 'active' } }, { savingPendingOAuthAccount: true },
  ]) {
    const flow = savedLoginFlow();
    Object.assign(flow.ctx, condition);
    flow.cancellation.resolve();
    flow.starting.resolve();
    await flow.select(flow.choice);
    assert.deepEqual(flow.calls, []);
    assert.equal(flow.ctx.SavedLoginChoice, undefined);
  }
});

test('normal, private and built-in launches share one busy guard and keep the selected browser', async () => {
  const { ctx, choice } = savedLoginFlow();
  const calls: unknown[][] = [];
  const opening = deferred<void>();
  Object.assign(ctx, {
    lostSavedLogin: false, reauthTargetAccountId: choice.id, browser: { id: 'edge' },
    setOpeningChromeLoginId() {}, setOauthSelectedError() {},
    codexService: {
      openCodexOAuthIncognitoBrowser: async (...args: unknown[]) => { calls.push(['private', ...args]); await opening.promise; },
      openCodexOAuthBrowser: async (...args: unknown[]) => { calls.push(['browser', ...args]); },
      openCodexOAuthIncognitoWindow: async (...args: unknown[]) => { calls.push(['internal', ...args]); },
    },
  });
  const external = oauth('handleOpenAuthorizationBrowser', ctx);
  ctx.handleOpenAuthorizationBrowser = external;
  const normal = oauth('openOauthBrowser', ctx);
  const internal = oauth('handleOpenOauthIncognitoWindow', ctx);
  const pending = external('oauth', true);
  await normal('edge');
  await internal(choice.id);
  assert.deepEqual(calls, [['private', ctx.oauthUrl, 'edge']]);
  opening.resolve();
  await pending;
  await normal(null);
  await normal('edge');
  await internal('wrong');
  await internal();
  assert.deepEqual(calls, [
    ['private', ctx.oauthUrl, 'edge'], ['browser', 'old', null],
    ['browser', 'old', 'edge'], ['internal', ctx.oauthUrl, choice.id],
  ]);
  ctx.lostSavedLogin = true;
  await normal('edge');
  await internal();
  await assert.rejects(external('oauth', true), /sessionInvalid/);
  assert.equal(calls.length, 4);
});

test('only a matching Edge launch can show setup and retry clears the alert even for the same OAuth request', async () => {
  const { ctx, choice } = savedLoginFlow();
  type Attempt = { surface: string; missed: boolean } | null;
  let attempt: Attempt = null;
  const current = (): Attempt => attempt;
  let surface = 0;
  Object.assign(ctx, {
    lostSavedLogin: false, savedLoginChoice: choice, reauthTargetAccountId: choice.id,
    setOpeningChromeLoginId() {},
    setEdgeAttempt(value: Attempt | ((prior: Attempt) => Attempt)) { attempt = typeof value === 'function' ? value(attempt) : value; },
    codexService: {
      openCodexSavedLoginBrowser: async () => String(++surface),
      openCodexOAuthIncognitoWindow: async () => {},
    },
  });
  const launch = oauth('handleOpenAuthorizationBrowser', ctx);
  const timeout = oauth('reportMissingEdge', ctx);
  timeout('1');
  assert.equal(current(), null);
  await launch('oauth', true, 'edge');
  timeout('wrong');
  assert.equal(current()?.missed, false);
  timeout('1');
  assert.equal(current()?.missed, true);
  await launch('oauth', false, 'edge');
  timeout('1');
  assert.equal(current()?.missed, false);
  timeout('2');
  assert.equal(current()?.missed, true);
  await oauth('handleOpenOauthIncognitoWindow', ctx)();
  timeout('2');
  assert.equal(current(), null);
});

test('selected browser requests carry only the current account choice and launch mode, including Edge InPrivate', async () => {
  const { ctx, choice } = savedLoginFlow();
  const calls: unknown[][] = [];
  Object.assign(ctx, {
    lostSavedLogin: false, savedLoginChoice: choice, reauthTargetAccountId: choice.id, browser: { id: 'edge' },
    setOpeningChromeLoginId() {}, setOauthSelectedError() {},
    codexService: {
      openCodexSavedLoginBrowser: async (...args: unknown[]) => { calls.push(args); },
      openCodexOAuthIncognitoBrowser: async (...args: unknown[]) => { calls.push(['device', ...args]); },
    },
  });
  const external = ctx.handleOpenAuthorizationBrowser = oauth('handleOpenAuthorizationBrowser', ctx);
  const normal = oauth('openOauthBrowser', ctx);
  await normal('edge');
  await normal(null);
  await external('oauth', true);
  await external('oauth', true, 'firefox');
  ctx.browser = null;
  await external('oauth', true);
  ctx.oauthMethod = 'device';
  ctx.deviceAuthInfo = { verificationUrl: 'https://example.invalid/device' };
  await external('device', true, 'edge');
  assert.deepEqual(calls, [
    ['old', choice, 'edge', false], ['old', choice, null, false],
    ['old', choice, 'edge', true], ['old', choice, 'firefox', true], ['old', choice, null, true],
    ['device', ctx.deviceAuthInfo.verificationUrl, 'edge'],
  ]);
});

test('the start and browser commands serialize a minimal identity even when given an entire account', async () => {
  const calls: unknown[] = [];
  const service = loadHookModule(new URL('../services/codexService.ts', import.meta.url), {
    '@tauri-apps/api/core': { invoke: async (name: string, args: unknown) => { calls.push([name, args]); } },
    './codexRemoteServiceDiscovery': {}, '../stores/useCodexPathRecoveryStore': {},
    '../utils/codexProxyEnginePrerequisite': {}, '../utils/codexSwitchAuthFailure': {},
    './codexLaunchPreviewConfigService': {},
  }).exports;
  const savedLogin = { id: 'a', email: 'a@example.invalid' };
  const row = { ...savedLogin, account_password: 'fixture', two_factor_secret: 'fixture', tokens: { access_token: 'fixture' } };
  await service.startCodexOAuthLogin(undefined, row.id, row);
  await service.openCodexSavedLoginBrowser('active', row, 'edge', true);
  assert.deepEqual(JSON.parse(JSON.stringify(calls)), [
    ['codex_oauth_login_start', { savedLogin, proxyUrl: null, reauthAccountId: row.id }],
    ['codex_open_saved_login_browser', { loginId: 'active', savedLogin, browserId: 'edge', incognito: true }],
  ]);
});

test('a stale selection cannot open a browser after a proxy change, exchange, expiry or dialog replacement', async () => {
  for (const change of [
    { changingSavedLogin: true }, { lostSavedLogin: true }, { oauthProxyEnabled: true },
    { oauthCompletingRef: { current: true } }, { oauthCallbackSubmitting: true },
    { oauthMethod: 'device' }, { oauthTimeoutInfo: {} }, { oauthPrepareError: 'error' },
    { codexAddRevisionRef: { current: 2 } }, { showAddModalRef: { current: false } },
  ]) {
    const { ctx, choice } = savedLoginFlow();
    Object.assign(ctx, { lostSavedLogin: false, savedLoginChoice: choice }, change);
    await assert.rejects(oauth('handleOpenAuthorizationBrowser', ctx)('oauth', true, 'edge'), /sessionInvalid/);
    assert.equal(ctx.openingBrowserLogin.current, null);
  }
});

test('failed Edge launch can be retried and a late failure cannot overwrite the next dialog', async () => {
  const { ctx, choice } = savedLoginFlow();
  const late = deferred<void>();
  const messages: string[] = [];
  let attempts = 0;
  Object.assign(ctx, {
    lostSavedLogin: false, savedLoginChoice: choice, reauthTargetAccountId: choice.id,
    setOpeningChromeLoginId() {}, setOauthSelectedError(message: string | null) { if (message) messages.push(message); },
    codexService: { openCodexSavedLoginBrowser: async () => {
      attempts++;
      if (attempts === 1) throw new Error('CODEX_PRIVATE_BROWSER_UNAVAILABLE');
      await late.promise;
    } },
  });
  ctx.handleOpenAuthorizationBrowser = oauth('handleOpenAuthorizationBrowser', ctx);
  const normal = oauth('openOauthBrowser', ctx);
  await normal('edge');
  assert.equal(ctx.openingBrowserLogin.current, null);
  assert.deepEqual(messages, ['codex.oauth.browserMode.unavailable']);
  const retry = normal('edge');
  await normal('edge');
  assert.equal(attempts, 2);
  ctx.codexAddRevisionRef.current++;
  ctx.oauthLoginIdRef.current = 'new';
  ctx.openingBrowserLogin.current = 'new';
  late.reject(new Error('CODEX_PRIVATE_BROWSER_SESSION_INVALID'));
  await retry;
  assert.deepEqual(messages, ['codex.oauth.browserMode.unavailable']);
  assert.equal(ctx.openingBrowserLogin.current, 'new');
});
