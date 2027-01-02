import assert from 'node:assert/strict';
import test from 'node:test';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { createStore } from 'zustand/vanilla';
import * as groupService from '../src/services/codexAccountGroupService';
import { refreshPlatformId, type AutoRefreshSchedulerTask } from '../src/utils/autoRefreshScheduler';
import { loadHookModule, settlePromises } from './helpers/reactHookHarness';

test('Codex automatic jobs respect disabled groups and dispatch each eligible member at one interval', async (t) => {
  let groups = [
    { id: 'fast', name: 'Fast', quotaAutoRefreshMinutes: 5, accountIds: ['paused', 'both', 'fast', 'free'] },
    { id: 'slow', name: 'Slow', quotaAutoRefreshMinutes: 15, accountIds: ['both'] },
    { id: 'off', name: 'Off', quotaAutoRefreshMinutes: -1, accountIds: ['paused', 'paused-key'] },
    { id: 'default', name: 'Default', quotaAutoRefreshMinutes: null, accountIds: ['both', 'paused'] },
  ];
  const accounts = ['paused', 'both', 'fast', 'regular', 'free'].map(id => ({
    id, plan_type: id === 'free' ? 'free' : 'plus', tokens: { access_token: 'fixture', refresh_token: 'fixture' },
  }));
  const keys = ['paused-key', 'regular-key', 'custom-key'].map(id => ({
    id, auth_mode: 'apikey', api_provider_id: 'deepseek', openai_api_key: 'mock',
  }));
  groups[0].accountIds.push('custom-key');
  const balances: string[][] = [];
  const listeners = new Map<string, () => Promise<void>>();
  const codex = createStore(() => ({
    accounts: [...accounts, ...keys],
    currentAccount: null as (typeof accounts)[number] | null,
    fetchAccounts: async () => {},
    fetchCurrentAccount: async () => { codex.setState({ currentAccount: accounts[0] }); },
  }));
  const window = Object.assign(new EventTarget(), { setTimeout: () => 1, clearTimeout() {}, crypto: globalThis.crypto });
  const previous = Object.getOwnPropertyDescriptor(globalThis, 'window');
  Object.defineProperty(globalThis, 'window', { configurable: true, value: window });
  let unmount: (() => void) | undefined;
  t.after(() => {
    unmount?.();
    clearMocks();
    if (previous) Object.defineProperty(globalThis, 'window', previous);
    else Reflect.deleteProperty(globalThis, 'window');
  });

  const batches: unknown[] = [];
  let intervalMinutes = 0;
  let platformMinutes = 30;
  let currentRefreshes = 0;
  let revision = 1;
  const scheduled: Array<[string,unknown]> = [];
  const simulated = new Set(['workbuddy','cursor']);
  mockIPC((command, args) => {
    if (command === 'get_general_config') return {
      workbuddy_auto_refresh_minutes: 10, cursor_auto_refresh_minutes: 10,
      codex_auto_refresh_minutes: platformMinutes, codex_auto_refresh_plan_types: ['plus'], gemini_desktop_auto_refresh_minutes: -1,
    };
    if (['refresh_all_workbuddy_tokens', 'refresh_all_cursor_tokens'].includes(command)) {
      scheduled.push([command, args]);
      return 0;
    }
    if (command === 'load_account_group_snapshot') return { data: JSON.stringify(groups), revision };
    if (command === 'save_codex_account_groups') {
      groups = JSON.parse((args as { data: string }).data);
      return ++revision;
    }
    if (command === 'refresh_current_codex_quota') {
      currentRefreshes++;
      return;
    }
    if (command === 'refresh_codex_quotas_batch') {
      batches.push([intervalMinutes, structuredClone(args)]);
      return 1;
    }
    assert.fail(`Unexpected command: ${command}`);
  }, { shouldMockEvents: true });

  const stores: Record<string, unknown> = {};
  for (const provider of ['Codex', 'Claude', 'GitHubCopilot', 'Windsurf', 'Kiro', 'Cursor', 'Grok', 'Codebuddy',
    'CodebuddyCn', 'Workbuddy', 'WorkbuddyAi', 'MinimaxCode', 'Qoder', 'QoderCn', 'Zcode', 'T3code', 'Trae', 'Zed']) {
    const name = `use${provider}AccountStore`;
    const store = provider === 'Codex' ? codex : createStore(() => ({ accounts: [], fetchAccounts: async () => {}, fetchCurrentAccountId: async () => 'a' }));
    const useStore = Object.assign((select: (value: unknown) => unknown) => select(store.getState()), store);
    stores[`../stores/${name}`] = { [name]: useStore };
  }
  let tasks: AutoRefreshSchedulerTask[] = [];
  const hook = loadHookModule(new URL('../src/hooks/useAutoRefresh.ts', import.meta.url), {
    ...stores,
    '../services/codexAccountGroupService': groupService,
    '../stores/useAccountStore': {},
    '../stores/useGeminiAccountStore': {},
    '../stores/usePlatformLayoutStore': { isPlatformDisabled: () => false },
    '../utils/autoRefreshScheduler': {
      refreshPlatformId,
      createAutoRefreshScheduler(initial: AutoRefreshSchedulerTask[]) {
        tasks = initial;
        return { start() {}, stop() {}, replaceTasks(next: AutoRefreshSchedulerTask[]) { tasks = next; } };
      },
    },
    '../utils/durableUiSettings': { hydrateDurableUiSettings: async () => {} },
    '../utils/currentAccountRefresh': { loadCurrentAccountRefreshMinutesMap: () => ({ codex: 1, cursor: 1, workbuddy: 1 }) },
    '../services/traeService': { getTraeCurrentAccounts: async () => ({}) },
    '../services/antigravityWakeupStateService': {
      loadAntigravityWakeupState: async () => ({}), hasActiveWakeupQuotaReset: () => false,
    },
    '../utils/tauriEventListener': {
      listenSafely: async () => () => {},
      subscribeTauriEvent(event: string, handler: () => Promise<void>) {
        listeners.set(event, handler);
        return () => listeners.delete(event);
      },
    },
    '../services/codexApiKeyUsageRefreshService': {
      refreshCodexApiKeyUsageForAccounts: async (rows: { id: string }[]) => {
        const called = rows.filter(row => row.id.endsWith('-key')).map(row => row.id);
        if (called.length) balances.push([...called]);
      },
    },
  }, { window, document: new EventTarget(), performance });
  unmount = hook.unmount;
  hook.render(hook.exports.useAutoRefresh);
  const reload = async (minutes: number) => {
    platformMinutes = minutes;
    window.dispatchEvent(new Event('config-updated'));
    await settlePromises();
  };

  const runBatches = async (expected: [number, string][]) => {
    batches.length = 0;
    const full = tasks.filter(task => task.key.startsWith('full:codex')).sort((a, b) => a.intervalMs - b.intervalMs);
    for (const task of full) {
      intervalMinutes = task.intervalMs / 60_000;
      if (!task.shouldSkip?.()) await task.run();
    }
    assert.deepEqual(batches, expected.map(([minutes, id]) => [minutes, {
      accountIds: [id], background: true, respectGroupQuotaRefresh: true,
    }]));
  };
  await reload(30);
  for (const key of simulated) {
    await tasks.find(task => task.key === 'current:' + key)!.run();
    await tasks.find(task => task.key === 'full:' + key)!.run();
    const command = 'refresh_all_' + key + '_tokens';
    assert.deepEqual(structuredClone(scheduled.splice(0)), [
      [command, { automatic: true, accountId: 'a' }],
      [command, { automatic: true, accountId: null }],
    ]);
  }
  // The first tick discovers the current account. Its old fallback timer must not refresh it.
  const startup = tasks.find(task => task.key === 'current:codex');
  assert.ok(startup);
  await startup.run();
  await settlePromises();
  assert.equal(currentRefreshes, 0);
  await runBatches([[5, 'fast'], [15, 'both'], [30, 'regular']]);
  assert.ok(!tasks.some(task => task.key === 'current:codex'));

  assert.deepEqual(balances, [['custom-key'], ['regular-key']]);

  // CLI/MCP updates the database even if no page is polling for changes.
  const originalGroups = structuredClone(groups);
  groups[0].accountIds = groups[0].accountIds.filter(id => id !== 'fast');
  groups[1].accountIds.push('fast');
  revision++;
  const changed = listeners.get('codex:account-groups-changed');
  assert.ok(changed);
  await changed();
  await settlePromises();
  const custom = await groupService.getCodexCustomQuotaRefreshAccountIdsByMinutes();
  assert.deepEqual(custom.get(15), ['both', 'fast']);
  assert.ok(!custom.get(5)?.includes('fast'));
  groups = originalGroups;
  revision++;
  await changed();
  await settlePromises();

  // Changing membership alone should reschedule the current account and retire the old batch.
  await groupService.setCodexGroupAccounts('off', ['fast', 'paused-key']);
  await settlePromises();
  const current = tasks.find(task => task.key === 'current:codex');
  assert.ok(current);
  assert.equal(current.intervalMs, 5 * 60_000);
  await current.run();
  assert.equal(currentRefreshes, 1);
  await runBatches([[15, 'both'], [30, 'regular']]);

  await reload(-1);
  assert.ok(!tasks.some(task => task.key === 'current:codex'));
  await runBatches([[5, 'paused'], [15, 'both']]);

  // Unlike an OAuth account, the current New API account needs the batch path.
  Object.assign(accounts[0], { auth_mode: 'apikey', api_provider_id: 'new_api' });
  await reload(30);
  await runBatches([[5, 'paused'], [15, 'both'], [30, 'regular']]);
});
