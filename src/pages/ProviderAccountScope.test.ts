import assert from 'node:assert/strict';
import test from 'node:test';
import { isValidElement } from 'react';
import { loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';
import { compareCurrentAccountFirst } from '../utils/currentAccountSort';
import * as codebuddyPlanBadge from '../presentation/codebuddyPlanBadge';
import * as qoderRegion from '../utils/qoderRegion';

const t = (key: string) => key;
const noop = () => {};
const accounts = [
  { id: 'a', email: 'a@example.test', created_at: 2 },
  { id: 'b', email: 'b@example.test', created_at: 1 },
];

// Inspect props passed between real pages and their children. Isolate unrendered
// child modules and platform services from the desktop process.
function renderPage(name: string, imports: Record<string, unknown>) {
  const modules = new Proxy({
    '../utils/currentAccountSort': { compareCurrentAccountFirst },
    'react-i18next': { useTranslation: () => ({ t }) },
    ...imports,
  } as Record<string, unknown>, {
    has: (target, key) => (typeof key === 'string' && key.startsWith('.')) || Reflect.has(target, key),
    get: (target, key) => Reflect.get(target, key) ?? {},
  });
  const page = loadHookModule(new URL(`./${name}.tsx`, import.meta.url), modules, {
    window: new EventTarget(), document: new EventTarget(),
  });
  page.render(() => page.exports[name]({}));
  return page;
}

function findProps(tree: unknown, name: string, value?: string): Record<string, any> | undefined {
  if (Array.isArray(tree)) {
    for (const child of tree) {
      const found = findProps(child, name, value);
      if (found) return found;
    }
  } else if (isValidElement<Record<string, any>>(tree)) {
    if (name in tree.props && (value === undefined || tree.props[name] === value)) return tree.props;
    return findProps(tree.props.children, name, value);
  }
}

for (const platform of ['Codebuddy', 'Qoder']) {
  test(`${platform} instance picker keeps filtered accounts and current-first order within its region`, () => {
    const store = {
      accounts: platform === 'Qoder'
        ? [...accounts, { ...accounts[0], id: 'cn', auth_user_plan_raw: { login_source: 'qoder_cn' } }]
        : accounts,
      currentAccountId: 'b', fetchAccounts: async () => {},
    };
    let overview: string[] = [];
    const page = renderPage(`${platform}AccountsPage`, {
      '../stores/useCodebuddyAccountStore': { useCodebuddyAccountStore: () => store },
      '../stores/useQoderAccountStore': { useQoderAccountStore: () => store },
      '../stores/useQoderCnAccountStore': { useQoderCnAccountStore: () => ({}) },
      '../stores/useUiConfigStore': { useUiConfigStore: noop },
      '../presentation/codebuddyPlanBadge': codebuddyPlanBadge,
      '../utils/codebuddy-suite/quota-model': { getUsage: () => ({ isNormal: true }) },
      '../types/qoder': { getQoderPlanBadge: () => 'FREE' },
      '../utils/qoderRegion': qoderRegion,
      '../utils/privacy': { isPrivacyModeEnabledByDefault: () => false },
      '../utils/accountValidityFilter': { buildValidAccountsFilterOption: noop },
      '../utils/externalProviderImport': { consumeQueuedExternalProviderImportForPlatform: noop },
      '../utils/accountsOverviewFilterPersistence': {
        normalizeAccountsOverviewScope: t, readAccountsOverviewFilterPersistenceEnabled: () => false,
      },
      '../hooks/useAccountsOverviewFilterState': {
        useAccountsOverviewFilterState: (_scope: string, _name: string, initial: () => unknown) => [initial(), noop],
      },
      '../hooks/useProviderAccountsPage': {
        useProviderAccountsPage: () => ({
          t, searchQuery: '', currentAccountId: 'b', sortDirection: 'desc', selected: new Set(),
          tagFilter: [], getScopedSelectedCount: () => 0,
        }),
      },
      '../hooks/usePlatformAccountGroups': {
        usePlatformAccountGroups: () => ({
          activeGroupId: 'a-only',
          filterAccountsByGroup: (list: typeof accounts) => list.filter(item => item.id === 'a'),
        }),
      },
      '../hooks/usePagination': {
        usePagination: ({ items }: { items: typeof accounts }) => {
          overview = Array.from(items, item => item.id);
          return { pageItems: [] };
        },
        isEveryIdSelected: () => false, buildPaginatedGroups: () => [], buildPaginationPageSizeStorageKey: t,
      },
      '../hooks/usePlatformRuntimeSupport': { usePlatformRuntimeSupport: () => false },
      '../hooks/useDurableUiSetting': { useDurableUiSetting: () => null, useDurableUiBooleanSetting: () => [true, noop] },
      '../hooks/useEscClose': { useEscClose: noop },
      '../hooks/useEnterConfirm': { useEnterConfirm: noop },
      '../hooks/useExportJsonModal': { useExportJsonModal: () => ({}) },
      '../hooks/useDropdownPanelPlacement': { useDropdownPanelPlacement: () => ({}) },
      '../hooks/useModalFocusTrap': { useModalFocusTrap: noop },
      '../components/ModalErrorMessage': { useModalErrorState: () => ({}) },
    });
    assert.deepEqual(overview, ['a']);
    findProps(page.flush(), 'onTabChange')!.onTabChange('instances');
    const picker = findProps(page.flush(), 'accountsForSelect')!;
    assert.deepEqual(Array.from(picker.accountsForSelect as typeof accounts, item => item.id), ['b', 'a']);
    assert.equal(store.accounts[0].id, 'a');
    page.unmount();
  });
}

async function probeTargets(props: Record<string, unknown>) {
  const ids: string[] = [];
  const modal = loadHookModule(new URL('../components/workbuddy/WorkbuddyModelProbeModal.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t }) },
    '../../hooks/useStaticCountdownNow': { useStaticCountdownNow: () => Date.now() },
    '../../hooks/useModalFocusTrap': { useModalFocusTrap: noop },
    '../../hooks/useEscClose': { useEscCloseTopmost: noop },
    '../../types/workbuddy': { getWorkbuddyAccountDisplayEmail: (item: { email: string }) => item.email },
    '../../presentation/codebuddyPlanBadge': codebuddyPlanBadge,
    '../DiagnosticDialog': {},
    '../../utils/workbuddyProbeStatus': {},
    '../../services/workbuddyService': {
      fetchCodebuddyCnCloudModels: async () => [{ id: 'mock' }],
      probeCodebuddyCnModel: async (id: string) => { ids.push(id); return { status: 'unknown' }; },
    },
  }, { localStorage: { getItem: () => '["mock"]' } });
  modal.render(() => modal.exports.WorkbuddyModelProbeModal(props));
  await settlePromises();
  const run = findProps(modal.flush(), 'className', 'btn btn-primary')!;
  assert.equal(run.disabled, false);
  run.onClick();
  await settlePromises();
  modal.unmount();
  return ids;
}

test('CodeBuddy CN probe locks card actions and respects selected, current and all scopes in the toolbar', async () => {
  const selected = new Set(['a']);
  const page = renderPage('CodebuddyCnAccountsPage', {
    '../stores/useCodebuddyCnAccountStore': { useCodebuddyCnAccountStore: () => ({ accounts, currentAccountId: 'a' }) },
    '../hooks/useProviderAccountsPage': { useProviderAccountsPage: () => ({ t, selected }) },
    '../hooks/useWorkbuddyProbeAutoRecheck': { useWorkbuddyProbeAutoRecheck: noop },
    '../services/jetbrainsService': { jetbrainsListTargets: async () => [] },
    '../utils/workbuddyProbeStatus': { subscribeWorkbuddyProbeStatus: noop },
  });
  const overview = findProps(page.flush(), 'platformConfig')!;
  overview.platformConfig.renderCardActionExtra(accounts[1]).props.onClick();
  const single = findProps(page.flush(), 'lockedAccountId')!;
  assert.deepEqual(await probeTargets(single), ['b']);
  single.onClose();
  assert.equal(findProps(page.flush(), 'lockedAccountId'), undefined);
  selected.clear();
  selected.add('b');
  overview.platformConfig.onBatchProbe();
  const batch = findProps(page.flush(), 'lockedAccountId')!;
  assert.deepEqual(await probeTargets(batch), ['b']);
  assert.deepEqual(await probeTargets({ ...batch, initialScope: 'current' }), ['a']);
  assert.deepEqual(await probeTargets({ ...batch, initialScope: 'all' }), ['a', 'b']);
  assert.deepEqual(await probeTargets({ ...batch, selectedAccountIds: [] }), ['a', 'b']);
  page.unmount();
});
