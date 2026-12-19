import { guideAdded } from '../components/account-guide/model';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import vm from 'node:vm';
import ts from 'typescript';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { invalidateCodexModelProviderCache, syncImportedCodexModelProviders } from '../services/codexModelProviderService';
import {
  filterCodexLocalAccessAccountIds,
  resolveCodexLocalAccessInitialAccountIds,
  resolveCodexMemberImagePolicy,
  resolveImportedCodexAccountIdsForLocalAccess,
} from '../utils/codexLocalAccessAccounts.ts';
import type { CodexAccount } from '../types/codex';
import { inspectCodexAccountPaste, parseCodexAccountRow, shouldReviewCodexAccountPaste } from '../utils/codexAccountPaste';
import { codexLoginEmailKey, resolveSavedCodexLogin, resolveSavedCodexLogins } from '../utils/codexSavedLogin';
import { importCodexPastedLogin } from '../services/codexService';
import { parseCodexSwitchAuthFailure } from '../utils/codexSwitchAuthFailure';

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

function dialogImportHarness() {
  const file = './useCodexAccountsAccessController.tsx';
  const pasteRevision = { current: 0 };
  const importDraftRevision = { current: 0 };
  const beginDialogImport = handler(file, 'beginDialogImport', { pasteRevision, importDraftRevision });
  const status: string[] = [];
  const completed: number[] = [];
  const closed: number[] = [];
  const context = {
    beginDialogImport, pasteRevision, importDraftRevision, guideAdded,
    page: { setAddStatus: (value: string) => status.push(value), setAddMessage() {} },
    setCompletedImportRevision: (revision: number) => completed.push(revision),
    closeAddModal: () => closed.push(pasteRevision.current),
    t: (key: string) => key, maskAccountText: (value: string) => value,
    resolveCodexAccountDisplayName: () => 'example.invalid',
  };
  return { file, context, status, completed, closed };
}

test('the success timer belongs to one submitted draft, even if the same tab reopens', async () => {
  const { file, context, closed } = dialogImportHarness();
  const timers: Array<() => void> = [];
  const closeSuccessfulImport: { current: (() => void) | null } = { current: context.closeAddModal };
  const schedule = () => handler(file, 'scheduleImportClose', {
    ...context, completedImportRevision: context.pasteRevision.current, showAddModal: true, closeSuccessfulImport,
    window: { setTimeout(run: () => void, delay: number) {
      assert.equal(delay, 1200);
      timers.push(run);
    } },
  })();
  await schedule();
  context.importDraftRevision.current++;
  timers[0]();
  await schedule();
  context.pasteRevision.current++;
  timers[1]();
  await schedule();
  closeSuccessfulImport.current = null;
  timers[2]();
  assert.deepEqual(closed, []);
  closeSuccessfulImport.current = context.closeAddModal;
  // A successful API key reset may update the draft before the timer starts.
  context.importDraftRevision.current++;
  await schedule();
  timers[3]();
  assert.deepEqual(closed, [1]);
});

test('an older local session or file picker never replaces a newer paste or dialog', async () => {
  const { file, context, status, completed, closed } = dialogImportHarness();
  const local = (input: string) => handler(file, 'reportCodexLocalImportSuccess', {
    ...context, tokenInput: input, ungroupedPaste: [],
  });
  await local('unsaved')({}, 1);
  assert.deepEqual(completed, []);
  await local('')({}, 2);
  assert.deepEqual(completed, [2]);
  const load = handler(file, 'handleImportFromLocal', {
    ...context, codexInstanceStore: { refreshInstances: async () => [] },
    buildCodexLocalImportInstanceOptions: () => [{ id: 'first' }],
    importCodexLocalAccount: async () => {
      context.pasteRevision.current++;
      return { account: {} };
    },
    reportCodexLocalImportSuccess: local(''),
  });
  await load();
  assert.deepEqual(status, ['success', 'success', 'loading']);
  assert.deepEqual(completed, [2]);
  const select = handler(file, 'handleImportFromFiles', {
    ...context, openFileDialog: async () => {
      context.importDraftRevision.current++;
      return ['example.json'];
    },
    setBatchImportTargetGroupId() {}, resolveValidCodexGroupId() {}, codexAddTargetGroupId: null,
    startBatchImportFromPaths: () => assert.fail('stale file choice opened the batch dialog'),
  });
  await select();
  assert.deepEqual(closed, []);
});

test('a late API key completion cannot clear fields in a new dialog or the next draft', async () => {
  for (const change of ['reopen', 'edit', 'none']) {
    const { file, context, status, completed } = dialogImportHarness();
    let resets = 0;
    await handler(file, 'handleApiKeyLogin', {
      ...context, effectiveApiKeyInput: 'fixture', apiBaseUrlInput: '', accounts: [],
      validateApiKeyCredentialInputs: () => ({ ok: true, apiKey: 'fixture' }),
      apiSyncModelCatalogToCodex: false, apiModelCatalogDraft: [], apiModelContextWindowsInput: {},
      parseContextWindowDrafts: () => ({ ok: true, windows: {} }), setApiModelCatalogError() {},
      apiProviderPresetId: '', managedProviderId: '', newManagedProviderNameInput: '',
      selectedManagedProviderApiKey: null, selectedManagedProvider: null, defaultApiProviderPresetId: '',
      buildApiProviderPayload: () => ({}),
      codexService: { addCodexAccountWithApiKey: async () => {
        if (change === 'reopen') context.pasteRevision.current++;
        if (change === 'edit') context.importDraftRevision.current++;
        return { id: 'fixture' };
      } },
      prefetchCodexLaunchModels() {}, fetchAccounts() {}, fetchCurrentAccount() {}, assignCodexAccountsToTargetGroup() {},
      emitAccountsChanged() {}, syncImportedAccountsToApiService() {},
      setApiKeyInput() { resets++; }, setApiBaseUrlInput() {}, setApiProviderPresetId() {},
      setManagedProviderId() {}, setManagedProviderApiKeyId() {}, setNewManagedProviderNameInput() {},
    })();
    assert.equal(resets, change === 'none' ? 1 : 0);
    assert.deepEqual(completed, change === 'none' ? [1] : []);
    assert.deepEqual(status, change === 'reopen' ? ['loading'] : ['loading', change === 'edit' ? 'idle' : 'success']);
  }
});

test('only the current token import may close its own dialog, immediately or after feedback', async () => {
  for (const stale of [true, false]) for (const sync of [true, false]) {
    const { file, context, status, completed, closed } = dialogImportHarness();
    const pasteSaving = { current: false };
    await handler(file, 'performTokenImport', {
      ...context, pasteSaving, splitCodexImportPayloads: () => ['fixture'],
      setImporting() {}, setTokenImportProgress() {},
      codexService: { importCodexFromJson: async () => [{ id: 'item' }] },
      fetchAccounts() {}, assignCodexAccountsToTargetGroup() {}, notifyImportedAccounts: () => [],
      resolveImportedCodexAccountIdsForLocalAccess: () => ['item'], syncImportedToApiService: sync,
      syncImportedAccountsToApiService: async () => {
        if (stale) context.pasteRevision.current++;
        return { syncedAccountIds: sync ? ['item'] : [] };
      },
    })('fixture');
    assert.equal(pasteSaving.current, false);
    assert.deepEqual(closed, !stale && sync ? [1] : []);
    assert.deepEqual(completed, !stale && !sync ? [1] : []);
    assert.deepEqual(status, stale ? ['loading'] : ['loading', 'success']);
  }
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
  const oauth = {
    id: 'oauth', auth_mode: 'oauth', tokens: { access_token: 'token' },
    email: 'saved@example.invalid', two_factor_secret: 'fixture-seed', account_note: 'fixture-note',
  };
  const key = { id: 'key', auth_mode: 'apikey', api_provider_mode: 'openai_builtin', openai_api_key: 'fixture' };
  const notified: string[] = [];
  const synced: string[][] = [];
  const messages: string[] = [];
  let mfaWrites = 0;
  const t = (id: string, options?: { error?: string }) => [id, options?.error].filter(Boolean).join(' ');
  const notifyImportedAccounts = handler(file, 'notifyImportedAccounts', {
    SyntaxError, t, syncImportedCodexModelProviders,
    emitAccountsChanged: async ({ reason }: { reason: string }) => notified.push(reason),
  });
  const context = {
    t, notifyImportedAccounts, fetchAccounts() {}, assignCodexAccountsToTargetGroup() {},
    codexService: {
      importCodexFromLocal: async () => oauth,
      importCodexFromJson: async (value: string) => {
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
    pasteSaving: { current: false }, beginDialogImport: () => ({ current: () => true }),
    setImporting() {}, setTokenImportProgress() {},
    setSavedMfaRecords: () => { mfaWrites += 1; },
    upsertSavedMfaRecords: async () => { mfaWrites += 1; return []; },
    splitCodexImportPayloads: () => ['valid', 'bad'],
    page: { setAddStatus() {}, setAddMessage: (message: string) => messages.push(message) },
  })('mixed');
  assert.equal(mfaWrites, 0, 'Codex token imports must not copy TOTP seeds into the plaintext MFA quick-reference vault');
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
    assert.equal(calls[0].switchNoticeMode, "detailed");
    assert.equal(calls[0].sessionIdentityMappingEnabled, enabled);
    assert.equal(calls[0].sessionAffinity, true);
    assert.equal(saved, next);
    assert.deepEqual(busy, [true, false]);
  }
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
    sessionAffinityTtlSeconds: '600', sessionAffinity: false, sessionIdentityMappingEnabled: true, switchNoticeMode: 'off',
    customRoutingDraft: { b: { isBackup: true } }, customRoutingRuleByAccountId: new Map(),
    imageGenerationPolicies: {}, filterCodexLocalAccessAccountIds, resolveCodexMemberImagePolicy, t,
    onSaveAccounts: (options: { accountIds: string[] }) => save(options.accountIds, accounts, collection, options, t),
  });
  await submit();
  assert.deepEqual(errors, []);
  assert.deepEqual(JSON.parse(JSON.stringify(requests[0].slice(0, 4))), [collection.accountIds, ['b'], [], false]);
  assert.equal(requests[0][8], 'off');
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
    options.sessionAffinity, options.sessionAffinityTtlMs, options.sessionIdentityMappingEnabled,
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
    sessionAffinityTtlSeconds: '600', sessionAffinity: false, sessionIdentityMappingEnabled: true, switchNoticeMode: 'off',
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

test('account titles never substitute saved credentials or recovery details for a note', () => {
  const title = handler('./codexAccountsControllerModel.ts', 'getCodexAccountNoteTitle', {});
  const record = {
    account_password: 'fixture-password', two_factor_secret: 'fixture-factor',
    phone_number: 'fixture-phone', mail_url: 'https://example.invalid/recovery',
  };
  for (const [key, value] of Object.entries(record)) {
    assert.equal(title({ [key]: value }, 'Edit note'), 'Edit note');
  }
  assert.equal(title({ ...record, account_note: '   ' }, ''), '');
  assert.equal(title({ ...record, account_note: '  Work  ' }, 'Edit note'), 'Work');
});

test('whole-field account pastes in Token / JSON redirect for review without importing or replacing edits', () => {
  const row = 'demo@example.invalid----fixture-----JBSWY3DPEHPK3PXP';
  const open: string[] = [];
  let input = '';
  let prevented = 0;
  const paste = handler('./CodexAddAccountDialog.tsx', 'handleAccountRowsPaste', {
    importing: false, shouldReviewCodexAccountPaste,
    openCodexAddModal: (tab: string) => { open.push(tab); input = ''; },
    setTokenInput: (value: string) => { input = value; },
  });
  const run = (text: string, value = '', start = 0, end = value.length) => paste({
    currentTarget: { value, selectionStart: start, selectionEnd: end },
    clipboardData: { getData: (type: string) => { assert.equal(type, 'text/plain'); return text; } },
    preventDefault: () => { prevented++; },
  });
  run('{"example":"' + row + '"}');
  run(row + '----https://example.invalid/');
  run('ordinary-token');
  run(row, 'partial', 1);
  run(row, 'partial', 0, 2);
  assert.equal(prevented, 0);
  assert.deepEqual(open, []);
  run(row);
  assert.equal(input, row);
  const duplicate = row + '\r\n\r\n' + row;
  run(duplicate, 'selected');
  assert.equal(input, duplicate);
  assert.equal(prevented, 2);
  assert.deepEqual(open, ['import', 'import']);
  run(row + '\nordinary-token');
  assert.equal(prevented, 3);
  assert.equal(input, row + '\nordinary-token');
});

test('submitting edited rows also redirects before generic token parsing or service sync', async () => {
  const input = 'demo@example.invalid----example----not-a-key\nother';
  const events: string[] = [];
  const submit = handler('./useCodexAccountsAccessController.tsx', 'handleTokenImport', {
    tokenInput: input, shouldReviewCodexAccountPaste,
    openCodexAddModal: (tab: string) => events.push(tab),
    setTokenInput: (value: string) => events.push(value),
    findCodexWebSessionImports: () => assert.fail('account rows entered generic parsing'),
    performTokenImport: () => assert.fail('account rows entered generic storage'),
  });
  await submit();
  assert.deepEqual(events, ['import', input]);
});

test('paste sends separate note fields only to the local pending account command', async (t) => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: {} });
  t.after(() => {
    clearMocks();
    Reflect.deleteProperty(globalThis, 'window');
  });
  const calls: string[] = [];
  const expected = [
    { email: 'demo@example.invalid', accountPassword: 'sample-*汉字-', twoFactorSecret: 'JBSWY3DPEHPK3PXP' },
    { email: 'demo+alias@example.invalid', accountPassword: 'a,b=c!#', twoFactorSecret: 'GEZDGNBVGY3TQOJQ' },
  ];
  mockIPC((command, args) => {
    const index = calls.push(command) - 1;
    assert.equal(command, 'import_codex_pasted_login');
    assert.deepEqual(args, expected[index]);
    return { id: 'row-' + index, email: expected[index].email, existing: false, pending: true };
  });
  const events: string[] = [];
  const savedInput: string[] = [];
  const save = handler('./useCodexAccountsAccessController.tsx', 'savePastedAccounts', {
    pasteRevision: { current: 0 }, pasteSaving: { current: false }, ungroupedPaste: [],
    inspectCodexAccountPaste, parseCodexAccountRow, codexLoginEmailKey,
    codexService: { importCodexPastedLogin }, codexAddTargetGroupId: null,
    isCodexPendingOAuthAccount: (a: CodexAccount) => a.authorization_status === 'pending',
    page: { setAddStatus: (status: string) => events.push(status), setAddMessage() {} },
    setTokenInput: (input: string) => savedInput.push(input),
    setImporting() {}, setTokenImportProgress() {},
    fetchAccounts(options: { throwOnError: boolean }) { assert.equal(options.throwOnError, true); },
    assignCodexAccountsToTargetGroup() { assert.fail('no group was selected'); },
    emitAccountsChanged: (value: { reason: string }) => events.push(value.reason),
    t: (key: string) => key,
  });
  const result = await save('\uFEFFdemo@example.invalid----sample-*汉字-----jbsw y3dp ehpk 3pxp\r\n' +
    '\r\ndemo+alias@example.invalid----a,b=c!#----GEZDGNBVGY3TQOJQ');
  assert.deepEqual(JSON.parse(JSON.stringify(result)), [
    { id: 'row-0', email: expected[0].email, line: 1 }, { id: 'row-1', email: expected[1].email, line: 3 },
  ]);
  assert.deepEqual(calls, Array(2).fill('import_codex_pasted_login'));
  assert.deepEqual(events, ['loading', 'pending_oauth', 'success']);
  assert.deepEqual(savedInput, ['']);
});

test('recent and card selections use the refreshed pending identity and keep the picker visible', () => {
  const choice = { id: 'selected', email: 'selected@example.invalid', authorization_status: 'pending' };
  const state = { accounts: [choice] };
  const pastedOAuthTargetRef = { current: null };
  const opened: string[] = [];
  const show = handler('./useCodexAccountsAccessController.tsx', 'openPendingAccountLogin', {
    resolveSavedCodexLogin, pastedOAuthTargetRef, useCodexAccountStore: { getState: () => state },
    isCodexPendingOAuthAccount: (row: CodexAccount) => row.authorization_status === 'pending',
    openCodexAddModal: (tab: string, row: CodexAccount, options: { fromSavedLogin: boolean }) => {
      assert.equal(options.fromSavedLogin, true);
      assert.equal(row, state.accounts[0]);
      opened.push(tab);
    },
  });
  state.accounts = [{ ...choice, email: 'replacement@example.invalid' }];
  show(choice);
  state.accounts = [choice, { ...choice }];
  show(choice);
  state.accounts = [{ ...choice, authorization_status: 'active' }];
  show(choice);
  assert.equal(pastedOAuthTargetRef.current, null);
  state.accounts = [{ ...choice }];
  show(choice);
  assert.deepEqual(opened, ['oauth']);
  assert.deepEqual(JSON.parse(JSON.stringify(pastedOAuthTargetRef.current)), {
    accountId: 'selected', mode: 'cockpit',
  });
  show(choice, 'edge-private');
  assert.deepEqual(JSON.parse(JSON.stringify(pastedOAuthTargetRef.current)), {
    accountId: 'selected', mode: 'edge-private',
  });
  assert.deepEqual(opened, ['oauth', 'oauth']);
});

test('pasted accounts use local pending notes and open only the selected saved row', async () => {
  const file = './useCodexAccountsAccessController.tsx';
  const line = (name: string) => name + '@example.invalid----test\\*密,碼!---' + '----jbsw y3dp ehpk 3pxp';
  const opened: string[] = [];
  const pastedOAuthTargetRef = { current: null };
  const messages: string[] = [];
  const inputs: string[] = [];
  const pasteRevision = { current: 0 };
  const pasteSaving = { current: false };
  const attempts: string[] = [];
  let busy = false;
  let failRefresh = false;
  let notified = 0;
  const refreshed = new Map<string, Partial<CodexAccount>>();
  const groups: string[][] = [];
  let pendingGroup: { id: string; email: string }[] = [];
  let groupAvailable = true;
  const run = handler(file, 'savePastedAccounts', {
    t: (id: string, params?: object) => id + JSON.stringify(params), pastedOAuthTargetRef,
    pasteRevision, pasteSaving, setTokenInput: (value: string) => inputs.push(value),
    inspectCodexAccountPaste, parseCodexAccountRow, codexLoginEmailKey, resolveSavedCodexLogin, resolveSavedCodexLogins,
    useCodexAccountStore: { getState: () => ({ accounts: [...refreshed.values()] }) },
    codexAddTargetGroupId: 'group', ungroupedPaste: [],
    setUngroupedPaste: (rows: typeof pendingGroup) => { pendingGroup = rows; },
    isCodexPendingOAuthAccount: (account: CodexAccount) => account.authorization_status === 'pending',
    openCodexAddModal: (tab: string, acc: CodexAccount, options: { fromSavedLogin: boolean }) => {
      assert.equal(options.fromSavedLogin, true);
      opened.push(tab + ':' + acc.id);
    },
    codexService: { importCodexPastedLogin: async ({ email, ...note }: { email: string }) => {
      const id = email.split('@')[0];
      attempts.push(id);
      assert.deepEqual({ ...note }, { accountPassword: 'test\\*密,碼!---', twoFactorSecret: 'JBSWY3DPEHPK3PXP' });
      if (id === 'cancel') pasteRevision.current++;
      if (id === 'empty') return null;
      if (id === 'bad') throw new Error('sensitive-fixture');
      if (id === 'conflict') throw 'CODEX_PASTE_CONFLICT';
      refreshed.set(id, { id, email: id === 'changed' ? 'replacement@example.invalid' : email,
        authorization_status: id === 'active' ? 'active' : 'pending' });
      return { id, email: id === 'wrong' ? 'different@example.invalid' : email,
        existing: id === 'existing', pending: true };
    } },
    page: { setAddMessage(value: string) { messages.push(value); }, setAddStatus() {} },
    fetchAccounts(options: { throwOnError: boolean }) {
      assert.equal(options.throwOnError, true);
      if (failRefresh) throw new Error('sensitive-refresh-fixture');
    },
    assignCodexAccountsToTargetGroup(rows: { id: string }[], target: string) {
      assert.equal(target, 'group');
      groups.push(Array.from(rows, row => row.id));
      return groupAvailable;
    },
    emitAccountsChanged() { notified++; },
    setImporting(value: boolean) { busy = value; }, setTokenImportProgress() {},
  });
  const select = { index: 0, mode: 'cockpit' };
  await run('malformed', select);
  await run(line('one') + '\n' + line('ONE').replace('test', 'different'), select);
  assert.equal(attempts.length, 0);
  await run(line('cancel') + '\n' + line('stale'), select);
  assert.deepEqual(attempts, ['cancel']);
  assert.deepEqual(groups, [['cancel']]);
  assert.deepEqual(inputs, []);
  assert.equal(busy, false);
  const first = run(line('one'));
  await run(line('duplicate-click'), select);
  await first;
  assert.deepEqual(attempts, ['cancel', 'one']);
  assert.equal(notified, 1);
  assert.match(messages[messages.length - 1], /pasteSaved.*"count":1/);
  await run(line('one') + '\r\n\r\n' + line('bad'), select);
  assert.equal(inputs[inputs.length - 1], line('bad'));
  assert.match(messages[messages.length - 1], /pasteRejected.*"rows":"3".*"saved":1/);
  await run([line('empty'), '', line('valid'), line('bad')].join('\n'), select);
  assert.equal(inputs[inputs.length - 1], line('empty') + '\n' + line('bad'));
  assert.match(messages[messages.length - 1], /pasteRejected.*"rows":"1, 4"/);
  for (const name of ['bad', 'wrong']) {
    await run(line(name), select);
    assert.match(messages[messages.length - 1], /pasteRejected.*"rows":"1"/);
  }
  await run(line('existing'));
  assert.match(messages[messages.length - 1], /skippedRows.*"rows":"1"/);
  assert.doesNotMatch(messages[messages.length - 1], /pasteSaved/);
  await run([line('existing'), '', line('added'), line('conflict')].join('\n'), select);
  assert.match(messages[messages.length - 1], /pasteRejected.*"rows":"4".*"saved":1.*pasteConflict.*"rows":"4".*skippedRows.*"rows":"1"/);
  assert.equal(inputs[inputs.length - 1], line('conflict'));
  for (const name of ['changed', 'active']) {
    await run(line(name), select);
    assert.match(messages[messages.length - 1], /selectionGone/);
  }
  groupAvailable = false;
  await run(line('group-failed'), select);
  assert.match(messages[messages.length - 1], /pasteGroupFailed/);
  assert.equal(pendingGroup[0].id, 'group-failed');
  assert.doesNotMatch(JSON.stringify(pendingGroup), /密,碼|JBSW/i);
  assert.equal(inputs[inputs.length - 1], '');
  groupAvailable = true;
  failRefresh = true;
  await run(line('one'), select);
  assert.equal(inputs[inputs.length - 1], '');
  assert.match(messages[messages.length - 1], /pasteRefresh/);
  assert.doesNotMatch(messages.join(' '), /sensitive|example\.invalid|密,碼|JBSW/i);
  failRefresh = false;
  assert.deepEqual(opened, []);
  assert.equal(pastedOAuthTargetRef.current, null);
  await run(line('one'), { index: 0, mode: 'private' });
  assert.deepEqual(opened, ['oauth:one']);
  assert.deepEqual(JSON.parse(JSON.stringify(pastedOAuthTargetRef.current)), {
    accountId: 'one', mode: 'private',
  });
  pastedOAuthTargetRef.current = null;
  const writesBefore = attempts.length;
  await run([line('one'), line('ONE'), '', line('one+alias'), line('one')].join('\n'),
    { index: 1, mode: 'cockpit' });
  assert.deepEqual(attempts.slice(writesBefore), ['one', 'one+alias']);
  assert.deepEqual(JSON.parse(JSON.stringify(pastedOAuthTargetRef.current)), {
    accountId: 'one+alias', mode: 'cockpit',
  });
  assert.deepEqual(opened, ['oauth:one', 'oauth:one+alias']);
  assert.equal(pasteSaving.current, false);
});

test('re-pasting connected logins skips writes and keeps the original selection across mixed batches', async () => {
  const fixture = (id: string) => id + '@example.invalid----fixture----JBSWY3DPEHPK3PXP';
  const active = { id: 'ready', email: 'ready@example.invalid', account_password: 'fixture',
    authorization_status: 'active', tokens: { access_token: 'fixture' } };
  const draft = { id: 'draft', email: 'draft@example.invalid', authorization_status: 'pending' };
  let accounts: unknown[] = [draft, active];
  const grouped: string[][] = [], opened: string[] = [], messages: string[] = [];
  let notifications = 0, rejected = '';
  const save = handler('./useCodexAccountsAccessController.tsx', 'savePastedAccounts', {
    pasteRevision: { current: 0 }, pasteSaving: { current: false }, ungroupedPaste: [],
    inspectCodexAccountPaste, parseCodexAccountRow, codexLoginEmailKey, resolveSavedCodexLogin,
    codexAddTargetGroupId: 'chosen', pastedOAuthTargetRef: { current: null },
    useCodexAccountStore: { getState: () => ({ accounts }) },
    isCodexPendingOAuthAccount: (a: CodexAccount) => a.authorization_status === 'pending',
    openCodexAddModal: (_: string, account: CodexAccount) => opened.push(account.id),
    codexService: { importCodexPastedLogin: async ({ email }: { email: string }) => {
      const id = email.split('@')[0];
      return { id, email, existing: id === 'ready', pending: id === 'draft' };
    } },
    page: { setAddStatus() {}, setAddMessage(value: string) { messages.push(value); } },
    t: (id: string, params?: object) => id + JSON.stringify(params),
    fetchAccounts() {}, setImporting() {}, setTokenImportProgress() {},
    setTokenInput(value: string) { rejected = value; },
    assignCodexAccountsToTargetGroup(rows: { id: string }[]) {
      grouped.push(Array.from(rows, row => row.id));
      return true;
    },
    emitAccountsChanged() { notifications++; },
  });
  const connected = fixture('ready');
  assert.deepEqual(JSON.parse(JSON.stringify(await save(connected))), []);
  assert.equal(rejected, '');
  assert.equal(notifications, 0);
  assert.match(messages[messages.length - 1], /skippedRows.*"rows":"1"/);
  assert.deepEqual(grouped, []);
  assert.deepEqual(opened, []);
  const mixed = [connected, '', fixture('draft')].join('\n');
  const recent = await save(mixed);
  assert.deepEqual(JSON.parse(JSON.stringify(recent)), [{ id: draft.id, email: draft.email, line: 3 }]);
  assert.deepEqual(grouped, [['draft']]);
  assert.match(messages[messages.length - 1], /pasteSaved.*"count":1.*skippedRows.*"rows":"1"/);
  await save(mixed, { index: 1, mode: 'edge-private' });
  await save(mixed, { index: 0, mode: 'cockpit' });
  assert.deepEqual(opened, ['draft', 'ready']);
  for (const changed of [[], [active, active], [{ ...active, email: draft.email }],
    [{ ...active, authorization_status: 'pending' }]]) {
    accounts = changed;
    await save(connected, { index: 0, mode: 'cockpit' });
    assert.match(messages[messages.length - 1], /selectionGone/);
  }
  await save(fixture('impossible'), { index: 0, mode: 'cockpit' });
  assert.equal(rejected, fixture('impossible'));
  assert.match(messages[messages.length - 1], /pasteRejected/);
  assert.deepEqual(opened, ['draft', 'ready']);
  assert.deepEqual(grouped, [['draft'], ['draft'], ['draft']]);
  assert.doesNotMatch(messages.join(' '), /fixture|JBSW|example\.invalid/);
});

function pasteGroupHarness() {
  const file = './useCodexAccountsAccessController.tsx';
  type Row = Pick<CodexAccount, 'id' | 'email'>;
  const state = {
    accounts: [] as Partial<CodexAccount>[],
    writes: [] as string[],
    assignments: [] as { ids: string[]; target: string }[],
    messages: [] as string[], statuses: [] as string[],
    input: '', refreshes: 0, groupReloads: 0, importing: false,
    refresh: async () => {}, assign: async () => false,
  };
  const context = {
    pasteRevision: { current: 0 }, pasteSaving: { current: false },
    ungroupedPaste: [] as Row[], codexAddTargetGroupId: 'first' as string | null,
    setUngroupedPaste(rows: Row[]) { context.ungroupedPaste = rows; },
    setTokenInput(value: string) { state.input = value; },
    setImporting(value: boolean) { state.importing = value; },
    setTokenImportProgress() {}, emitAccountsChanged() {},
    inspectCodexAccountPaste, parseCodexAccountRow, codexLoginEmailKey, resolveSavedCodexLogin, resolveSavedCodexLogins,
    isCodexPendingOAuthAccount: (row: CodexAccount) => row.authorization_status === 'pending',
    useCodexAccountStore: { getState: () => ({ accounts: state.accounts }) },
    codexService: { importCodexPastedLogin: async ({ email }: { email: string }) => {
      const id = email.split('@')[0];
      state.writes.push(id);
      state.accounts.push({ id, email, authorization_status: 'pending' });
      return { id, email, existing: false, pending: true };
    } },
    t: (key: string) => key,
    page: {
      setAddMessage(value: string) { state.messages.push(value); },
      setAddStatus(value: string) { state.statuses.push(value); },
    },
    async fetchAccounts(options: { throwOnError: boolean }) {
      assert.equal(options.throwOnError, true);
      state.refreshes++;
      await state.refresh();
    },
    async reloadCodexGroups() { state.groupReloads++; },
    async assignCodexAccountsToTargetGroup(rows: Row[], target: string) {
      state.assignments.push({ ids: Array.from(rows, row => row.id), target });
      return state.assign();
    },
  };
  const save = handler(file, 'savePastedAccounts', context);
  const retry = handler(file, 'retryPastedAccountGroup', context);
  const row = (id: string) => id + '@example.invalid----fixture----JBSWY3DPEHPK3PXP';
  const pending = () => Array.from(context.ungroupedPaste, item => item.id);
  return { state, context, save, retry, row, pending };
}

test('group retry uses only the saved batch and permits a fresh batch after success or explicit skip', async () => {
  const { state, context, save, retry, row, pending } = pasteGroupHarness();
  await save([row('one'), row('two')].join('\n'));
  assert.deepEqual(pending(), ['one', 'two']);
  assert.deepEqual(Object.keys(context.ungroupedPaste[0]).sort(), ['email', 'id']);
  state.input = row('next');
  await save(state.input);
  assert.deepEqual(state.writes, ['one', 'two']);
  assert.deepEqual(pending(), ['one', 'two']);
  context.codexAddTargetGroupId = null;
  await retry();
  assert.equal(state.assignments.length, 1);
  context.codexAddTargetGroupId = 'replacement';
  state.assign = async () => { throw new Error('sensitive-group-fixture'); };
  await retry();
  assert.equal(state.groupReloads, 1);
  assert.equal(state.messages[state.messages.length - 1], 'codex.token.pasteGroupFailed');
  assert.deepEqual(pending(), ['one', 'two']);
  state.assign = async () => true;
  const successful = retry();
  await retry();
  await retry('skip');
  await save(state.input);
  await successful;
  assert.deepEqual(state.assignments, [
    { ids: ['one', 'two'], target: 'first' },
    { ids: ['one', 'two'], target: 'replacement' },
    { ids: ['one', 'two'], target: 'replacement' },
  ]);
  assert.equal(state.messages[state.messages.length - 1], 'codex.token.pasteGroupDone');
  assert.deepEqual(pending(), []);
  assert.equal(state.input, row('next'));
  state.assign = async () => false;
  await save(state.input);
  assert.deepEqual(pending(), ['next']);
  state.input = row('last');
  context.codexAddTargetGroupId = null;
  const beforeSkip = [state.writes.length, state.assignments.length, state.refreshes, state.accounts.length];
  await retry('skip');
  await retry();
  assert.deepEqual([state.writes.length, state.assignments.length, state.refreshes, state.accounts.length], beforeSkip);
  assert.deepEqual(pending(), []);
  assert.equal(state.input, row('last'));
  assert.equal(state.statuses[state.statuses.length - 1], 'idle');
  await save(state.input);
  assert.deepEqual(state.writes, ['one', 'two', 'next', 'last']);
  assert.doesNotMatch(state.messages.join(' '), /sensitive|example\.invalid|JBSW|fixture/);
});

test('group retry refuses missing, ambiguous, replaced or newly authorized rows as a batch', async () => {
  const { state, save, retry, row, pending } = pasteGroupHarness();
  await save([row('one'), row('two')].join('\n'));
  const [one, two] = state.accounts;
  state.assign = async () => true;
  for (const rows of [
    [one], [one, two, { ...two }], [one, { ...two, email: 'other@example.invalid' }],
    [one, { ...two, authorization_status: 'active', account_password: 'fixture' }],
  ]) {
    state.accounts = rows;
    await retry();
    assert.equal(state.messages[state.messages.length - 1], 'codex.token.selectionGone');
    assert.deepEqual(pending(), ['one', 'two']);
    assert.equal(state.assignments.length, 1);
  }
  state.accounts = [two, one];
  await retry();
  assert.deepEqual(pending(), []);
  assert.equal(state.assignments.length, 2);
  assert.equal(state.importing, false);
});

test('stale group retry results cannot change a reopened dialog or start a later write', async () => {
  const { state, context, save, retry, row, pending } = pasteGroupHarness();
  await save(row('first'));
  const invalidate = () => { context.pasteRevision.current++; };
  const expectedMessages = state.messages.length;
  state.refresh = async () => { invalidate(); };
  await retry();
  assert.equal(state.assignments.length, 1);
  state.refresh = async () => {};
  for (const outcome of ['success', 'throw']) {
    state.assign = async () => {
      invalidate();
      if (outcome === 'throw') throw new Error('sensitive-write-fixture');
      return true;
    };
    await retry();
    assert.equal(state.importing, false);
    assert.equal(context.pasteSaving.current, false);
  }
  assert.deepEqual(pending(), ['first']);
  assert.equal(state.messages.length, expectedMessages);
  assert.equal(state.groupReloads, 0);
  assert.deepEqual(state.writes, ['first']);
});
