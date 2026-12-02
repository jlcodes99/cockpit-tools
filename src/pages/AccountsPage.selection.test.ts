import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';
import type { Account } from '../types/account';
import type { useAccountsPageController } from './AccountsPage';

const accounts: Account[] = Array.from({ length: 22 }, (_, index) => ({
  id: String(index),
  email: `account-${index}@example.test`,
  created_at: index,
  last_used: index,
  token: { access_token: '', refresh_token: '', expires_in: 0, expiry_timestamp: 0, token_type: 'Bearer' },
}));

function renderOverview() {
  const exportedIds: string[][] = [];
  const wakeups: string[] = [];
  const recycleMoves: string[][] = [];
  const noop = () => {};
  const window = new EventTarget();
  const pagination = {};
  const reloadGroups = async () => {};
  const history = { records: [], refresh: noop };
  const filterAccountsByGroup = (items: Account[]) => items.filter((account) => account.id !== '21');
  const controllerModule = loadHookModule(new URL('./AccountsPage.tsx', import.meta.url), {
    './AccountsOverviewView': {},
    '../components/AccountLastUsed': {},
    '../components/AntigravityLaunchDialog': {},
    '../components/antigravity/AntigravityAccountProxyButton': {},
    '../components/antigravity/AntigravityProxyAccountDialog': {},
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
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key, i18n: { language: 'en' } }) },
    '../stores/useAccountStore': {
      useAccountStore: () => ({ accounts, currentAccountsByTarget: {}, fetchAccounts: noop, fetchCurrentAccount: noop }),
    },
    '../services/groupService': { getDisplayGroups: async () => [] },
    '../hooks/usePagination': pagination,
    '../hooks/usePlatformAccountGroups': {
      usePlatformAccountGroups: () => ({ activeGroupId: 'folder', groups: [], reloadGroups, filterAccountsByGroup }),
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
    '../hooks/useRememberMfaQuery': { useRememberMfaQuery: () => noop },
    '../hooks/useAccountFormLoad': { useAccountFormLoad: () => ({}) },
    '../hooks/useEscClose': { useEscClose: noop },
    '../hooks/useEnterConfirm': { useEnterConfirm: noop },
  }, { window, console: { ...console, info: noop } });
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
    unmount: controllerModule.unmount,
  };
}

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

test('Antigravity search matches a pasted email with surrounding whitespace', (t) => {
  const fixture = renderOverview();
  t.after(fixture.unmount);
  fixture.overview.setSearchQuery('  ACCOUNT-3@EXAMPLE.TEST   ');
  assert.deepEqual(Array.from(fixture.flush().filteredAccounts, (account) => account.id), ['3']);
  fixture.overview.setSearchQuery('   ');
  assert.equal(fixture.flush().filteredAccounts.length, 21);
});
