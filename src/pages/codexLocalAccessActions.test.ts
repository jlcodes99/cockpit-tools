import assert from 'node:assert/strict';
import { createAddDialogSession } from '../utils/addDialogSession';
import { resolveCodexAutofillKeyId } from '../utils/codexModelProviderKeyConfig';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import vm from 'node:vm';
import ts from 'typescript';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { formatCodexProviderImportError, invalidateCodexModelProviderCache } from '../services/codexModelProviderService';
import { syncImportedCodexApiKeys } from '../services/codexApiKeyUsageRefreshService';
import {
  filterCodexLocalAccessAccountIds,
  resolveCodexLocalAccessInitialAccountIds,
  resolveCodexMemberImagePolicy,
  resolveImportedCodexAccountIdsForLocalAccess,
} from '../utils/codexLocalAccessAccounts.ts';
import { isCodexApiKeyAccount, isCodexNewApiAccount, type CodexAccount } from '../types/codex';
import { parseCodexSwitchAuthFailure } from '../utils/codexSwitchAuthFailure';
import { chatGptPlanSourceMemberIds } from '../utils/chatgptPlanOverview';

// Exercise the production handlers without mounting their unrelated page UI.
function handler(file: string, name: string, context: Record<string, unknown>) {
  const source = ts.createSourceFile(file, readFileSync(new URL(file, import.meta.url), 'utf8'),
    ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
  let initializer: ts.Expression | undefined;
  function visit(node: ts.Node) {
    if ((ts.isVariableDeclaration(node) || ts.isPropertyAssignment(node)) && node.name.getText(source) === name) {
      initializer = node.initializer;
    }
    if (ts.isFunctionDeclaration(node) && node.name?.getText(source) === name && node.body) {
      initializer = ts.factory.createFunctionExpression(
        node.modifiers?.filter((modifier) => modifier.kind === ts.SyntaxKind.AsyncKeyword),
        node.asteriskToken, undefined, node.typeParameters, node.parameters, node.type, node.body,
      );
    }
    ts.forEachChild(node, visit);
  }
  visit(source);
  assert.ok(initializer, `Missing production handler: ${name}`);
  const callback = ts.isCallExpression(initializer) ? initializer.arguments[0] : initializer;
  const expression = ts.createPrinter().printNode(ts.EmitHint.Expression, callback, source);
  const compiled = ts.transpileModule(`(${expression})`, {
    compilerOptions: { target: ts.ScriptTarget.ES2022 },
  }).outputText;
  return vm.runInNewContext(compiled, context) as (...args: unknown[]) => Promise<unknown>;
}

function harness(file: string, name: string, enabled: boolean, confirmResult = true) {
  const calls: { enabled: boolean[]; activate: unknown[]; confirm: string[]; busy: boolean[]; resetTestChat: number } = {
    enabled: [], activate: [], confirm: [], busy: [], resetTestChat: 0,
  };
  const next = { collection: { enabled: !enabled } };
  const state: { value: unknown } = { value: null };
  const messages: string[] = [];
  const errors: string[] = [];
  const context = {
    DEFAULT_CODEX_INSTANCE_ID: "__default__",
    collection: { enabled }, localAccessCollection: { enabled },
    mountedRef: { current: true },
    t: (key: string, options?: { error?: string }) => [key, options?.error].filter(Boolean).join(' '),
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
    setLocalAccessLaunchCurrent() {},
    setMessage({ text }: { text: string }) { messages.push(text); },
    setError(text: string) { if (text) errors.push(text); },
    setNotice(text: string) { if (text) messages.push(text); },
    resetTestChat: () => { calls.resetTestChat += 1; },
    fetchCurrentAccount: async () => {}, refreshApiServiceCurrent: async () => {},
    runAction: async (action: () => Promise<void>) => { await action(); return true; },
    presentWindowsOperationError: () => false,
  };
  return { action: handler(file, name, context), calls, state, next, messages, errors, t: context.t };
}

test('external Codex import saves keys with API service sync off and only activates the correct quota path', async () => {
  const file = './useCodexAccountsBaseController.tsx';
  const synced: string[] = [];
  const refreshed: string[] = [];
  const key = { id: 'key', auth_mode: 'apikey', openai_api_key: 'fixture-key', api_base_url: 'https://relay.example.test' };
  const page = { t: (id: string, opts?: { error: string }) => [id, opts?.error].filter(Boolean).join(' ') };
  const sync = handler(file, 'syncImportedProviders', {
    page, formatCodexProviderImportError,
    syncImportedCodexApiKeys: async (accounts: CodexAccount[]) => synced.push(...accounts.map(account => account.id)),
  });
  await sync([key]);
  await handler(file, 'handleExternalImportedAccounts', { readCodexImportSyncApiService: () => false })([key.id]);
  assert.deepEqual(synced, [key.id]);
  const refresh = handler(file, 'refreshToken', {
    page, isCodexApiKeyAccount, isCodexNewApiAccount,
    refreshCodexQuotaWithFeedback: (run: () => unknown) => run(),
    store: { refreshQuota: async (id: string) => refreshed.push(id) },
  });
  await refresh(key.id, key);
  await refresh('oauth', { id: 'oauth', auth_mode: 'oauth' });
  await refresh('special', { ...key, id: 'special', api_provider_id: 'cockpit_api' });
  assert.deepEqual(refreshed, ['oauth', 'special']);
  const broken = handler(file, 'syncImportedProviders', {
    page, formatCodexProviderImportError,
    syncImportedCodexApiKeys: async () => { throw new SyntaxError('bad data: fixture-key'); },
  });
  await assert.rejects(broken([key]), error => {
    assert.match(String(error), /codex.import.providerSyncFailed.*invalidJson/);
    assert.doesNotMatch(String(error), /fixture-key/);
    return true;
  });
});

test('Codex imports skip unrelated provider storage and continue API sync on provider errors', async (test) => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: {} });
  invalidateCodexModelProviderCache();
  const reads: string[] = [];
  mockIPC((command) => {
    reads.push(command);
    return 'invalid-provider-secret';
  });
  test.after(() => {
    invalidateCodexModelProviderCache();
    clearMocks();
    Reflect.deleteProperty(globalThis, 'window');
  });
  const file = './useCodexAccountsAccessController.tsx';
  const oauth = { id: 'oauth', auth_mode: 'oauth', tokens: { access_token: 'token' } };
  const key = { id: 'key', auth_mode: 'apikey', api_provider_mode: 'openai_builtin', openai_api_key: 'fixture' };
  const notified: string[] = [];
  const synced: string[][] = [];
  const messages: string[] = [];
  const t = (id: string, options?: { error?: string }) => [id, options?.error].filter(Boolean).join(' ');
  const notifyImportedAccounts = handler(file, 'notifyImportedAccounts', {
    formatCodexProviderImportError, t, syncImportedCodexApiKeys,
    emitAccountsChanged: async ({ reason }: { reason: string }) => notified.push(reason),
  });
  const importProxy = { sourceId: 'source', itemId: 'node', groupId: null, selections: {} };
  const context = {
    t, notifyImportedAccounts, fetchAccounts() {}, assignCodexAccountsToTargetGroup() {}, importProxy,
    codexService: {
      importCodexFromLocal: async (_id: string, choice: unknown) => {
        assert.equal(choice, importProxy);
        return oauth;
      },
      importCodexFromJson: async (value: string, choice: unknown) => {
        assert.equal(choice, importProxy);
        if (value === 'bad') throw new Error('invalid account');
        return [oauth, key];
      },
      confirmCodexBatchImport: async () => ({ imported: [oauth, key], tagFailures: [] }),
    },
    syncImportedAccountsToApiService: async (ids: string[]) => { synced.push(Array.from(ids)); },
  };
  const local = await handler(file, 'importCodexLocalAccount', context)(null);
  assert.deepEqual(JSON.parse(JSON.stringify(local)), { account: oauth, warning: '' });
  assert.deepEqual(reads, []);

  await handler(file, 'performTokenImport', {
    ...context, resolveImportedCodexAccountIdsForLocalAccess, syncImportedToApiService: true,
    setImporting() {}, setTokenImportProgress() {}, setSavedMfaRecords() {}, upsertSavedMfaRecords: async () => [],
    splitCodexImportPayloads: () => ['valid', 'bad'],
    page: {
      beginAddAttempt: createAddDialogSession(() => {}, (value) => messages.push(value), assert.fail).begin,
      setAddStatus() {}, setAddMessage: (message: string) => messages.push(message),
    },
  })('mixed');
  const pasted = messages[messages.length - 1];
  assert.match(pasted, /codex.token.importPartial/);
  assert.match(pasted, /codex.import.providerSyncFailed/);
  assert.doesNotMatch(pasted, /invalid-provider-secret/);

  let batchWarning = '';
  let cleaned = false;
  await handler(file, 'handleConfirmBatchImport', {
    ...context, batchImportSelectedIds: ['item'], batchImportSelectableIdSet: new Set(['item']),
    batchImportSessionId: 'session', batchImportTargetGroupId: null, batchImportCheckQuota: false, batchImportTagsInput: '',
    setBatchImportBusy() {}, setBatchImportProgress() {}, setBatchImportResult() {}, reloadCodexGroups() {},
    setBatchImportError: (message: string) => { batchWarning = message; },
    cleanupBatchImportListeners: () => { cleaned = true; },
    syncImportedAccountsToApiService: async (ids: string[]) => {
      synced.push(Array.from(ids));
      throw new Error('API unavailable');
    },
  })();
  assert.match(batchWarning, /codex.import.providerSyncFailed/);
  assert.match(batchWarning, /codex.importApiService.syncFailed API unavailable/);
  assert.equal(cleaned, true);
  assert.deepEqual(reads, ['load_codex_model_providers', 'load_codex_model_providers']);
  assert.deepEqual(synced, [['oauth'], ['oauth', 'key'], ['oauth', 'key']]);
  assert.deepEqual(notified, ['import', 'import', 'import']);
});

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
      assert.equal(h.calls.resetTestChat, file === './CodexApiServicePage.tsx' && enabled ? 1 : 0);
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

test('a key can override switch notices and return to the service default', async () => {
  const page = './CodexApiServicePage.tsx';
  const draftFrom = handler(page, 'apiKeyPolicyDraftFromValue', {
    budgetDraft: () => ({}), serializeModelRules: () => '', apiKeyInheritsAccountPool: () => true,
  });
  const dirty = handler(page, 'apiKeyPolicyDraftIsDirty', {
    apiKeyPolicyDraftFromValue: draftFrom, sameStringList: handler(page, 'sameStringList', {}),
  });
  for (const mode of [undefined, 'off', 'simple', 'detailed', 'full']) {
    const key = { switchNoticeMode: mode };
    const draft = await draftFrom(key) as { switchNoticeMode: string };
    assert.equal(draft.switchNoticeMode, mode ?? 'inherit');
    assert.equal(await dirty(key, draft), false);
    assert.equal(await dirty(key, { ...draft, switchNoticeMode: mode ? 'inherit' : 'off' }), true);
  }
});

test('saving routing options sends the mapping draft and accepts the persisted state', async () => {
  for (const enabled of [false, true]) {
    const calls: any[] = [];
    const next = { collection: { sessionIdentityMappingEnabled: enabled } };
    let saved: unknown;
    const busy: boolean[] = [];
    const action = handler('./CodexApiServicePage.tsx', 'handleSaveRoutingOptions', {
      switchNoticeModeDraft: "detailed",
      sessionIdentityMappingEnabledDraft: enabled,
      sessionAffinityDraft: true, sessionAffinityTtlDraft: '3600',
      responsesWebsocketsEnabledDraft: false, chatClientToolSearchDraft: enabled, chatSkipOldReasoningDraft: !enabled, maxRetryCredentialsDraft: '0', maxRetryIntervalDraft: '3',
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
    assert.equal(calls[0].switchNoticeMode, "detailed");
    assert.equal(calls[0].sessionIdentityMappingEnabled, enabled);
    assert.equal(calls[0].chatClientToolSearch, enabled);
    assert.equal(calls[0].chatSkipOldReasoning, !enabled);
    assert.equal(calls[0].sessionAffinity, true);
    assert.equal(saved, next);
    assert.deepEqual(busy, [true, false]);
  }
});


test('account preview opens without switching and manages service membership by the original account ID', async () => {
  const calls: string[] = [];
  const account = { id: 'source', email: 'example@example.org', account_password: 'private' };
  const open = handler('./useCodexAccountsAccessController.tsx', 'openAccountLaunchPreview', {
    LOCAL_ENVIRONMENT_ID:'local', useRemoteEnvironmentStore:{getState:()=>({activeEnvironmentId:'local'})}, setLaunchPreviewEnvironmentId() {},
    restoreLaunchPreviewInstanceId: (id: string) => calls.push('instance:' + id),
    setLaunchPreviewCliIntent: (flag: boolean) => calls.push('cli:' + flag),
    setLaunchPreviewAccount: (item: typeof account) => calls.push('preview:' + item.id),
  });
  await open(account);
  assert.deepEqual(calls, ['instance:source', 'cli:false', 'preview:source']);
  for (const member of ['', 'source', 'chatgpt_plan_abc']) {
    const build = handler('./useCodexAccountsOverviewController.tsx', 'buildAccountLaunchPreviewActions', {
      accounts: [account], chatGptPlanSourceMemberIds,
      planOverview: { accounts: [{ id: 'abc', source_account_id: account.id, source_binding_valid: true }] },
      resolvePresentation: () => ({ displayName: account.email, quotaItems: [] }),
      isCodexApiKeyAccount: () => false, isCodexNewApiAccount: () => false,
      isPendingOAuthCodexAccount: () => false, resolveSubscriptionPresentation: () => null,
      resolveQuotaErrorMeta: () => ({}), maskAccountText: (value: string) => value && '***',
      acpSource: () => undefined, localAccessAccountIdSet: new Set(member ? [member] : []),
      addingLocalAccessAccountId: null, canDirectlyAddLocalAccessAccount: () => !member,
      t: (key: string) => key, renderResetCreditControls: () => null, refreshing: null,
      cliLaunchingAccountId: null,
      handleRemoveLocalAccessAccount: (id: string, view: string) => calls.push(`remove:${id}:${view}`),
      handleAddLocalAccessAccount: (id: string, view: string) => calls.push(`add:${id}:${view}`),
    });
    const actions = await build(account) as Array<{ id: string; description: string; onAction: () => void }>;
    assert.ok(actions.every(action => !/example@|private/.test(action.description)));
    const service = actions.find(action => action.id === 'api-service-membership');
    assert.ok(service);
    await service.onAction();
    assert.equal(calls.pop(), member ? 'remove:source:preview' : 'add:source:preview');
  }
});

test('editing only a display name skips credential writes, and retrying local storage never replays a saved note', async () => {
  const calls: string[] = [];
  const noop = () => {};
  const edits = { alias: true, details: false };
  const form = { alias: 'New', note: 'Project', twoFactorSecret: 'untouched' };
  let storageFailed = false;
  const submit = handler('./useCodexAccountsBaseController.tsx', 'handleSubmitAccountNote', {
    activeAccountNoteMode: 'account', activeAccountNoteSaving: false, accountNoteReadStatus: 'ready',
    editingAccountNoteId: 'right', activeAccountNoteForm: form, accountNoteEdits: { current: edits },
    activeAccountUsesPersonalAccessToken: false, EMPTY_CODEX_ACCOUNT_NOTE_FORM: {},
    useCodexAccountStore: { getState: () => ({ accounts: [{ id: 'other' }, { id: 'right' }] }) },
    store: { updateAccountNote: async (id: string, values: object) => {
      assert.ok(!('alias' in values));
      calls.push('note:' + id);
    } },
    saveCodexAccountAlias: (id: string, value: string) => {
      if (storageFailed) throw new Error('disk');
      calls.push(`alias:${id}:${value}`);
    },
    t: (key: string) => key, setMessage: () => calls.push('saved'),
    setAccountNoteError: (message: string) => { if (message) calls.push(message); },
    setSavingAccountNote: noop, setAccountNoteFieldErrors: noop, setEditingAccountNoteForm: noop,
    setEditingAccountNoteId: noop, setPendingOAuthNoteModalOpen: noop, setAccountNoteCopiedKey: noop,
    setAccountNoteMfaPickerOpen: noop, resetAccountNoteMailPreview: noop,
  });
  await submit();
  assert.deepEqual(calls.splice(0), ['alias:right:New', 'saved']);
  edits.details = true;
  storageFailed = true;
  form.twoFactorSecret = '';
  await submit();
  assert.deepEqual(calls.splice(0), ['note:right', 'codex.accountAlias.error']);
  storageFailed = false;
  await submit();
  assert.deepEqual(calls, ['alias:right:New', 'saved']);
});

test('a platform card adds the source member without requiring a Codex account row', async () => {
  for (const platform of ['antigravity', 'workbuddy']) {
    const member = `${platform}-oauth:source`;
    const requested: string[][] = [];
    const progress: (string | null)[] = [];
    const events: string[] = [];
    const messages: string[] = [];
    const state = { collection: { accountIds: [member] } };
    let applied: unknown;
    const add = handler('./useCodexAccountsLocalAccessController.tsx', 'handleAddLocalAccessAccount', {
      accounts: [], addingLocalAccessAccountId: null,
      setAddingLocalAccessAccountId: (id: string | null) => progress.push(id),
      codexLocalAccessService: {
        appendCodexLocalAccessAccounts: async (ids: string[]) => {
          requested.push(Array.from(ids));
          return { state };
        },
      },
      setLocalAccessState: (next: unknown) => { applied = next; },
      ensureLocalAccessEntryVisible: async () => {},
      Event,
      window: { dispatchEvent: (event: Event) => events.push(event.type) },
      setMessage: (message: { text: string }) => messages.push(message.text),
      t: (key: string) => key,
    });
    await add(member);
    assert.deepEqual(requested, [[member]]);
    assert.deepEqual(progress, [member, null]);
    assert.equal(applied, state);
    assert.deepEqual(events, ['codex-local-access-state-updated']);
    assert.deepEqual(messages, ['codex.localAccess.saveSuccess']);
  }
});

test('saving affinity during a partial read keeps saved members and routing, but never adds unknown accounts', async () => {
  const collection = { accountIds: ['a', 'b', 'paused'], pausedAccountIds: ['paused'] };
  const accounts = [{ id: 'a', auth_mode: 'apikey' }] as CodexAccount[];
  const selected = new Set(resolveCodexLocalAccessInitialAccountIds(
    collection.accountIds, accounts, true, collection,
  ));
  assert.deepEqual([...selected], collection.accountIds);
  const requests: unknown[][] = [];
  const errors: string[] = [];
  const save = handler('../utils/codexApiServiceMemberSelection.ts', 'saveCodexApiServiceMembers', {
    filterCodexLocalAccessAccountIds,
    saveCodexLocalAccessAccounts: async (...args: unknown[]) => requests.push(args),
  });
  const t = (key: string) => key;
  const submit = handler('../components/CodexLocalAccessModal.tsx', 'handleSaveMembers', {
    accountsLoaded: true, memberSaveInFlight: { current: false }, memberSaveEpoch: { current: 1 },
    setError: (error: string) => { if (error) errors.push(error); },
    setNotice() {}, setSessionAffinityTtlError() {}, setMemberSavePending() {}, onClose() {},
    selected, collection, completeLocalAccessAccounts: accounts,
    localAccessAccountById: new Map(accounts.map(account => [account.id, account])),
    sessionAffinityTtlSeconds: '600', sessionAffinity: false, sessionIdentityMappingEnabled: true, switchNoticeMode: 'off', chatClientToolSearch: true, chatSkipOldReasoning: true,
    customRoutingDraft: { b: { isBackup: true } }, customRoutingRuleByAccountId: new Map(),
    imageGenerationPolicies: {}, filterCodexLocalAccessAccountIds, resolveCodexMemberImagePolicy, t,
    onSaveAccounts: (options: { accountIds: string[] }) => save(options.accountIds, accounts, collection, options, t),
  });
  await submit();
  assert.deepEqual(errors, []);
  assert.deepEqual(JSON.parse(JSON.stringify(requests[0].slice(0, 4))), [collection.accountIds, ['b'], [], false]);
  assert.equal(requests[0][8], 'off');
  assert.equal(requests[0][9], true);
  assert.equal(requests[0][10], true);
  selected.delete('b');
  await submit();
  assert.deepEqual(requests[1][0], ['a', 'paused']);
  selected.add('unknown');
  await submit();
  assert.deepEqual(errors, ['codex.localAccess.noEligibleAccountsSelected']);
  assert.equal(requests.length, 2);
});

test('both member entry points save selected Free accounts regardless of the legacy flag', async () => {
  const memberIds = ['codex-member', 'antigravity-oauth:existing', 'antigravity-oauth:new', 'codex-free', 'workbuddy-oauth:free'];
  const accounts = [
    ...memberIds.slice(0, 3).map((id) => ({ id, auth_mode: 'apikey' })),
    { id: 'codex-free', auth_mode: 'oauth', plan_type: 'FREE' },
    { id: 'workbuddy-oauth:free', auth_mode: 'apikey', plan_type: 'FREE' },
    { id: 'unselected-free', auth_mode: 'oauth', plan_type: 'FREE' },
  ];
  const collection = { accountIds: memberIds.slice(0, 2), restrictFreeAccounts: true };
  const requests: string[] = [];
  const savedState = { collection: { accountIds: memberIds } };
  const options = {
    backupAccountIds: ['antigravity-oauth:existing', 'unselected'],
    preferredAccountIds: ['antigravity-oauth:new'],
    sessionIdentityMappingEnabled: true,
    chatClientToolSearch: true, chatSkipOldReasoning: true,
    sessionAffinity: true,
    sessionAffinityTtlMs: 3600,
    imageGenerationAccountPolicies: {},
    officialAccountBindings: {},
  };
  const saveCodexApiServiceMembers = handler('../utils/codexApiServiceMemberSelection.ts', 'saveCodexApiServiceMembers', {
    filterCodexLocalAccessAccountIds,
    saveCodexLocalAccessAccounts: async (...args: unknown[]) => {
      requests.push(JSON.stringify(args));
      return savedState;
    },
  });
  const applied: unknown[] = [];
  const handlers = {
    accounts, collection, saveCodexApiServiceMembers,
    localAccessMemberAccounts: accounts, localAccessCollection: collection,
    setLocalAccessSaving() {}, setMessage() {}, fetchAccounts: async () => {},
    setLocalAccessState: (next: unknown) => applied.push(next),
    setState: (next: unknown) => applied.push(next),
    t: (key: string) => key,
  };
  const card = handler('./useCodexAccountsLocalAccessController.tsx', 'handleSaveLocalAccessAccounts', handlers);
  const page = handler('./CodexApiServicePage.tsx', 'saveMembers', handlers);
  await card(memberIds, options);
  await page(
    memberIds, options.backupAccountIds, options.preferredAccountIds,
    options.imageGenerationAccountPolicies, options.officialAccountBindings,
    options.sessionAffinity, options.sessionAffinityTtlMs, options.sessionIdentityMappingEnabled, undefined, options.chatClientToolSearch, options.chatSkipOldReasoning,
  );
  assert.equal(requests.length, 2);
  assert.equal(requests[0], requests[1]);
  assert.deepEqual(JSON.parse(requests[0]).slice(0, 3), [
    memberIds, ['antigravity-oauth:existing'], ['antigravity-oauth:new'],
  ]);
  assert.deepEqual(applied, [savedState, savedState]);
});

test('batch import passes normalized tags once, refreshes once and reports tag errors without skipping API sync', async () => {
  const ids = Array.from({ length: 100 }, (_, index) => String(index));
  const imported = ids.map(id => ({ id }));
  const writes: string[][] = [];
  let reads = 0;
  let warning = '';
  let sync: string[] = [];
  await handler('./useCodexAccountsAccessController.tsx', 'handleConfirmBatchImport', {
    batchImportSelectedIds: ids, batchImportSelectableIdSet: new Set(ids),
    batchImportSessionId: 'session', batchImportTargetGroupId: null, batchImportCheckQuota: false,
    batchImportTagsInput: ' One, two，ONE  Three ',
    setBatchImportBusy() {}, setBatchImportProgress() {}, setBatchImportResult() {}, reloadCodexGroups() {},
    setBatchImportError: (value: string) => { warning = value; },
    cleanupBatchImportListeners() {}, assignCodexAccountsToTargetGroup() {},
    maskAccountText: () => 'masked', t: (key: string, args?: {error: string}) => args?.error ?? key,
    notifyImportedAccounts: async () => [],
    fetchAccounts: () => { reads++; },
    codexService: {
      confirmCodexBatchImport: async (_session: string, _ids: string[], tags: string[]) => {
        writes.push(Array.from(tags));
        return { imported, tagFailures: [{ email: 'private@example.invalid', error: 'busy' }] };
      },
    },
    syncImportedAccountsToApiService: async (accounts: string[]) => { sync = Array.from(accounts); },
  })();
  assert.equal(reads, 1);
  assert.deepEqual(writes, [['one', 'two', 'three']]);
  assert.equal(warning, 'masked: busy');
  assert.deepEqual(sync, ids);
});

test('default switch starts progress before target read and shows failure without waiting for reconciliation', async () => {
  const store = '../stores/useCodexAccountStore.ts';
  const modelRouting = { enabled: false, version: 1, routes: [] };
  for (const launchAfterSwitch of [false, true]) {
    const events: string[] = [];
    const record = (value: string) => { events.push(value); };
    const base = { performance, console: { info() {} } };
    const switchCodexAccount = handler('../services/codexService.ts', 'switchCodexAccount', {
      ...base, codexPathRecoveryKey: () => 'switch', withCodexPathRecovery: (run: () => unknown) => run(),
      presentProxyEnginePrerequisite() {}, normalizeCodexSwitchError: (error: Error) => error,
      CustomEvent: class { constructor(public type: string, public init: { detail: { type: string } }) {} },
      window: { dispatchEvent: (event: { type: string; init: {detail: {type: string; modelRouting?: unknown}} }) => {
        if (event.init.detail.type === 'start') assert.deepEqual(event.init.detail.modelRouting, modelRouting);
        if (event.type === 'codex-switch-progress') record(event.init.detail.type);
      } },
      invoke: async (command: string, args: {accountId: string; modelRouting?: unknown}) => {
        assert.deepEqual(args.modelRouting, modelRouting);
        record(command + '/' + args.accountId);
        throw new Error('target removed');
      },
    });
    const action = handler(store, 'switchAccount', {
      ...base, codexService: { switchCodexAccount },
      get: () => ({
        fetchAccounts() { record('list'); return new Promise(() => {}); },
        fetchCurrentAccount() { record('current'); },
      }),
    });
    await assert.rejects(action('target', { launchAfterSwitch, modelRouting }), /target removed/);
    assert.deepEqual(events, ['start', 'switch_codex_account/target', 'error', 'list', 'current']);
  }
});

test('instance switch sends an explicit routing change once and omits untouched routes', async () => {
  const calls: unknown[] = [];
  const switchAccount = handler('../services/codexInstanceService.ts', 'switchInstanceAccount', {
    codexPathRecoveryKey: () => 'switch', withCodexPathRecovery: (run: () => unknown) => run(),
    withProxyEnginePrerequisite: (result: unknown) => result,
    invoke: async (command: string, args: object) => { calls.push([command, { ...args }]); return false; },
  });
  const modelRouting = { enabled: false, version: 1, routes: [] };
  await switchAccount('second', 'B', 'standard', undefined, undefined, modelRouting);
  await switchAccount('second', 'B', 'standard');
  const args = { instanceId: 'second', bindAccountId: 'B', appSpeed: 'standard', launchMode: undefined, workingDir: undefined };
  assert.deepEqual(calls, [
    ['codex_switch_instance_account', { ...args, modelRouting }],
    ['codex_switch_instance_account', args],
  ]);
});

test('cached preview reads only the requested account and never restores a concurrently removed entry', async () => {
  const account = { id: 'target', cached: true };
  const live = { id: 'target', cached: false };
  let accounts = [account];
  const reads: string[] = [];
  const action = handler('../stores/useCodexAccountStore.ts', 'readCodexAccountForEditing', {
    CODEX_STALE_ACCOUNT_ERROR: 'stale',
    isCodexAccountDisplayCache: (entry: typeof account) => entry.cached,
    reconcileAccountUpdates: (value: unknown) => value,
    codexService: { getCodexAccount: async (id: string) => { reads.push(id); return live; } },
    useCodexAccountStore: { getState: () => ({ accounts }), setState() {} },
  });
  assert.equal(await action(account), live);
  const pending = action(account);
  accounts = [];
  await assert.rejects(pending, /stale/);
  assert.deepEqual(reads, ['target', 'target']);
});

test('a successful default switch patches just the target and leaves concurrent list refreshes in the background', async () => {
  const store = '../stores/useCodexAccountStore.ts';
  const other = { id: 'other' };
  const target = { id: 'target', last_used: 2 };
  const mergeCodexAccountIntoList = handler(store, 'mergeCodexAccountIntoList', {});
  for (const loading of [false, true]) {
    const calls: string[] = [];
    const state = {
      accountsLoaded: true, loading, currentAccount: other,
      accounts: [other, { id: 'target', last_used: 1 }],
      fetchAccounts() { calls.push('reload'); return new Promise(() => {}); },
      hydrateAccountProfilesIfNeeded() {},
    };
    const action = handler(store, 'switchAccount', {
      performance, console: { info() {} },
      get: () => state,
      set: (update: (value: typeof state) => unknown) => Object.assign(state, update(state)),
      codexService: { switchCodexAccount: async () => { calls.push('switch'); return target; } },
      mergeCodexAccountIntoList, reconcileAccountUpdates: (value: unknown) => value,
      invalidateCodexFetchRequests() {}, persistCodexAccountsCache() {}, persistCodexCurrentAccountCache() {},
      emitCurrentAccountChanged() { calls.push('changed'); },
    });
    assert.equal(await action('target'), target);
    assert.equal(state.accounts[0], other);
    assert.equal(state.accounts[1], target);
    assert.equal(state.currentAccount, target);
    assert.deepEqual(calls, loading ? ['switch', 'reload', 'changed'] : ['switch', 'changed']);
  }
});

test('API service preview never prebinds a non-default instance before confirming activation', async () => {
  const file = './useCodexAccountsLocalAccessController.tsx';
  for (const confirm of [false, true]) {
    const h = harness(file, 'handleActivateLocalAccess', false, confirm);
    const changes: string[] = [];
    const run = handler(file, 'handleExecuteLocalAccessLaunchPreview', {
      launchPreviewInstanceId: 'second', DEFAULT_CODEX_INSTANCE_ID: '__default__',
      CODEX_LAUNCH_PREVIEW_API_SERVICE_CARD_KEY: 'service', CODEX_API_SERVICE_BIND_ID: 'api',
      handleActivateLocalAccess: h.action,
      persistCodexLaunchPreviewLastInstanceId: () => changes.push('remember'),
      codexInstanceStore: {
        updateInstance: () => changes.push('prebind'),
        fetchInstances: () => changes.push('read'),
      },
      setLocalAccessLaunchPreviewOpen: () => changes.push('closed'),
    });
    assert.equal(await run(true, {
      saveAfterConfirmation: async () => { changes.push('save'); return true; },
    }), confirm);
    assert.deepEqual(h.calls.activate, confirm ? ['second'] : []);
    assert.deepEqual(changes, confirm ? ['save', 'remember', 'read', 'closed'] : []);
  }
});

test('API service activation keeps the switched profile and reports terminal errors without replay', async () => {
  const expected = 'codex.localAccess.terminalLaunchFailed terminal unavailable';
  const page = harness('./CodexApiServicePage.tsx', 'handleActivateService', false);
  Object.assign(page.next, { terminalLaunchError: 'terminal unavailable' });
  await page.action();
  assert.equal(page.state.value, page.next);
  assert.deepEqual(page.calls.activate, [undefined]);
  assert.deepEqual(page.errors, [expected]);
  assert.deepEqual(page.messages, []);

  const file = './useCodexAccountsLocalAccessController.tsx';
  const preview = harness(file, 'handleActivateLocalAccess', false);
  Object.assign(preview.next, { terminalLaunchError: 'terminal unavailable' });
  const changes: string[] = [];
  const run = handler(file, 'handleExecuteLocalAccessLaunchPreview', {
    launchPreviewInstanceId: 'second', CODEX_LAUNCH_PREVIEW_API_SERVICE_CARD_KEY: 'service',
    handleActivateLocalAccess: preview.action, t: preview.t,
    persistCodexLaunchPreviewLastInstanceId: () => changes.push('remember'),
    codexInstanceStore: { fetchInstances: () => changes.push('read') },
    setLocalAccessLaunchPreviewOpen: () => changes.push('closed'),
    presentWindowsOperationError: () => assert.fail('a terminal error must not retry activation'),
  });
  await assert.rejects(run(true), { message: expected });
  assert.equal(preview.state.value, preview.next);
  assert.deepEqual(preview.calls.activate, ['second']);
  assert.deepEqual(preview.messages, []);
  assert.deepEqual(changes, ['remember', 'read']);
});

test('removing a shared tag reloads once, continues on failure, then retries only the remaining account', async () => {
  for (const file of ['../stores/useCodexAccountStore.ts', '../stores/createProviderAccountStore.ts']) {
    const accounts = Array.from({ length: 200 }, (_, index) => ({
      id: String(index), tags: index < 100 ? ['shared', 'keep'] : ['keep'],
    }));
    let reloads = 0;
    let reject = true;
    const updates: string[] = [];
    const write = async (id: string, tags: string[]) => {
      updates.push(id);
      if (reject && id === '10') throw new Error('busy');
      accounts[Number(id)].tags = Array.from(tags);
    };
    const fetchAccounts = async () => { reloads++; };
    const updateAccountTags = handler(file, 'updateAccountTags', {
      service: { updateAccountTags: write }, codexService: { updateCodexAccountTags: write },
      get: () => ({ fetchAccounts }),
    });
    let error = '';
    let remaining = 0;
    const remove = handler('../hooks/useProviderAccountsPage.ts', 'confirmDeleteTag', {
      tagDeleteConfirm: { tag: 'shared', count: 100 }, deletingTag: false,
      config: { getDisplayEmail: () => 'hidden@example.invalid' }, maskAccountText: () => 'masked',
      setDeletingTag() {}, setTagFilter() {}, accounts, fetchAccounts, updateAccountTags,
      normalizeTag: (tag: string) => tag,
      setTagDeleteConfirm: (pending: {count: number} | null) => { remaining = pending?.count ?? 0; },
      setTagDeleteConfirmError: (value: string) => { error = value; },
      t: (_key: string, args: {failList: string}) => args.failList,
    });
    await remove();
    assert.equal(reloads, 1);
    assert.equal(updates.length, 100);
    assert.equal(remaining, 1);
    assert.equal(error, 'masked: busy');
    assert.deepEqual(accounts.filter(a => a.tags.includes('shared')).map(a => a.id), ['10']);
    reject = false;
    await remove();
    assert.equal(remaining, 0);
    assert.equal(reloads, 2);
    assert.deepEqual(updates.slice(100), ['10']);
    assert.ok(accounts.every(account => account.tags.join() === 'keep'));
    await updateAccountTags('1', ['single']);
    assert.equal(reloads, 3);
  }
});

test('partial ACP saves show masked account errors in the open member picker and allow retry', async () => {
  const failing = 'workbuddy-oauth:bad';
  const members = [failing, 'antigravity-oauth:ok'].map(id => ({ id, auth_mode: 'apikey', email: 'test@example.invalid' }));
  let saved = false;
  let closed = false;
  let error = '';
  const pending: boolean[] = [];
  const submit = handler('../components/CodexLocalAccessModal.tsx', 'handleSaveMembers', {
    setFailedRuntimes() {}, acpRuntimeIssue: () => undefined,
    accountsLoaded: true, memberSaveInFlight: {current: false}, memberSaveEpoch: {current: 1},
    setError: (message: string) => { error = message; }, onClose() { closed = true; },
    setNotice() {}, setSessionAffinityTtlError() {}, setMemberSavePending: (value: boolean) => pending.push(value),
    selected: new Set(members.map(item => item.id)), collection: { accountIds: [] },
    completeLocalAccessAccounts: members, localAccessAccountById: new Map(members.map(item => [item.id, item])),
    sessionAffinityTtlSeconds: '600', sessionAffinity: false, sessionIdentityMappingEnabled: true, switchNoticeMode: 'off', chatClientToolSearch: true, chatSkipOldReasoning: true,
    customRoutingDraft: {}, customRoutingRuleByAccountId: new Map(), imageGenerationPolicies: {},
    filterCodexLocalAccessAccountIds, resolveCodexMemberImagePolicy,
    getCodexServiceMemberName: (account: CodexAccount) => account.email, maskAccountText: () => 'masked',
    formatAcpCodexError: () => 'expired', t: (key: string, args?: {failList: string}) => args?.failList ?? key,
    onSaveAccounts: () => ({
      collection: {accountIds: saved ? members.map(item => item.id) : ['antigravity-oauth:ok']},
      skippedAccounts: saved ? [] : [{accountId: failing, reason: 'reauth'}],
    }),
  });
  await submit();
  assert.equal(error, 'codex.localAccess.saveSuccess\nmasked: expired');
  assert.equal(closed, false);
  saved = true;
  await submit();
  assert.equal(closed, true);
  assert.equal(error, '');
  assert.deepEqual(pending, [true, false, true, false]);
});

test('API service activation displays the bound account error without exposing the protocol envelope', async () => {
  const activate = handler('../services/codexLocalAccessService.ts', 'activateCodexLocalAccess', {
    performance, console: { info() {} }, parseCodexSwitchAuthFailure,
    CODEX_PATH_RECOVERY_CANCELLED: 'cancelled', codexPathRecoveryKey: () => 'activation',
    withCodexPathRecovery: (run: () => Promise<unknown>) => run(),
    invoke: async () => {
      throw new Error('CODEX_SWITCH_AUTH_REQUIRED:' + JSON.stringify({accountId: 'linked', message: 'expired'}));
    },
  });
  await assert.rejects(activate('second'), {message: 'expired'});
});

test('an account preview in SSH mode switches only the selected host, including a remembered local instance', async () => {
  const routes: string[] = [];
  let active = 'server-a';
  const context: Record<string, unknown> = {
    LOCAL_ENVIRONMENT_ID: 'local', launchPreviewEnvironmentId: active,
    useRemoteEnvironmentStore: {getState: () => ({
      activeEnvironmentId: active,
      switchAgentAccount: async (id:string, agent:string, account:string) => {
        routes.push([id,agent,account].join('/'));
        return {environment_name:id,account_label:account};
      },
    })},
    activeLaunchPreviewAccount:{id:'a'}, launchPreviewInstanceId:'remembered',
    setLaunchPreviewAccount() {}, setMessage() {}, setSwitching() {},
    maskAccountText:(s:string)=>s, t:(key:string)=>key,
    persistCodexLaunchPreviewLastInstanceId:()=>routes.push('local-instance'),
    isCodexApiKeyAccount:()=>false, launchPreviewCliIntent:false, DEFAULT_CODEX_INSTANCE_ID:'default',
    codexInstanceService:{switchInstanceAccount:()=>routes.push('local-switch')},
    getCodexSwitchOrLaunchBlockedReason:()=>null,
  };
  const source='./useCodexAccountsAccessController.tsx';
  context.switchRemoteAccount=handler(source,'switchRemoteAccount',context);
  const execute=handler(source,'handleExecuteLaunchPreview',context);
  await execute(false);
  assert.deepEqual(routes,['server-a/codex/a']);
  active='local';
  await assert.rejects(execute(false),/remoteEnv.targetChanged/);
  assert.deepEqual(routes,['server-a/codex/a']);
});

test('an explicit local CLI preview from SSH keeps that action on this computer', async () => {
  const actions: string[] = [];
  const execute = handler('./useCodexAccountsAccessController.tsx', 'handleExecuteLaunchPreview', {
    LOCAL_ENVIRONMENT_ID: 'local',
    launchPreviewEnvironmentId: 'server-a',
    useRemoteEnvironmentStore: { getState: () => ({ activeEnvironmentId: 'server-a' }) },
    activeLaunchPreviewAccount: { id: 'a' },
    launchPreviewInstanceId: 'remembered',
    launchPreviewCliIntent: true,
    persistCodexLaunchPreviewLastInstanceId() {},
    isCodexApiKeyAccount: () => false,
    switchRemoteAccount: () => actions.push('remote'),
    buildCodexAccountPresentation: () => ({ displayName: 'label' }),
    resolveCodexProviderBindAccountId: () => 'a',
    setPendingCliLaunchTarget: (target: { accountId: string }) => actions.push('cli/' + target.accountId),
    setLaunchPreviewCliIntent() {},
    setLaunchPreviewAccount() {},
    t: (key: string) => key,
  });
  assert.equal(await execute(true), true);
  assert.deepEqual(actions, ['cli/a']);
});

test('a relay or manual key keeps priority over saved credentials until the user selects a provider or key', () => {
  const saved = [{ id: 'first' }, { id: 'second' }];
  assert.equal(resolveCodexAutofillKeyId(saved, 'first', true), '');
  assert.equal(resolveCodexAutofillKeyId([...saved], '', true), '');
  assert.equal(resolveCodexAutofillKeyId(saved, '', false), 'first');
  assert.equal(resolveCodexAutofillKeyId(saved, 'second', false), 'second');
  assert.equal(resolveCodexAutofillKeyId([], 'second', false), '');
});

test('local Codex import cannot fall through to the default profile after a list error', async () => {
  const imported: (string | null)[] = [];
  const statuses: string[] = [];
  const prompts: string[] = [];
  const selections: unknown[] = [];
  let rows: { id: string }[] | null = null;
  const run = handler('./useCodexAccountsAccessController.tsx', 'handleImportFromLocal', {
    page: {
      beginAddAttempt: createAddDialogSession(
        (value) => statuses.push(value), (value) => prompts.push(value), assert.fail,
      ).begin,
      setAddStatus: (value: string) => statuses.push(value),
      setAddMessage: (value: string) => prompts.push(value),
    },
    t: (key: string, options?: { error?: string }) => options?.error ?? key,
    codexInstanceStore: {
      refreshInstances: async (options?: { throwOnError?: boolean }) => {
        if (options?.throwOnError && !rows) throw Error('directory busy');
        return rows ?? [];
      },
    },
    buildCodexLocalImportInstanceOptions: (items: unknown[]) => items,
    importCodexLocalAccountDirectly: (id: string | null) => imported.push(id),
    setLocalImportError() {},
    setLocalImportInstances: (items: unknown[]) => selections.push(items),
  });
  await run();
  assert.deepEqual(imported, []);
  assert.deepEqual(statuses, ['loading', 'error']);
  assert.equal(prompts[prompts.length - 1], 'directory busy');
  rows = [{ id: 'only' }];
  await run();
  rows = [{ id: 'one' }, { id: 'two' }];
  await run();
  assert.deepEqual(imported, ['only']);
  assert.deepEqual(selections, [rows]);
});

test('usage outcome links keep the current date window but clear all narrower log filters before opening page one', () => {
  const file = './CodexApiServicePage.tsx';
  const cleared = {
    AccountScope: null, HighTokensOnly: false, KindFilter: 'all', StatusFilter: 'all', ModelQuery: '',
    SessionQuery: '', AccountQuery: '', ApiKeyQuery: '', InstanceQuery: 'all', SourceKind: 'all', PeerIp: '', ErrorQuery: '',
  };
  const changes: Record<string, unknown> = {};
  const setters = Object.fromEntries([...Object.keys(cleared), 'Page', 'Result'].map(key =>
    ['setRequestLog' + key, (value: unknown) => { changes[key] = value; }]));
  const open = handler(file, 'openRequestOutcome', {
    clearRequestLogFilters: handler(file, 'clearRequestLogFilters', setters),
    ...setters,
    setStatsLogTab: (value: string) => { changes.subTab = value; },
    setActiveTab: (value: string) => { changes.tab = value; },
    setRequestLogRefreshNonce: (update: (before: number) => number) => { changes.nonce = update(7); },
  });
  for (const status of ['success', 'failed', 'all']) {
    for (const key of Object.keys(changes)) delete changes[key];
    open(status);
    assert.deepEqual(changes, {
      ...cleared, StatusFilter: status, Page: 1, Result: null, tab: 'logs', subTab: 'logs', nonce: 8,
    });
  }
});
