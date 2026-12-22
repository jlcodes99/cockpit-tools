import assert from 'node:assert/strict';
import test from 'node:test';
import { Children, isValidElement, type ReactNode } from 'react';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { deferred, loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';
import * as accountService from '../services/accountService';
import type { Account } from '../types/account';
import type { useAccountsPageController } from './AccountsPage';

const accounts: Account[] = Array.from({ length: 22 }, (_, index) => ({
  id: String(index),
  email: `account-${index}@example.test`,
  created_at: index,
  last_used: index,
  token: { oauth_client_key: 'antigravity_unified', access_token: '', refresh_token: '', expires_in: 0, expiry_timestamp: 0, token_type: 'Bearer' },
}));

function renderOverview(refreshQuota?: (id: string, target: string) => Promise<void>) {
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
  const window = new EventTarget();
  const pagination = {};
  const reloadGroups = async () => {};
  const history = { records: [], refresh: noop };
  const filterAccountsByGroup = (items: Account[]) => items.filter((account) => account.id !== '21');
  const controllerModule = loadHookModule(new URL('./AccountsPage.tsx', import.meta.url), {
    '../styles/CompactView.module.css': { default: {} },
    '../components/platform/AccountAppearance': { useModernAccounts: () => true, AccountCard: 'div' },
    './AccountsOverviewView': {},
    '../components/AccountLastUsed': {},
    '../components/antigravity/AntigravityCompactQuotas': {},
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
    '@tauri-apps/api/event': {
      listen: async (name: string, callback: typeof onRefresh) => {
        if (name === 'accounts:refresh') onRefresh = callback;
        return noop;
      },
    },
    '../utils/tauriEventListener': {
      subscribeTauriEvent: (name: string, callback: typeof receiveCallback) => {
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
    '../hooks/useAccountNoteMailPreview': { useAccountNoteMailPreview: () => ({}) },
    '../hooks/useRememberMfaQuery': { useRememberMfaQuery: () => noop },
    '../hooks/useAccountFormLoad': { useAccountFormLoad: () => ({}) },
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
  assert.equal(fixture.flush().message?.text, 'common.shared.refreshFailed HTTP 503');
  failed = 1;
  await fixture.flush().handleRefreshAll();
  assert.equal(fixture.flush().message?.text, 'common.codexUsage.refreshPartial HTTP 503');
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


test('the only OAuth flow uses agy and retries missing CLI setup', async (t) => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: new EventTarget() });
  t.after(() => { clearMocks(); Reflect.deleteProperty(globalThis, 'window'); });
  let attempts = 0;
  mockIPC((name, args) => {
    if (name === 'cancel_oauth_login') return;
    assert.equal(name, 'prepare_oauth_url');
    assert.equal((args as { mode?: string })?.mode, undefined);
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
  assert.equal(dialog.oauthAccountNoteForm.note, 'keep');
  await settlePromises();
  await fixture.flush().handleOAuthStart(null);
  assert.equal(loginArgs?.expectedEmail, original.email);
  assert.equal(loginArgs?.note, undefined);
  assert.equal(loginArgs?.accountPassword, undefined);
  assert.deepEqual(fixture.assigned, []);
});
