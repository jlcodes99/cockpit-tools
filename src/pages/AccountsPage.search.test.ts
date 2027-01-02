import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';
import * as filters from '../utils/accountsOverviewFilterPersistence';
import type { Account } from '../types/account';
import type { useAccountsPageController } from './AccountsPage';

const accounts: Account[] = Array.from({ length: 5 }, (_, index) => ({
  id: String(index),
  email: `account-${index}@example.test`,
  created_at: index,
  last_used: index,
  token: { access_token: '', refresh_token: '', expires_in: 0, expiry_timestamp: 0, token_type: 'Bearer' },
}));

function renderOverview(rememberFilters = true) {
  const noop = () => {};
  const window = new EventTarget();
  const pagination = {};
  const reloadGroups = async () => {};
  const history = { records: [], refresh: noop };
  const filterAccountsByGroup = (items: Account[]) => items.filter((account) => account.id !== '4');
  const controllerModule = loadHookModule(new URL('./AccountsPage.tsx', import.meta.url), {
    '../hooks/useAntigravityAccountWindows': { useAntigravityAccountWindows: () => undefined },
    '../components/platform/AccountAppearance': { useModernAccounts: () => true, AccountCard: 'div' },
    './AccountsOverviewView': {},
    '../components/AccountLastUsed': {},
    '../components/antigravity/AntigravityCompactQuotas': {},
    '../components/antigravity/CompactGroupColorPicker': {},
    '../components/AntigravityLaunchDialog': {},
    '../components/codex/CodexPlatformLaunch': {},
    '../components/antigravity/AntigravityAccountProxyButton': {},
    '../components/antigravity/AntigravityProxyAccountDialog': {},
    '@tauri-apps/api/core': { invoke: async () => [] },
    '@tauri-apps/api/event': { listen: async () => noop },
    '../utils/tauriEventListener': { subscribeTauriEvent: () => noop },
    '../hooks/useRemotePlatformContext': {
      useRemotePlatformContext: () => ({ isRemote: false, getUsageBadges: () => [] }),
    },
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key, i18n: { language: 'en' } }) },
    '../stores/useAccountStore': {
      useAccountStore: () => ({ accounts, currentAccountsByTarget: {}, fetchAccounts: async () => {}, fetchCurrentAccount: noop }),
    },
    '../stores/useAntigravityProxyStore': { useAntigravityProxyStore: { getState: () => ({ reload: noop }) } },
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
    '../utils/accountsOverviewFilterPersistence': {
      ...filters, readAccountsOverviewFilterPersistenceEnabled: () => rememberFilters,
    },
    '../hooks/useAccountsOverviewLayout': {
      useAccountsOverviewLayout: (): unknown => controllerModule.hooks.useState('grid'),
    },
    '../hooks/useAntigravityRuntimeTarget': { useAntigravityRuntimeTarget: () => 'ide' },
    '../hooks/useLocalHistory': { useLocalHistory: () => history },
    '../hooks/useAntigravityRecycleJob': { useAntigravityRecycleJob: () => ({}) },
    '../hooks/useExportJsonModal': { useExportJsonModal: () => ({}) },
    '../components/ModalErrorMessage': { useModalErrorState: () => ({ set: noop }) },
    '../hooks/useMfaCountdown': { useMfaCountdown: noop },
    '../hooks/useStaticCountdownNow': { useStaticCountdownNow: () => Date.now() },
    '../hooks/useRememberMfaQuery': { useRememberMfaQuery: () => noop },
    '../hooks/useAccountFormLoad': { useAccountFormLoad: () => ({}) },
    '../hooks/useAccountNoteMailPreview': { useAccountNoteMailPreview: () => ({}) },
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
    refreshConfig: () => window.dispatchEvent(new Event('config-updated')),
    flush: (): typeof overview => controllerModule.flush(),
    unmount: controllerModule.unmount,
  };
}

test('Antigravity keeps the active layout across config refreshes regardless of filter memory', (t) => {
  for (const remember of [true, false]) {
    const fixture = renderOverview(remember);
    t.after(fixture.unmount);
    for (const mode of ['list', 'compact'] as const) {
      fixture.overview.handleViewModeChange(mode);
      fixture.refreshConfig();
      assert.equal(fixture.flush().viewMode, mode);
    }
  }
});

test('Antigravity search matches a pasted email with surrounding whitespace', (t) => {
  const fixture = renderOverview();
  t.after(fixture.unmount);
  fixture.overview.setSearchQuery('  ACCOUNT-3@EXAMPLE.TEST   ');
  assert.deepEqual(Array.from(fixture.flush().filteredAccounts, (account) => account.id), ['3']);
  fixture.overview.setSearchQuery('   ');
  assert.equal(fixture.flush().filteredAccounts.length, 4);
});
