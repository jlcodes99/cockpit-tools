import assert from 'node:assert/strict';
import test from 'node:test';
import { isWorkbuddyAuthError } from '../utils/workbuddyAuth';
import { deferred, loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';

function setup(external = false, importer?: (
  content: string, report: (completed: number, total: number) => void,
) => Promise<{ id: string }[]>) {
  const noop = () => {};
  const events: string[] = [];
  const guided: string[] = [];
  const gate = deferred<void>();
  const activation = deferred<void>();
  const sync = deferred<void>();
  let queued = external;
  const target = { addEventListener: noop, removeEventListener: noop };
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
      consumeQueuedExternalProviderImportForPlatform: () => {
        if (!queued) return null;
        queued = false;
        return { token: '[{}]', activate: true };
      },
    },
    '../utils/accountsOverviewFilterPersistence': {
      normalizeAccountsOverviewScope: () => 'workbuddy',
      readAccountsOverviewFilterPersistenceEnabled: () => false,
    },
    './useAccountsOverviewFilterState': {
      useAccountsOverviewFilterState: (_s: unknown, _k: unknown, init: () => unknown) => [init(), noop],
    },
    './useDurableUiSetting': { useDurableUiBooleanSetting: () => [false, noop] },
    './useDropdownPanelPlacement': { useDropdownPanelPlacement: () => ({}) },
    './useExportJsonModal': { useExportJsonModal: () => ({}) },
    './useEscClose': { useEscClose: noop },
    './useEnterConfirm': { useEnterConfirm: noop },
    '../components/FileCorruptedModal': {},
    '../components/ModalErrorMessage': { useModalErrorState: () => ({ set: noop }) },
  }, { document: target, window: target, console: { error: noop, info: noop, log: noop, warn: noop }, setTimeout });
  let reads = 0;
  const config = {
    platformKey: 'workbuddy',
    isAuthExpiredError: isWorkbuddyAuthError,
    store: {
      accounts: [],
      fetchAccounts: async () => { if (++reads > 1) await gate.promise; },
      switchAccount: async (id: string) => { events.push('activate ' + id); await activation.promise; },
      refreshToken: async () => { events.push('quota'); await gate.promise; },
    },
    onExternalImportCompleted: async () => { events.push('sync'); await sync.promise; },
    dataService: {
      importFromLocal: async () => [{ id: 'a' }],
      importFromJson: importer ?? (async () => [{ id: 'b' }]),
      addWithToken: async () => { throw new Error('save failed'); },
    },
    oauthService: {
      startLogin: async () => ({ loginId: 's', authUrl: 'https://example.invalid/' }),
      completeLogin: async () => ({ id: 'c' }),
    },
  };
  h.render(() => h.exports.useProviderAccountsPage(config));
  return { h, events, guided, gate, activation, sync, reads: () => reads, scheduled };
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

test('external import waits for activation and requested service sync, but not quota or the list', async () => {
  const { h, events, gate, activation, sync } = setup(true);
  await settlePromises();
  assert.deepEqual(events, ['activate b']);
  activation.resolve();
  await settlePromises();
  assert.equal(h.flush().externalImportProgress.status, 'refreshing');
  assert.ok(events.includes('quota'));
  assert.ok(events.includes('current'));
  assert.ok(events.includes('sync'));
  sync.resolve();
  await settlePromises();
  assert.equal(h.flush().externalImportProgress.status, 'success');
  gate.resolve();
  h.unmount();
});

test('a failed activation is still reported and cannot publish a current account', async () => {
  const { h, events, activation } = setup(true);
  await settlePromises();
  activation.reject(new Error('activation failed'));
  await settlePromises();
  assert.equal(h.flush().externalImportProgress.status, 'error');
  assert.match(h.flush().externalImportProgress.message, /activation failed/);
  assert.deepEqual(events, ['activate b']);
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
