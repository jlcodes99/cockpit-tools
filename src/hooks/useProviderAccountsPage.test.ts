import assert from 'node:assert/strict';
import test from 'node:test';
import { isWorkbuddyAuthError } from '../utils/workbuddyAuth';
import { deferred, loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';

function setup(external = false, importer?: (
  content: string, report: (completed: number, total: number) => void,
) => Promise<{ id: string }[]>, writeText?: (text: string) => Promise<void>, batch?: {
  token: string;
  activate: boolean;
  syncImportedProviders: (saved: { id: string }[]) => Promise<void>;
}) {
  const noop = () => {};
  const events: string[] = [];
  const guided: string[] = [];
  const gate = deferred<void>();
  const activation = deferred<void>();
  const sync = deferred<void>();
  let queued = external;
  let requestImport = noop;
  const target = {
    addEventListener: (event: string, handler: () => void) => {
      if (event === 'external') requestImport = handler;
    },
    removeEventListener: noop,
    setTimeout: noop,
  };
  const scheduled: Array<() => void> = [];
  const setTimeout = (callback: () => void, ms: number) => {
    if (ms < 1000) scheduled.push(callback);
  };
  const t = (key: string, options?: { current?: number; total?: number }) =>
    options?.total ? [options.current, options.total].join('/') : key;
  const h = loadHookModule(new URL('./useProviderAccountsPage.ts', import.meta.url), {
    '../components/account-guide/model': {
      guideAdded: (platform: string, result: { id: string } | { id: string }[]) =>
        guided.push(platform + ':' + (Array.isArray(result) ? result[0] : result).id),
    },
    'react-i18next': { useTranslation: () => ({ t, i18n: { language: 'en' } }) },
    '../utils/accountSyncEvents': {
      normalizeProviderPagePlatformId: () => external ? 'codex' : 'workbuddy',
      emitCurrentAccountChanged: async () => { events.push('current'); },
      emitAccountsChanged: async ({ reason }: { reason: string }) => { events.push(reason); },
    },
    '../utils/privacy': { isPrivacyModeEnabledByDefault: () => false, persistPrivacyModeEnabled: noop },
    '../utils/externalProviderImport': {
      EXTERNAL_PROVIDER_IMPORT_EVENT: 'external',
      consumeQueuedExternalProviderImportForPlatform: () => {
        if (!queued) return null;
        queued = false;
        return { token: batch?.token ?? '[{}]', activate: batch?.activate ?? true };
      },
    },
    '../utils/accountsOverviewFilterPersistence': {
      normalizeAccountsOverviewScope: () => 'workbuddy',
      readAccountsOverviewFilterPersistenceEnabled: () => false,
    },
    './useAccountsOverviewFilterState': {
      useAccountsOverviewFilterState: (_s: unknown, _k: unknown, init: () => unknown) => [init(), noop],
    },
    './useDurableUiSetting': { useDurableUiSetting: () => null, useDurableUiBooleanSetting: () => [false, noop] },
    './useDropdownPanelPlacement': { useDropdownPanelPlacement: () => ({}) },
    './useExportJsonModal': { useExportJsonModal: () => ({}) },
    './useEscClose': { useEscClose: noop },
    './useEnterConfirm': { useEnterConfirm: noop },
    '../components/FileCorruptedModal': {},
    '../components/ModalErrorMessage': { useModalErrorState: () => ({ set: noop }) },
  }, { document: target, window: target, navigator: { clipboard: { writeText } }, console: { error: noop, info: noop, log: noop, warn: noop }, setTimeout });
  let reads = 0;
  const config = {
    platformKey: 'workbuddy',
    isAuthExpiredError: isWorkbuddyAuthError,
    store: {
      accounts: [] as { id: string }[],
      fetchAccounts: async () => { if (++reads > 1) await gate.promise; },
      switchAccount: async (id: string) => { events.push('activate ' + id); await activation.promise; },
      refreshToken: async () => { events.push('quota'); await gate.promise; },
      refreshAllTokens: async () => { events.push('refresh-all'); await sync.promise; },
    },
    onExternalImportCompleted: async () => { events.push('sync'); await sync.promise; },
    dataService: {
      importFromLocal: async () => [{ id: 'a' }],
      importFromJson: importer ?? (async () => [{ id: 'b' }]),
      syncImportedProviders: batch?.syncImportedProviders,
      addWithToken: async () => { throw new Error('save failed'); },
    },
    oauthService: {
      startLogin: async () => ({ loginId: 's', authUrl: 'https://example.invalid/' }),
      completeLogin: async () => {
        if (writeText) await gate.promise;
        return { id: 'c' };
      },
      openAuthUrl: async () => { throw Error('browser unavailable'); },
      cancelLogin: async () => {},
    },
  };
  h.render(() => h.exports.useProviderAccountsPage(config));
  const nextImport = () => { queued = true; requestImport(); };
  return { h, store: config.store, events, guided, gate, activation, sync, reads: () => reads, scheduled, nextImport };
}

test('provider import and OAuth finish after save even when the list read is pending', async () => {
  for (const tab of ['local', 'paste', 'oauth']) {
    const { h, events, guided, gate, reads, scheduled } = setup();
    h.flush().openAddModal(tab);
    if (tab === 'local') void h.flush().handleImportFromLocal();
    if (tab === 'paste') {
      h.flush().setTokenInput('[{}]');
      void h.flush().handleTokenImport();
    }
    h.flush();
    await settlePromises();
    assert.equal(h.flush().addStatus, 'success', tab);
    assert.deepEqual(guided, ['workbuddy:' + (tab === 'local' ? 'a' : tab === 'paste' ? 'b' : 'c')]);
    assert.equal(h.flush().importing, false, tab);
    if (tab === 'local') {
      assert.deepEqual(events, [], 'other windows should wait for the local index to settle');
      assert.equal(reads(), 1);
    }
    for (const refresh of scheduled) refresh();
    assert.deepEqual(events, [tab === 'oauth' ? 'oauth' : 'import']);
    assert.equal(reads(), 2, 'one initial read and one background refresh');
    gate.resolve();
    h.unmount();
  }
});

test('a successful import closes only its own dialog, including when the same tab is reopened', async (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const { h } = setup();
  h.flush().openAddModal('paste');
  h.flush().setTokenInput('[{}]');
  await h.flush().handleTokenImport();
  assert.equal(h.flush().addStatus, 'success');
  t.mock.timers.tick(250);
  h.flush().closeAddModal();
  h.flush().openAddModal('paste');
  h.flush().setTokenInput('[{"id":"new"}]');
  t.mock.timers.tick(1200);
  assert.equal(h.flush().tokenInput, '[{"id":"new"}]');
  assert.equal(h.flush().showAddModal, true);
  await h.flush().handleTokenImport();
  t.mock.timers.tick(1200);
  assert.equal(h.flush().showAddModal, false);
  h.unmount();
});

test('a late import still reports the write or error without replacing the next form', async (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  for (const failed of [true, false]) {
    const result = deferred<{ id: string }[]>();
    const { h, events } = setup(false, () => result.promise);
    h.flush().openAddModal('paste');
    h.flush().setTokenInput('[{}]');
    const saving = h.flush().handleTokenImport();
    h.flush().openAddModal('token');
    h.flush().setTokenInput('draft');
    if (failed) result.reject(Error('disk full'));
    else result.resolve([{ id: 'saved' }]);
    await saving;
    t.mock.timers.tick(1500);
    assert.equal(h.flush().showAddModal, true);
    assert.equal(h.flush().addStatus, 'idle');
    assert.equal(h.flush().addMessage, '');
    assert.equal(h.flush().tokenInput, 'draft');
    assert.equal(h.flush().importing, false);
    if (failed) assert.equal(h.flush().message?.tone, 'error');
    assert.deepEqual(events, failed ? [] : ['import']);
    h.unmount();
  }
});

test('a failed save remains visible and does not notify other views of a new account', async () => {
  const { h, events, guided, reads } = setup();
  h.flush().openAddModal('token');
  h.flush().setTokenInput('fixture');
  await h.flush().handleTokenImport();
  assert.equal(h.flush().addStatus, 'error');
  assert.deepEqual(guided, []);
  assert.equal(h.flush().importing, false);
  assert.equal(reads(), 1);
  assert.deepEqual(events, []);
  h.unmount();
});

test('external batches sync only saved snapshots once, before activation and independently of the optional service', async () => {
  const snapshots: unknown[] = [];
  const provider = deferred<void>();
  const key = { id: 'a', auth_mode: 'apikey', openai_api_key: 'fixture-secret', api_provider_name: 'Yunmoor' };
  const { h, activation, events, gate } = setup(true, async content => {
    if (content.includes('bad')) throw Error('invalid row');
    if (content.includes('mixed')) return [{ ...key, api_provider_name: 'old' }, { id: 'oauth' }];
    return [key];
  }, undefined, {
    token: '[{"mixed":true},{"bad":true},{"updated":true}]', activate: true,
    syncImportedProviders: async saved => { snapshots.push(Array.from(saved)); await provider.promise; },
  });
  await settlePromises();
  assert.deepEqual(snapshots, [[key, { id: 'oauth' }]]);
  assert.deepEqual(events, []);
  provider.resolve();
  await settlePromises();
  assert.deepEqual(events, ['activate a']);
  activation.reject(Error('activation failed'));
  await settlePromises();
  const result = h.flush().externalImportProgress;
  assert.equal(result.status, 'error');
  assert.equal(result.success, 3);
  assert.equal(result.failed, 1);
  assert.ok(!JSON.stringify(result).includes('fixture-secret'));
  assert.equal(snapshots.length, 1);
  gate.resolve();
  h.unmount();
});

test('provider and API service failures stay separate from the external account count', async () => {
  let writes = 0;
  const { h, events, sync, gate, nextImport } = setup(true, undefined, undefined, {
    token: '[{}]', activate: false,
    syncImportedProviders: async () => { if (++writes === 1) throw Error('provider sync failed'); },
  });
  await settlePromises();
  assert.deepEqual(events, ['import', 'sync']);
  sync.reject(Error('API sync failed'));
  await settlePromises();
  const result = h.flush().externalImportProgress;
  assert.equal(result.success, 1);
  assert.equal(result.failed, 0);
  assert.equal(result.providerSyncError, 'provider sync failed');
  assert.equal(result.syncError, 'API sync failed');
  nextImport();
  await settlePromises();
  assert.equal(h.flush().externalImportProgress.providerSyncError, null);
  gate.resolve();
  h.unmount();
});

test('external import waits for activation and requested service sync, but not quota or the list', async () => {
  const { h, events, gate, activation, sync } = setup(true);
  await settlePromises();
  assert.deepEqual(events, ['activate b']);
  const stages = ['receiving', 'parsing', 'importing', 'activating'];
  assert.deepEqual(Array.from(h.flush().externalImportProgress.steps), stages);
  activation.resolve();
  await settlePromises();
  assert.equal(h.flush().externalImportProgress.status, 'refreshing');
  assert.ok(events.includes('quota'));
  assert.ok(events.includes('current'));
  assert.ok(events.includes('sync'));
  sync.resolve();
  await settlePromises();
  assert.equal(h.flush().externalImportProgress.status, 'success');
  assert.deepEqual(Array.from(h.flush().externalImportProgress.steps), [...stages, 'refreshing']);
  gate.resolve();
  h.unmount();
});

test('a failed activation is still reported and cannot publish a current account', async () => {
  const { h, events, activation, reads, gate } = setup(true);
  await settlePromises();
  activation.reject(new Error('activation failed'));
  await settlePromises();
  assert.equal(h.flush().externalImportProgress.status, 'error');
  assert.match(h.flush().externalImportProgress.message, /activation failed/);
  assert.equal(h.flush().externalImportProgress.success, 1);
  assert.equal(reads(), 2, 'show the saved account even though activation failed');
  assert.deepEqual(events, ['activate b']);
  gate.resolve();
  h.unmount();
});

test('a failed external write stops at import without activation, service sync or refresh', async () => {
  const { h, events, reads } = setup(true, async () => { throw Error('unavailable'); });
  await settlePromises();
  const result = h.flush().externalImportProgress;
  assert.equal(result.status, 'error');
  assert.equal(result.failed, 1);
  assert.equal(result.failures[0].error, 'unavailable');
  assert.deepEqual(Array.from(result.steps), ['receiving', 'parsing', 'importing']);
  assert.equal(reads(), 1);
  assert.deepEqual(events, []);
  h.unmount();
});

test('service sync errors stay with their import, including when an older batch finishes last', async () => {
  for (const late of [false, true]) {
    let writes = 0;
    const { h, gate, activation, sync, nextImport } = setup(true, async () => {
      if (++writes === 2) throw new Error('second write failed');
      return [{ id: 'b' }];
    });
    activation.resolve();
    await settlePromises();
    const firstId = h.flush().externalImportProgress.runId;
    const failSync = async () => { sync.reject(Error('first sync failed')); await settlePromises(); };
    if (!late) {
      await failSync();
      const first = h.flush().externalImportProgress;
      assert.equal(first.success, 1);
      assert.equal(first.failed, 0);
      assert.equal(first.syncError, 'first sync failed');
    }
    nextImport();
    await settlePromises();
    if (late) await failSync();
    const second = h.flush().externalImportProgress;
    assert.notEqual(second.runId, firstId);
    assert.equal(second.syncError, null);
    assert.equal(second.status, 'error');
    assert.equal(second.failures[0].error, 'second write failed');
    assert.equal(writes, 2);
    gate.resolve();
    h.unmount();
  }
});

test('a list reload after activation failure remains independent of a new import', async () => {
  const { h, activation, gate, nextImport, reads } = setup(true);
  await settlePromises();
  activation.reject(new Error('activation failed'));
  await settlePromises();
  const first = h.flush().externalImportProgress;
  nextImport();
  await settlePromises();
  const second = h.flush().externalImportProgress;
  assert.notEqual(first.runId, second.runId);
  assert.equal(reads(), 3);
  gate.resolve();
  await settlePromises();
  assert.equal(h.flush().externalImportProgress, second);
  h.unmount();
});

test('JSON import shows progress and refreshes only rows committed before a failure', async () => {
  for (const completed of [0, 2]) {
    const paused = deferred<void>();
    const { h, events, reads, gate } = setup(false, async (_, report) => {
      report(completed, 5);
      await paused.promise;
      throw new Error('invalid record');
    });
    h.flush().openAddModal('paste');
    h.flush().setTokenInput('[{},{},{},{},{}]');
    const pending = h.flush().handleTokenImport();
    assert.equal(h.flush().addStatus, 'loading');
    assert.equal(h.flush().addMessage, String(completed + 1) + '/5');
    paused.resolve();
    await pending;
    assert.equal(h.flush().addStatus, 'error');
    assert.equal(reads(), completed ? 2 : 1);
    assert.deepEqual(events, completed ? ['import'] : []);
    gate.resolve();
    h.unmount();
  }
});

test('WorkBuddy refresh distinguishes expired sign-in from ordinary query failures', async () => {
  for (const [reason, key] of [
    ['WORKBUDDY_REAUTH_REQUIRED', 'common.shared.quota.authExpired'],
    [new Error('WORKBUDDY_REAUTH_REQUIRED'), 'common.shared.quota.authExpired'],
    ['BUDDY_RESOURCE_HTTP: get-user-resource 503', 'common.shared.refreshFailed'],
  ] as const) {
    const { h, gate } = setup();
    const refresh = h.flush().handleRefresh('a');
    gate.reject(reason);
    await refresh;
    assert.equal(h.flush().message.text, key);
    assert.equal(h.flush().message.tone, 'error');
    h.unmount();
  }
});

test('refresh all shows a failure, releases its spinner and does not replay duplicate clicks', async () => {
  const { h, events, sync } = setup();
  const { handleRefreshAll } = h.flush();
  const first = handleRefreshAll();
  await handleRefreshAll();
  assert.equal(h.flush().refreshingAll, true);
  assert.deepEqual(events, ['refresh-all']);
  sync.reject(new Error('offline'));
  await first;
  assert.equal(h.flush().refreshingAll, false);
  assert.equal(h.flush().message.tone, 'error');
  assert.equal(h.flush().message.text, 'common.shared.refreshFailed');
  h.unmount();
});

test('a failed browser launch confirms a copy only after the clipboard accepts this login link', async () => {
  const late = deferred<void>();
  let copies = 0;
  const { h, gate } = setup(false, undefined, async url => {
    assert.equal(url, 'https://example.invalid/');
    copies++;
    if (copies === 1) throw Error('denied');
    if (copies === 3) return late.promise;
  });
  h.flush().openAddModal('oauth');
  h.flush();
  await settlePromises();
  await h.flush().handleOpenOauthUrlWithMode(true);
  assert.equal(h.flush().oauthUrlCopied, false);
  assert.match(h.flush().addMessage, /browser unavailable.*copyFailed/);
  await h.flush().handleOpenOauthUrlWithMode(false);
  assert.equal(h.flush().oauthUrlCopied, true);
  assert.match(h.flush().addMessage, /browser unavailable.*copied/);
  const old = h.flush().handleCopyOauthUrl();
  h.flush().closeAddModal();
  h.flush();
  h.flush().openAddModal('oauth');
  h.flush();
  await settlePromises();
  late.resolve();
  await old;
  assert.equal(h.flush().oauthUrlCopied, false);
  assert.equal(h.flush().addStatus, 'idle');
  h.unmount();
  gate.resolve();
});

test('batch delete excludes accounts removed after selection and preserves remaining selections', () => {
  const { h, store } = setup();
  store.accounts = [{ id: 'a' }, { id: 'b' }];
  h.flush().setSelected(new Set(['a', 'b']));
  store.accounts = [{ id: 'b' }, { id: 'c' }];
  assert.deepEqual(Array.from(h.flush().selected), ['b']);
  h.flush().setSelected(new Set(['a', 'b']));
  h.flush().handleBatchDelete();
  assert.deepEqual(Array.from(h.flush().deleteConfirm.ids), ['b']);
  store.accounts = [{ id: 'c' }];
  assert.equal(h.flush().selected.size, 0);
  h.unmount();
});
