import assert from 'node:assert/strict';
import test from 'node:test';
import { Children, isValidElement, type ReactNode } from 'react';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { deferred, loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';
import * as accountService from '../services/accountService';
import { localUsageSummary, type LocalWindows } from '../hooks/useAntigravityAccountWindows';
import type { Account } from '../types/account';
import type { useAccountsPageController } from './AccountsPage';

const accounts: Account[] = Array.from({ length: 22 }, (_, index) => ({
  id: String(index),
  email: `account-${index}@example.test`,
  created_at: index,
  last_used: index,
  token: { oauth_client_key: 'antigravity_unified', access_token: '', refresh_token: '', expires_in: 0, expiry_timestamp: 0, token_type: 'Bearer' },
}));

function renderOverview(refreshQuota?: (id: string, target: string) => Promise<void>, usage?: Map<string, LocalWindows>) {
  const exportedIds: string[][] = [];
  const wakeups: string[] = [];
  const recycleMoves: string[][] = [];
  const assigned: string[][] = [];
  const accountFetchCalls: unknown[] = [];
  const currentFetchCalls: unknown[] = [];
  const errors: unknown[] = [];
  let callbackSubscriptions = 0;
  let receiveCallback: (event: { payload: string }) => void = () => {};
  let onRefresh: (event: { payload: string }) => Promise<void>;
  const noop = () => {};
  const timers: Array<() => void> = [];
  const window = Object.assign(new EventTarget(), { setTimeout: (callback: () => void) => timers.push(callback) });
  const pagination = {};
  const reloadGroups = async () => {};
  const history = { records: [], refresh: noop };
  const filterAccountsByGroup = (items: Account[]) => items.filter((account) => account.id !== '21');
  const controllerModule = loadHookModule(new URL('./AccountsPage.tsx', import.meta.url), {
    '../hooks/useAntigravityAccountWindows': { useAntigravityAccountWindows: () => usage, localUsageSummary },
    '../styles/CompactView.module.css': { default: {} },
    '../utils/antigravityQuotaIssue': loadHookModule(
      new URL('../utils/antigravityQuotaIssue.ts', import.meta.url), {}, { window },
    ).exports,
    '../components/platform/AccountAppearance': { useModernAccounts: () => true, AccountCard: 'div' },
    './AccountsOverviewView': {},
    '../components/AccountLastUsed': {},
    '../components/antigravity/AntigravityCompactQuotas': {},
    '../components/antigravity/CompactGroupColorPicker': {},
    '../components/AntigravityLaunchDialog': {},
    '../components/codex/CodexPlatformLaunch': {},
    '../components/antigravity/AntigravityAccountProxyButton': {},
    '../components/antigravity/AntigravityProxyAccountDialog': {},
    '@tauri-apps/plugin-dialog': { open: async () => ['first.json', 'second.json'] },
    '@tauri-apps/api/core': {
      async invoke(command: string, args?: { accountId: string }) {
        if (command === 'fetch_available_models') return [{ id: 'test-model' }];
        if (command === 'trigger_wakeup') {
          assert.ok(args);
          wakeups.push(args.accountId);
        }
      },
    },
    '@tauri-apps/api/event': { listen: async () => noop },
    '../utils/tauriEventListener': {
      subscribeTauriEvent: (name: string, callback: typeof onRefresh) => {
        if (name === 'accounts:refresh') onRefresh = callback;
        if (name === 'oauth-callback-received') {
          callbackSubscriptions++;
          receiveCallback = callback;
        }
        return noop;
      },
    },
    'react-i18next': { useTranslation: () => ({
      t: (key: string, values?: { failList?: string; error?: string }) =>
        [key, values?.failList || values?.error].filter(Boolean).join(' '),
      i18n: { language: 'en' },
    }) },
    '../stores/useAntigravityProxyStore': { useAntigravityProxyStore: { getState: () => ({ reload: noop }) } },
    '../stores/useAccountStore': {
      useAccountStore: () => ({
        accounts,
        currentAccountsByTarget: {},
        fetchAccounts: async (options?: unknown) => { accountFetchCalls.push(options ?? null); },
        fetchCurrentAccount: async (...args: unknown[]) => { currentFetchCalls.push(args); },
        refreshQuota,
        switchAccountFromDialog: async (id: string) => ({
          account: accounts.find(account => account.id === id), sshResults: [], sshError: false, launchError: null,
        }),
      }),
    },
    '../services/accountService': { ...accountService, importFromLocal: async () => accounts[0] },
    '../services/platformGroupService': {
      assignAccountsToPlatformGroup: async (_: string, group: string, ids: string[]) => assigned.push([group, ...ids]),
    },
    '../services/groupService': { getDisplayGroups: async () => [] },
    '../hooks/usePagination': pagination,
    '../hooks/usePlatformAccountGroups': {
      usePlatformAccountGroups: () => ({
        activeGroupId: 'folder', activeGroup: { id: 'folder', accountIds: accounts.slice(0, 21).map(a => a.id) },
        groups: [{ id: 'folder' }], reloadGroups, filterAccountsByGroup,
      }),
    },
    '../utils/externalProviderImport': {
      EXTERNAL_PROVIDER_IMPORT_EVENT: 'external-provider-import',
      consumeQueuedExternalProviderImportForPlatform: noop,
    },
    '../hooks/useAccountsOverviewFilterState': {
      useAccountsOverviewFilterState: (_scope: string, _field: string, initial: () => unknown): unknown =>
        controllerModule.hooks.useState(initial),
    },
    '../hooks/useDurableUiSetting': { useDurableUiSetting: () => null },
    '../hooks/useAccountsOverviewLayout': { useAccountsOverviewLayout: () => ['grid', noop] },
    '../hooks/useAntigravityRuntimeTarget': { useAntigravityRuntimeTarget: () => 'ide' },
    '../hooks/useLocalHistory': { useLocalHistory: () => history },
    '../hooks/useAntigravityRecycleJob': {
      useAntigravityRecycleJob: () => ({
        start: async (ids: string[]) => { recycleMoves.push(Array.from(ids)); return true; },
      }),
    },
    '../hooks/useExportJsonModal': {
      useExportJsonModal: () => ({
        startExport: async (ids: string[]) => { exportedIds.push(Array.from(ids)); },
      }),
    },
    '../components/ModalErrorMessage': { useModalErrorState: () => ({ set: noop }) },
    '../hooks/useMfaCountdown': { useMfaCountdown: noop },
    '../hooks/useStaticCountdownNow': { useStaticCountdownNow: () => Date.now() },
    '../hooks/useAccountNoteMailPreview': { useAccountNoteMailPreview: () => ({ resetAccountNoteMailPreview: noop }) },
    '../hooks/useRemotePlatformContext': { useRemotePlatformContext: () => ({ isRemote: false, getUsageBadges: () => [], isAccountBoundToActiveEnv: () => false }) },
    '../services/mfaRecoveryService': { loadSavedMfaRecords: () => [], subscribeMfaVault: () => noop },
    '../hooks/useRememberMfaQuery': { useRememberMfaQuery: () => noop },
    '../hooks/useAccountFormLoad': { useAccountFormLoad: () => ({ status: 'ready', reset: noop }) },
    '../hooks/useEscClose': { useEscClose: noop },
    '../hooks/useEnterConfirm': { useEnterConfirm: noop },
  }, { window, console: { ...console, info: noop, error: (e: unknown) => errors.push(e) }, setTimeout: noop });
  Object.assign(pagination, loadHookModule(new URL('../hooks/usePagination.ts', import.meta.url), {
    react: controllerModule.hooks,
  }, { window }).exports);
  const render: typeof useAccountsPageController = controllerModule.exports.useAccountsPageController;
  const overview: ReturnType<typeof useAccountsPageController> = controllerModule.render(() => render({}));
  return {
    overview,
    timers,
    flush: (): typeof overview => controllerModule.flush(),
    exportedIds,
    wakeups,
    recycleMoves,
    assigned,
    callbackReceived: (flowId: string) => receiveCallback({ payload: flowId }),
    callbackSubscriptions: () => callbackSubscriptions,
    accountFetchCalls,
    currentFetchCalls,
    refreshEvent: (payload: string) => onRefresh({ payload }),
    errors,
    unmount: controllerModule.unmount,
  };
}

for (const command of ['start_oauth_login', 'complete_oauth_login']) {
  test(`a new Google code can be submitted after ${command} fails`, async (t) => {
    Object.defineProperty(globalThis, 'window', { configurable: true, value: new EventTarget() });
    t.after(() => { clearMocks(); Reflect.deleteProperty(globalThis, 'window'); });
    const pending = deferred<Account>();
    const retried = deferred<Account>();
    const cancellation = deferred<void>();
    let cancellations = 0;
    let links = 0;
    let attempts = 0;
    let submissions = 0;
    let flowId = '';
    mockIPC((name, args) => {
      const id = (args as { flowId: string }).flowId;
      if (name === 'prepare_oauth_url') {
        assert.ok(id);
        assert.notEqual(id, flowId);
        flowId = id;
        return `link-${++links}`;
      }
      assert.equal(id, flowId);
      if (name === 'submit_oauth_callback_url') { submissions++; return; }
      if (name === 'cancel_oauth_login') { cancellations++; return cancellation.promise; }
      if (name === 'complete_oauth_login' && submissions === 2) { attempts++; return retried.promise; }
      if (name === command) { attempts++; return pending.promise; }
      assert.fail(name);
    });
    const fixture = renderOverview();
    t.after(fixture.unmount);
    fixture.overview.openAddModal('oauth');
    fixture.flush();
    await settlePromises();
    const modal = fixture.flush();
    assert.equal(modal.oauthUrl, 'link-1');
    const waiting = command === 'start_oauth_login' ? modal.handleOAuthStart(null) : undefined;
    fixture.flush().setOauthCallbackInput('first-code');
    await fixture.flush().handleSubmitOauthCallbackUrl();
    fixture.callbackReceived(flowId);
    assert.equal(fixture.flush().oauthCallbackSubmitting, true);
    await fixture.flush().handleSubmitOauthCallbackUrl();
    assert.equal(submissions, 1);
    assert.equal(attempts, 1);
    const officialFailure = 'Eligibility check failed: Verification required.\nVerify account: https://accounts.google.com/check?flow=1';
    pending.reject(new Error(command === 'start_oauth_login' ? 'ANTIGRAVITY_OAUTH_CODE_REJECTED' : officialFailure));
    await settlePromises();
    assert.equal(cancellations, 1);
    fixture.callbackReceived(flowId);
    const cancelling = fixture.flush();
    assert.equal(cancelling.addStatus, 'loading');
    assert.equal(cancelling.oauthUrl, 'link-1');
    assert.equal(attempts, 1);
    assert.equal(links, 1);
    cancellation.resolve();
    await waiting;
    await settlePromises();
    fixture.flush();
    await settlePromises();
    const retry = fixture.flush();
    assert.equal(retry.addStatus, 'error');
    assert.equal(retry.oauthUrl, 'link-2');
    assert.equal(retry.addMessage, command === 'start_oauth_login' ? 'common.shared.oauth.codeRejected' : officialFailure);
    retry.dismissAddFailure();
    assert.equal(fixture.flush().addMessage, '');
    assert.equal(fixture.flush().showAddModal, true);
    assert.equal(fixture.flush().oauthUrl, 'link-2');
    assert.equal(retry.oauthCallbackInput, '');
    assert.equal(retry.oauthCallbackSubmitting, false);
    fixture.callbackReceived('stale-flow');
    assert.equal(attempts, 1);
    retry.setOauthCallbackInput('second-code');
    await fixture.flush().handleSubmitOauthCallbackUrl();
    assert.equal(submissions, 2);
    // The IPC acknowledgement can arrive before the callback event.
    assert.equal(attempts, 2);
    assert.equal(fixture.flush().addStatus, 'loading');
    fixture.callbackReceived(flowId);
    assert.equal(attempts, 2);
    assert.equal(fixture.callbackSubscriptions(), 1);
    retried.reject(new Error('retry failed'));
    await settlePromises();
    assert.equal(fixture.flush().oauthCallbackSubmitting, false);
  });
}

test('closing an unfinished Google login cannot cancel or submit to a reopened dialog', async (t) => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: new EventTarget() });
  t.after(() => { clearMocks(); Reflect.deleteProperty(globalThis, 'window'); });
  const old = deferred<string>();
  const opened: string[] = [];
  const cancelled: string[] = [];
  mockIPC((name, args) => {
    const { flowId, accountId } = args as { flowId: string; accountId?: string };
    if (name === 'prepare_oauth_url') {
      opened.push(flowId);
      if (opened.length === 1) {
        assert.equal(accountId, undefined);
        return old.promise;
      }
      assert.equal(accountId, accounts[0].id);
      return 'new-link';
    }
    if (name === 'cancel_oauth_login') { cancelled.push(flowId); return; }
    assert.fail(name);
  });
  const fixture = renderOverview();
  t.after(fixture.unmount);
  fixture.overview.openAddModal('oauth');
  fixture.flush();
  await settlePromises();
  fixture.flush().closeAddModal();
  fixture.flush();
  fixture.overview.openPendingOAuthAccount(accounts[0]);
  fixture.flush();
  await settlePromises();
  assert.equal(fixture.flush().oauthUrl, 'new-link');
  old.resolve('old-link');
  await settlePromises();
  fixture.callbackReceived(opened[0]);
  assert.equal(fixture.flush().oauthUrl, 'new-link');
  assert.equal(opened.length, 2);
  assert.notEqual(opened[0], opened[1]);
  assert.ok(cancelled.length > 0 && cancelled.every(id => id === opened[0]));
});

test('rejected Google code from a copied link is cleared and the draft survives dismissal', async (t) => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: new EventTarget() });
  t.after(() => { clearMocks(); Reflect.deleteProperty(globalThis, 'window'); });
  let links = 0;
  mockIPC((name) => {
    if (name === 'prepare_oauth_url') return `link-${++links}`;
    if (name === 'submit_oauth_callback_url') throw new Error('ANTIGRAVITY_OAUTH_CODE_REJECTED');
    if (name !== 'cancel_oauth_login') assert.fail(name);
  });
  const fixture = renderOverview();
  t.after(fixture.unmount);
  fixture.overview.openPendingOAuthAccount(accounts[0]);
  fixture.flush();
  await settlePromises();
  fixture.flush().setOauthCallbackInput('rejected-code');
  await fixture.flush().handleSubmitOauthCallbackUrl();
  const failure = fixture.flush();
  assert.equal(failure.addMessage, 'common.shared.oauth.codeRejected');
  assert.equal(failure.oauthCallbackInput, '');
  assert.equal(failure.oauthCallbackSubmitting, false);
  failure.dismissAddFailure();
  await settlePromises();
  const retry = fixture.flush();
  assert.equal(retry.pendingOAuthAccount?.id, accounts[0].id);
  assert.equal(retry.oauthUrl, 'link-2');
  assert.equal(retry.addStatus, 'idle');
});

function clickCompactSwitch(view: ReactNode, accountId: string) {
  const nodes: ReactNode[] = [view];
  for (const node of nodes) {
    if (!isValidElement<{ children?: ReactNode; 'data-guide-use'?: string; onClick: (event: { stopPropagation(): void }) => void }>(node)) continue;
    if (node.props['data-guide-use'] === accountId) {
      node.props.onClick({ stopPropagation() {} });
      return;
    }
    nodes.push(...Children.toArray(node.props.children));
  }
  assert.fail("Compact switch action missing");
}

test('a desktop switch report confirms the local selection, not the running client identity', async (t) => {
  const fixture = renderOverview();
  t.after(fixture.unmount);
  clickCompactSwitch(fixture.overview.renderCompactView(), accounts[0].id);
  const dialog = fixture.flush();
  assert.equal(dialog.launchAccount?.id, accounts[0].id);
  await dialog.confirmLaunchSwitch('antigravity', true);
  assert.equal(fixture.flush().message?.text, 'antigravityLaunch.desktopAccountSelected');
});

test('pasted tokens request background quota and JSON keeps saved rows visible through partial or complete failure', async (t) => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: new EventTarget() });
  t.after(() => { clearMocks(); Reflect.deleteProperty(globalThis, 'window'); });
  let foreground = 0;
  const fixture = renderOverview(async () => { foreground++; });
  t.after(fixture.unmount);
  const requests: string[] = [];
  const failed = [{ email: '#2', error: 'invalid_grant' }];
  let imported = [accounts[3]];
  mockIPC((command, args) => {
    requests.push(command);
    assert.equal((args as { refreshQuota: boolean }).refreshQuota, true);
    if (command === 'add_account') return accounts[requests.length - 1];
    if (command === 'import_from_json') return { imported, failed };
    assert.fail(command);
  });
  fixture.overview.openAddModal('token');
  fixture.flush().setTokenInput('token-one\ntoken-two\ntoken-one');
  await fixture.flush().handleTokenImport();
  await fixture.refreshEvent('account_added');
  await fixture.refreshEvent('import_from_json');
  assert.equal(foreground, 0);
  assert.deepEqual(requests, ['add_account', 'add_account']);
  assert.deepEqual(fixture.assigned, [['folder', '0', '1']]);
  assert.equal(fixture.flush().addStatus, 'success');
  assert.equal(fixture.flush().importing, false);

  fixture.flush().setTokenInput('[{},{}]');
  await fixture.flush().handleTokenImport();
  assert.equal(fixture.flush().addStatus, 'error');
  assert.match(fixture.flush().addMessage, /messages.importSuccess\nmessages.importPartialFailed #2 messages.antigravityUnifiedLoginUnavailable/);
  assert.deepEqual(fixture.assigned[1], ['folder', '3']);

  imported = [];
  await fixture.flush().handleTokenImport();
  assert.equal(fixture.flush().addStatus, 'error');
  assert.doesNotMatch(fixture.flush().addMessage, /importSuccess/);
  assert.match(fixture.flush().addMessage, /messages.antigravityUnifiedLoginUnavailable/);
  assert.equal(fixture.assigned.length, 2);
});

test('tokens, delimited rows, pasted JSON and files all leave grant detection to the backend', async (t) => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: new EventTarget() });
  t.after(() => { clearMocks(); Reflect.deleteProperty(globalThis, 'window'); });
  const fixture = renderOverview();
  t.after(fixture.unmount);
  const requests: unknown[] = [];
  mockIPC((command, args) => {
    requests.push([command, (args as { mode: string }).mode]);
    if (command === 'add_account') throw new Error('invalid_grant');
    return { imported: [], failed: [{ email: '#1', error: 'invalid_grant' }] };
  });
  fixture.overview.openAddModal('token');
  fixture.flush().setTokenInput('1//fixture');
  assert.equal(fixture.flush().tokenInput, '1//fixture');
  await fixture.flush().handleTokenImport();
  for (const input of ['a@example.org----password----notes----1//fixture', '{"refresh_token":"1//fixture"}']) {
    fixture.flush().setTokenInput(input);
    await fixture.flush().handleTokenImport();
    assert.equal(fixture.flush().addStatus, 'error');
  }
  fixture.flush().changeAddTab('import');
  await fixture.flush().handleImportFromFiles();
  fixture.flush().openAddModal('token');
  fixture.flush().setTokenInput('1//other');
  await fixture.flush().handleTokenImport();
  assert.deepEqual(requests, [
    ['add_account', undefined], ['import_from_json', undefined], ['import_from_json', undefined],
    ['import_from_files', undefined], ['add_account', undefined],
  ]);
});

test('file import keeps successful rows grouped but reports unreadable files and never calls total failure a success', async (t) => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: new EventTarget() });
  t.after(() => { clearMocks(); Reflect.deleteProperty(globalThis, 'window'); });
  const fixture = renderOverview();
  t.after(fixture.unmount);
  let imported = [accounts[3]];
  mockIPC((command) => {
    assert.equal(command, 'import_from_files');
    return { imported, failed: [{ email: '#2', error: 'invalid JSON' }] };
  });
  fixture.overview.openAddModal('token');
  await fixture.flush().handleImportFromFiles();
  assert.deepEqual(fixture.assigned, [['folder', '3']]);
  assert.equal(fixture.flush().addStatus, 'error');
  assert.match(fixture.flush().addMessage, /messages.importSuccess\nmessages.importPartialFailed #2 invalid JSON/);
  imported = [];
  await fixture.flush().handleImportFromFiles();
  assert.equal(fixture.flush().addStatus, 'error');
  assert.doesNotMatch(fixture.flush().addMessage, /importSuccess/);
  assert.match(fixture.flush().addMessage, /invalid JSON/);
  assert.equal(fixture.flush().importing, false);
});

test('group quota refresh limits concurrency and reports total failure, partial failure and recovery', async (t) => {
  let active = 0;
  let peak = 0;
  let failed = 21;
  const queried: string[] = [];
  const fixture = renderOverview(async (id) => {
    queried.push(id);
    peak = Math.max(peak, ++active);
    await settlePromises();
    active--;
    if (Number(id) < failed) throw new Error('HTTP 503');
  });
  t.after(fixture.unmount);
  await fixture.overview.handleRefreshAll();
  assert.equal(queried.length, 21);
  assert.ok(!queried.includes('21'));
  assert.equal(peak, 3);
  assert.equal(fixture.flush().message?.text, 'common.codexUsage.accountRefreshFailed');
  failed = 1;
  await fixture.flush().handleRefreshAll();
  assert.equal(fixture.flush().message?.text, 'common.codexUsage.refreshPartial');
  failed = 0;
  await fixture.flush().handleRefreshAll();
  assert.equal(fixture.flush().message, null);
  assert.equal(fixture.flush().refreshingAll, false);
});

test('local import assigns the selected group before quota returns and keeps success on quota failure', async (t) => {
  const quota = deferred<void>();
  const requests: string[][] = [];
  const fixture = renderOverview((id, target) => {
    requests.push([id, target]);
    return quota.promise;
  });
  t.after(fixture.unmount);
  fixture.overview.openAddModal('import');
  await fixture.flush().handleImportFromLocal('antigravity');
  assert.deepEqual(requests, [['0', 'antigravity']]);
  assert.deepEqual(fixture.assigned, [['folder', '0']]);
  assert.equal(fixture.flush().importing, false);
  assert.equal(fixture.flush().refreshing.has('0'), true);
  const failure = new Error('quota unavailable');
  quota.reject(failure);
  await settlePromises();
  assert.deepEqual(fixture.errors, [failure]);
  assert.equal(fixture.flush().refreshing.has('0'), false);
  assert.equal(fixture.flush().addStatus, 'success');
  assert.equal(fixture.flush().addMessage, 'messages.importLocalSuccess');
});

test('Antigravity batch actions share the filtered selection across pages of a folder', async (t) => {
  const fixture = renderOverview();
  t.after(fixture.unmount);
  let { overview } = fixture;
  assert.equal(overview.filteredAccounts.length, 21);
  assert.equal(overview.paginatedIds.length, 20);

  overview.toggleSelectAll();
  overview.pagination.goToNextPage();
  overview = fixture.flush();
  assert.equal(overview.selected.size, 20);
  assert.equal(overview.allPaginatedSelected, false);
  overview.toggleSelectAll();
  overview = fixture.flush();
  assert.equal(overview.selected.size, 21);

  const match = overview.pagination.pageItems[0];
  overview.setSearchQuery(match.email);
  overview = fixture.flush();
  assert.deepEqual([...overview.selected], [match.id]);
  assert.equal(overview.exportSelectionCount, 1);
  await overview.handleExport();
  await overview.handleWakeupSelected();
  overview.handleBatchDelete();
  overview = fixture.flush();
  await overview.confirmDelete();
  assert.deepEqual(fixture.exportedIds, [[match.id]]);
  assert.deepEqual(fixture.wakeups, [match.id]);
  assert.deepEqual(fixture.recycleMoves, [[match.id]]);

  overview.setSearchQuery('');
  overview = fixture.flush();
  assert.equal(overview.selected.size, 0);
});

test('external credential and auto-local sync refresh active account quietly without quota storm', async (t) => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: new EventTarget() });
  t.after(() => { clearMocks(); Reflect.deleteProperty(globalThis, 'window'); });
  let foregroundQuotaRefreshes = 0;
  const fixture = renderOverview(async () => { foregroundQuotaRefreshes++; });
  t.after(fixture.unmount);

  const baselineAccountFetches = fixture.accountFetchCalls.length;
  const baselineCurrentFetches = fixture.currentFetchCalls.length;

  await fixture.refreshEvent('auto_import_from_local');
  await fixture.refreshEvent('external_credential_sync');

  assert.equal(foregroundQuotaRefreshes, 0);
  assert.deepEqual(
    JSON.parse(JSON.stringify(fixture.accountFetchCalls.slice(baselineAccountFetches))),
    [
      { background: true, fresh: true },
      { background: true, fresh: true },
    ],
  );
  assert.deepEqual(
    JSON.parse(JSON.stringify(fixture.currentFetchCalls.slice(baselineCurrentFetches))),
    [
      ['ide', { fresh: true }],
      ['ide', { fresh: true }],
    ],
  );
});


test('the default unified OAuth flow uses agy and retries missing CLI setup', async (t) => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: new EventTarget() });
  t.after(() => { clearMocks(); Reflect.deleteProperty(globalThis, 'window'); });
  let attempts = 0;
  mockIPC((name, args) => {
    if (name === 'cancel_oauth_login') return;
    assert.equal(name, 'prepare_oauth_url');
    assert.equal((args as { mode?: string })?.mode, 'unified');
    if (++attempts === 1) throw new Error('ANTIGRAVITY_UNIFIED_CLI_REQUIRED');
    return 'unified-link';
  });
  const fixture = renderOverview();
  t.after(fixture.unmount);
  fixture.overview.openAddModal('oauth');
  fixture.flush();
  await settlePromises();
  assert.equal(fixture.flush().oauthPrepareError, 'ANTIGRAVITY_UNIFIED_CLI_REQUIRED');
  fixture.flush().retryOAuthPrepare();
  fixture.flush();
  await settlePromises();
  assert.equal(fixture.flush().oauthUrl, 'unified-link');
  assert.equal(attempts, 2);
});

test('saved standard accounts can switch and manual reauthorization preserves notes', async (t) => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: new EventTarget() });
  const original = accounts[0];
  accounts[0] = { ...original, notes: 'keep', token: { ...original.token, oauth_client_key: 'antigravity_enterprise' } };
  t.after(() => { accounts[0] = original; clearMocks(); Reflect.deleteProperty(globalThis, 'window'); });
  const fixture = renderOverview();
  t.after(fixture.unmount);
  let loginArgs: Record<string, unknown> | undefined;
  mockIPC((command, args) => {
    if (command === 'prepare_oauth_url') {
      assert.equal((args as { accountId: string }).accountId, original.id);
      return 'link';
    }
    if (command === 'start_oauth_login') {
      loginArgs = args as Record<string, unknown>;
      return original;
    }
    if (command !== 'cancel_oauth_login' && command !== 'plugin:event|emit') assert.fail(command);
  });
  clickCompactSwitch(fixture.overview.renderCompactView(), original.id);
  assert.equal(fixture.flush().launchAccount?.id, original.id);
  assert.ok(!fixture.flush().pendingOAuthAccount);
  fixture.flush().closeLaunchDialog();
  fixture.flush().openPendingOAuthAccount(accounts[0]);
  const dialog = fixture.flush();
  assert.equal(dialog.pendingOAuthAccount?.email, original.email);
  assert.equal(dialog.pendingOAuthAccount?.notes, 'keep');
  await settlePromises();
  await fixture.flush().handleOAuthStart(null);
  assert.equal(loginArgs?.expectedEmail, original.email);
  assert.equal(loginArgs?.note, undefined);
  assert.equal(loginArgs?.accountPassword, undefined);
  assert.deepEqual(fixture.assigned, []);
});

test('changing auth mode replaces the flow and code, ignores late results and resets on reopen', async (t) => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: new EventTarget() });
  t.after(() => { clearMocks(); Reflect.deleteProperty(globalThis, 'window'); });
  const first = deferred<string>();
  const modes: string[] = [];
  const flows: string[] = [];
  const cancelled: string[] = [];
  const submitted: string[] = [];
  mockIPC((name, args) => {
    const { flowId, mode, accountId, callbackUrl } = args as Record<string, string>;
    if (name === 'prepare_oauth_url') {
      assert.equal(accountId, accounts[0].id);
      flows.push(flowId);
      modes.push(mode);
      return flows.length === 1 ? first.promise : mode + '-' + flows.length;
    }
    if (name === 'cancel_oauth_login') { cancelled.push(flowId); return; }
    if (name === 'submit_oauth_callback_url') { submitted.push(callbackUrl); return; }
    assert.fail(name);
  });
  const fixture = renderOverview();
  t.after(fixture.unmount);
  fixture.overview.openPendingOAuthAccount(accounts[0]);
  fixture.flush();
  await settlePromises();
  fixture.flush().changeOAuthMode('legacy');
  fixture.flush();
  await settlePromises();
  first.resolve('stale-unified');
  await settlePromises();
  fixture.callbackReceived(flows[0]);
  assert.equal(fixture.flush().oauthUrl, 'legacy-2');
  fixture.flush().setOauthCallbackInput('unused');
  fixture.flush().changeOAuthMode('unified');
  fixture.flush();
  await settlePromises();
  const unified = fixture.flush();
  assert.equal(unified.oauthUrl, 'unified-3');
  assert.equal(unified.oauthCallbackInput, '');
  await unified.handleSubmitOauthCallbackUrl();
  assert.deepEqual(submitted, []);
  assert.ok(cancelled.includes(flows[0]) && cancelled.includes(flows[1]));
  unified.changeOAuthMode('legacy');
  fixture.flush();
  await settlePromises();
  fixture.flush().closeAddModal();
  fixture.flush();
  fixture.flush().openPendingOAuthAccount(accounts[0]);
  fixture.flush();
  await settlePromises();
  assert.equal(fixture.flush().oauthMode, 'unified');
  assert.deepEqual(modes, ['unified', 'legacy', 'unified', 'legacy', 'unified']);
  assert.equal(new Set(flows).size, flows.length);
});

test('pending tab saves a grouped draft without starting Google login or closing another tab', async (t) => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: new EventTarget() });
  t.after(() => { clearMocks(); Reflect.deleteProperty(globalThis, 'window'); });
  const commands: string[] = [];
  mockIPC((name, args) => {
    commands.push(name);
    if (name === 'prepare_oauth_url') return 'new-link';
    if (name === 'cancel_oauth_login') return;
    assert.equal(name, 'create_pending_oauth_account');
    assert.equal((args as { email: string }).email, 'draft@example.test');
    assert.equal((args as { note: string }).note, 'draft note');
    return { ...accounts[0], id: 'draft', pending_oauth: true };
  });
  const fixture = renderOverview();
  t.after(fixture.unmount);
  fixture.overview.openAddModal('pending');
  fixture.flush().setPendingOAuthEmailInput('invalid');
  await fixture.flush().handleSavePendingOAuthAccount();
  assert.ok(fixture.flush().pendingOAuthEmailError);
  assert.deepEqual(commands, []);
  fixture.flush().setPendingOAuthEmailInput(' draft@example.test ');
  fixture.flush().openOAuthAccountNoteModal();
  fixture.flush().updateEditingAccountNoteForm({ note: 'draft note' });
  await fixture.flush().handleSaveAccountNote();
  const save = fixture.flush().handleSavePendingOAuthAccount;
  await Promise.all([save(), save()]);
  assert.equal(fixture.flush().addStatus, 'success');
  assert.deepEqual(commands, ['create_pending_oauth_account']);
  assert.deepEqual(fixture.assigned, [['folder', 'draft']]);
  fixture.flush().changeAddTab('oauth');
  fixture.flush();
  await settlePromises();
  for (const callback of fixture.timers) callback();
  assert.equal(fixture.flush().showAddModal, true);
  assert.equal(fixture.flush().pendingOAuthAccount, null);
  assert.equal(fixture.flush().oauthUrl, 'new-link');
});

test('switching tabs cancels the old flow and keeps pending details out of Google login', async (t) => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: new EventTarget() });
  t.after(() => { clearMocks(); Reflect.deleteProperty(globalThis, 'window'); });
  const flows: string[] = [];
  const cancelled: string[] = [];
  const logins: Record<string, unknown>[] = [];
  mockIPC((name, args) => {
    const data = args as Record<string, string>;
    if (name === 'prepare_oauth_url') { flows.push(data.flowId); return data.flowId; }
    if (name === 'cancel_oauth_login') { cancelled.push(data.flowId); return; }
    if (name === 'complete_oauth_login') { logins.push(data); return accounts[0]; }
    if (name !== 'submit_oauth_callback_url' && name !== 'plugin:event|emit') assert.fail(name);
  });
  const fixture = renderOverview();
  t.after(fixture.unmount);
  fixture.overview.openAddModal('oauth');
  fixture.flush();
  await settlePromises();
  fixture.flush().setOauthCallbackInput('old-code');
  fixture.flush().changeAddTab('pending');
  fixture.flush();
  await settlePromises();
  fixture.callbackReceived(flows[0]);
  assert.deepEqual(cancelled, [flows[0]]);
  assert.equal(fixture.flush().oauthUrl, '');
  assert.equal(fixture.flush().oauthCallbackInput, '');
  assert.equal(logins.length, 0);
  fixture.flush().setPendingOAuthEmailInput('unrelated@example.test');
  fixture.flush().openOAuthAccountNoteModal();
  fixture.flush().updateEditingAccountNoteForm({ note: 'private', accountPassword: 'fixture' });
  await fixture.flush().handleSaveAccountNote();
  fixture.flush().changeAddTab('oauth');
  fixture.flush();
  await settlePromises();
  assert.notEqual(flows[1], flows[0]);
  fixture.flush().setOauthCallbackInput('new-code');
  await fixture.flush().handleSubmitOauthCallbackUrl();
  await settlePromises();
  assert.equal(logins.length, 1);
  assert.equal(logins[0].flowId, flows[1]);
  assert.equal(logins[0].expectedEmail, undefined);
  assert.equal(logins[0].note, undefined);
  assert.equal(logins[0].accountPassword, undefined);
});

test('failed unified login can switch the same account to legacy once without auto-fallback', async (t) => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: new EventTarget() });
  t.after(() => { clearMocks(); Reflect.deleteProperty(globalThis, 'window'); });
  const modes: string[] = [];
  const submitted: string[] = [];
  mockIPC((name, args) => {
    const data = args as Record<string, string>;
    if (name === 'prepare_oauth_url') {
      assert.equal(data.accountId, accounts[0].id);
      modes.push(data.mode);
      return data.mode + '-' + modes.length;
    }
    if (name === 'submit_oauth_callback_url') {
      submitted.push(data.callbackUrl);
      throw new Error('Verification required.\nVerify account: https://accounts.google.com/check');
    }
    if (name !== 'cancel_oauth_login') assert.fail(name);
  });
  const fixture = renderOverview();
  t.after(fixture.unmount);
  fixture.overview.openPendingOAuthAccount(accounts[0]);
  fixture.flush();
  await settlePromises();
  fixture.flush().setOauthCallbackInput('first');
  await fixture.flush().handleSubmitOauthCallbackUrl();
  const failure = fixture.flush();
  assert.match(failure.addMessage, /Verify account/);
  assert.ok(modes.every(mode => mode === 'unified'));
  assert.ok(failure.tryLegacyLogin);
  failure.tryLegacyLogin();
  fixture.flush();
  await settlePromises();
  const retry = fixture.flush();
  assert.equal(retry.oauthMode, 'legacy');
  assert.match(retry.oauthUrl, /^legacy-/);
  assert.equal(retry.pendingOAuthAccount?.id, accounts[0].id);
  assert.equal(retry.oauthCallbackInput, '');
  assert.equal(retry.addMessage, '');
  assert.deepEqual(submitted, ['first']);
  retry.setOauthCallbackInput('second');
  await fixture.flush().handleSubmitOauthCallbackUrl();
  assert.equal(fixture.flush().tryLegacyLogin, undefined);
  assert.deepEqual(submitted, ['first', 'second']);
});


test('temporary manual quota errors expire without clearing a newer message or prompting for login', async t => {
  const fixture = renderOverview(async () => { throw Error('Account error: ANTIGRAVITY_QUOTA_CLI_TIMEOUT'); });
  t.after(fixture.unmount);
  await fixture.overview.handleRefresh('0');
  assert.equal(fixture.flush().message?.text, 'common.codexUsage.accountRefreshFailed');
  const clear = fixture.timers[fixture.timers.length - 1];
  fixture.flush().setMessage({ text: 'new message' });
  clear();
  assert.equal(fixture.flush().message?.text, 'new message');
  await fixture.flush().handleRefresh('0');
  fixture.timers[fixture.timers.length - 1]();
  assert.equal(fixture.flush().message, null);
  await fixture.flush().handleRefresh('0', 'antigravity', false);
  assert.equal(fixture.flush().message, null);
});

test('valid accounts retain temporary failures and CLI setup cases but exclude explicit ineligibility', t => {
  const reasons = ['ANTIGRAVITY_QUOTA_CLI_FAILED', 'ANTIGRAVITY_QUOTA_CLI_REQUIRED',
    'ANTIGRAVITY_QUOTA_CLI_REGION_INELIGIBLE', 'invalid_grant'];
  const original = accounts.slice(0, reasons.length);
  t.after(() => { accounts.splice(0, reasons.length, ...original); });
  reasons.forEach((reason, i) => {
    accounts[i] = { ...original[i],
      agy_quota_check: { started_at: 200_000_000, error: { reason }, fallback_succeeded: false },
      quota_error: { message: reason, reason, timestamp: 200 },
      quota: i === 0 ? { last_updated: 100, models: [{ name: 'gemini', percentage: 49, reset_time: '' }] } : undefined,
    };
  });
  const fixture = renderOverview();
  t.after(fixture.unmount);
  fixture.overview.toggleFilterTypeValue('__valid_accounts__');
  const view = fixture.flush();
  const ids = new Set(view.filteredAccounts.map(a => a.id));
  assert.ok(ids.has('0') && ids.has('1'));
  assert.ok(!ids.has('2') && !ids.has('3'));
  for (const render of [view.renderGridView, view.renderListView, view.renderCompactView]) {
    const nodes: ReactNode[] = [render()];
    for (const node of nodes) {
      if (!isValidElement<{ children?: ReactNode; title?: string; 'data-historical'?: boolean }>(node)) continue;
      assert.notEqual(node.props['data-historical'], true);
      assert.notEqual(node.props.title, 'accounts.actions.viewError');
      nodes.push(...Children.toArray(node.props.children));
    }
  }
});

test('token details sit beside zero credits in all views and clicks do not select the account', t => {
  const original = accounts[0];
  accounts[0] = { ...original, quota: { last_updated: 100, models: [],
    credits: [{ credit_type: 'AI', credit_amount: '0' }] } };
  t.after(() => { accounts[0] = original; });
  const rows = ['gemini:5h', 'gemini:weekly'].map((windowKey, i) =>
    [windowKey, { accountId: original.id, windowKey, startAt: 0, totalTokens: 123 + i, turns: 2 }] as const);
  const fixture = renderOverview(undefined, new Map([[original.id, new Map(rows)]]));
  t.after(fixture.unmount);
  const view = fixture.overview;
  for (const render of [view.renderGridView, view.renderListView, view.renderCompactView]) {
    const nodes: ReactNode[] = [render()];
    let found = 0;
    for (const node of nodes) {
      if (!isValidElement<{ children?: ReactNode; className?: string; title?: string }>(node)) continue;
      nodes.push(...Children.toArray(node.props.children));
      if (!node.props.className?.startsWith('ag-quota-totals ')) continue;
      const [credits, usage] = Children.toArray(node.props.children);
      assert.ok(isValidElement<{title: string}>(credits));
      assert.equal(credits.props.title, 'common.shared.credits.availableAiCredits: 0');
      assert.ok(isValidElement<{ children: ReactNode; onClick: (e: {stopPropagation(): void}) => void }>(usage));
      let stopped = false;
      usage.props.onClick({ stopPropagation() { stopped = true; } });
      assert.ok(stopped);
      const button = usage.props.children;
      assert.ok(isValidElement<{ label: string; heading: string; children: ReactNode }>(button));
      assert.match(button.props.heading, /124$/);
      assert.match(button.props.label, /Gemini · 5h · 123/);
      assert.ok(isValidElement<{ children: ReactNode }>(button.props.children));
      assert.equal(Children.count(button.props.children.props.children), 2);
      found++;
    }
    assert.equal(found, 1);
  }
});
