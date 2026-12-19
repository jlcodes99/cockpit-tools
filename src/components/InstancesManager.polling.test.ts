import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';
import type { InstancesManager } from './InstancesManager';
import type { InstanceProfile } from '../types/instance';

type ViewNode = {
  props?: {
    children?: unknown;
    'aria-label'?: string;
    onClick?: () => void;
    onOpenChange?: (open: boolean) => void;
  };
};

function nodes(value: unknown): ViewNode[] {
  if (Array.isArray(value)) return value.flatMap(nodes);
  if (!value || typeof value !== 'object') return [];
  const node = value as ViewNode;
  return [node, ...nodes(node.props?.children)];
}

function renderInstances(shown: boolean) {
  const document = Object.assign(new EventTarget(), { hidden: false, visibilityState: 'visible' });
  const callbacks = new Map<number, () => void>();
  let timerId = 0;
  let onWindowVisibility: ((event: { payload: boolean }) => void) | undefined;
  const visibility = loadHookModule(new URL('../utils/mainWindowContentVisibility.ts', import.meta.url), {
    '@tauri-apps/api/core': { isTauri: () => true },
    '@tauri-apps/api/window': { getCurrentWindow: () => ({
      label: 'main',
      isVisible: async () => shown,
      isMinimized: async () => false,
    }) },
    './tauriEventListener': {
      listenSafely: async (_event: string, callback: typeof onWindowVisibility) => {
        onWindowVisibility = callback;
        return () => { onWindowVisibility = undefined; };
      },
    },
    './windowsOperationError': { isWindowsRuntime: () => true },
  }, { document });

  const noop = () => {};
  const t = (key: string) => key;
  const harness = loadHookModule(new URL('./InstancesManager.tsx', import.meta.url), {
    './AccountOverviewToolbar': {},
    './ResponsiveDisclosure': {},
    './FileCorruptedModal': {},
    './ModalErrorMessage': { useModalErrorState: () => ({}) },
    './codex/CodexExperimentalModelEditor': {},
    './codex/CodexModelRoutingFields': {
      createCodexModelSourceResolver: () => noop,
      projectRoutingCatalog: (base: unknown) => base,
    },
    './codex/CodexSpeedSelect': {},
    './SingleSelectDropdown': {},
    './SingleSelectFilterDropdown': {},
    'react-i18next': { useTranslation: () => ({ t, i18n: { language: 'en' } }) },
    '../hooks/useDurableUiSetting': { useDurableUiSetting: () => undefined },
    '../hooks/useEscClose': { useEscClose: noop },
    '../hooks/useEnterConfirm': { useEnterConfirm: noop },
    '../utils/durableUiSettings': {},
    '../utils/mainWindowContentVisibility': visibility.exports,
    '../services/floatingCardService': {},
    '../services/codexInstanceService': {},
    '../services/codexProxyEngineService': {},
  }, {
    document,
    window: Object.assign(new EventTarget(), {
      setInterval: (callback: () => void, delay: number) => {
        assert.equal(delay, 10_000);
        const id = ++timerId;
        callbacks.set(id, callback);
        return id;
      },
      clearInterval: (id: number) => callbacks.delete(id),
    }),
  });

  const calls = { defaults: 0, instances: 0, periodic: 0, accounts: 0 };
  const instance: InstanceProfile = {
    id: 'one', name: 'Instance', createdAt: 0, running: false, userDataDir: '/example', extraArgs: '',
  };
  let refreshInstances = async () => [instance];
  let fetchAccounts = async () => {};
  const instanceStore = {
    instances: [instance],
    defaults: null,
    error: null,
    loading: false,
    fetchDefaults: async () => { calls.defaults++; },
    fetchInstances: async () => { calls.instances++; },
    refreshInstances: () => { calls.periodic++; return refreshInstances(); },
  };
  const props: Parameters<typeof InstancesManager>[0] = {
    instanceStore: instanceStore as Parameters<typeof InstancesManager>[0]['instanceStore'],
    accounts: [],
    fetchAccounts: () => { calls.accounts++; return fetchAccounts(); },
    getAccountSearchText: (account) => account.email,
    renderAccountQuotaPreview: () => null,
  };
  harness.render(() => harness.exports.InstancesManager(props));

  return {
    calls,
    get timerCount() { return callbacks.size; },
    get tick() { return callbacks.values().next().value; },
    get subscribed() { return Boolean(onWindowVisibility); },
    setVisibility(visible: boolean) { shown = visible; onWindowVisibility?.({ payload: visible }); },
    setPending(instances: typeof refreshInstances, accounts: typeof fetchAccounts) {
      refreshInstances = instances;
      fetchAccounts = accounts;
    },
    click(label: string) {
      const handler = nodes(harness.flush()).find((node) => node.props?.['aria-label'] === label)?.props?.onClick;
      assert.ok(handler);
      handler();
      harness.flush();
    },
    setAccountMenuOpen(open: boolean) {
      const handler = nodes(harness.flush()).find((node) => node.props?.onOpenChange)?.props?.onOpenChange;
      assert.ok(handler);
      handler(open);
      harness.flush();
    },
    unmount: harness.unmount,
  };
}

test('instance polling stops and restarts with Windows main-window visibility', async () => {
  const view = renderInstances(false);
  await settlePromises();
  assert.deepEqual(view.calls, { defaults: 1, instances: 1, periodic: 0, accounts: 1 });
  assert.equal(view.timerCount, 0);

  view.setVisibility(true);
  assert.equal(view.timerCount, 1);
  assert.equal(view.calls.periodic, 0);
  view.tick?.();
  await settlePromises();
  assert.equal(view.calls.periodic, 1);
  assert.equal(view.calls.accounts, 2);

  const oldTick = view.tick;
  view.setVisibility(false);
  assert.equal(view.timerCount, 0);
  oldTick?.();
  assert.equal(view.calls.periodic, 1);

  view.setVisibility(true);
  view.tick?.();
  assert.equal(view.calls.periodic, 2);
  assert.equal(view.calls.accounts, 3);
  view.unmount();
  await settlePromises();
  assert.equal(view.timerCount, 0);
  assert.equal(view.subscribed, false);
});

test('instance polling waits for both reads and leaves the account menu and editor undisturbed', async () => {
  const view = renderInstances(true);
  await settlePromises();
  const accounts = deferred<void>();
  view.setPending(async () => { throw new Error('instance read failed'); }, () => accounts.promise);
  view.tick?.();
  await settlePromises();

  view.setVisibility(false);
  view.setVisibility(true);
  view.tick?.();
  assert.equal(view.calls.periodic, 1);

  accounts.resolve();
  await settlePromises();
  view.setAccountMenuOpen(true);
  assert.equal(view.timerCount, 0);
  view.setAccountMenuOpen(false);
  await settlePromises();
  assert.equal(view.timerCount, 1);

  view.click('instances.actions.create');
  assert.equal(view.timerCount, 0);
  view.click('common.back');
  await settlePromises();
  view.tick?.();
  assert.equal(view.calls.periodic, 2);
  assert.equal(view.calls.accounts, 3);
  view.unmount();
});
