import assert from 'node:assert/strict';
import { test } from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';
import type { CodebuddyCliLogin } from '../stores/useCodebuddyCliLoginStore';
import type { WorkbuddyCliCredits } from '../types/codexLocalAccess';

function account(id: string, credits: Partial<WorkbuddyCliCredits> = {}): CodebuddyCliLogin {
  return { id, name: id, needsLogin: false, credits: {
    remaining: null, error: null, refreshing: false, updatedAt: null, expiring24h: null, nextExpiryAt: null, stale: false, ...credits,
  } };
}

function setup(minutes: number) {
  const accounts = [account('a'), account('b'), account('c'), account('d'), account('e'),
    account('zero', { remaining: 0 }), account('expired', { error: 'auth_required' }),
    account('busy', { refreshing: true }), { ...account('logged-out'), needsLogin: true }];
  const calls: string[] = [];
  const tasks = accounts.map(() => deferred<void>());
  const state = { accounts, load: async () => {} };
  const refresh = (id: string) => { calls.push(id); return tasks[calls.length - 1].promise; };
  const lookup = () => undefined;
  const view = loadHookModule(new URL('./useCodebuddyCliAccounts.ts', import.meta.url), {
    '@tauri-apps/api/core': { invoke: async (cmd: string) => {
      assert.equal(cmd, 'get_general_config');
      return { codebuddy_cli_auto_refresh_minutes: minutes };
    } },
    '../stores/useCodebuddyCliLoginStore': {
      cliMemberId: (id: string) => 'workbuddy-oauth:' + id,
      useCodebuddyCliLoginStore: Object.assign((selector: (input: typeof state) => unknown) => selector(state), { getState: () => state }),
    },
    './useWorkbuddyCliCredits': { useWorkbuddyCliCredits: () => ({ lookup, refresh }) },
    '../presentation/codebuddyCli': { cliLoginView: (row: CodebuddyCliLogin) => row },
  }, { AbortController });
  return { view, tasks, calls, accounts };
}

test('the independent overview paints immediately and fills only missing CLI balances in bounded pairs', async () => {
  const { view, calls, tasks, accounts } = setup(10);
  const current = view.render(() => view.exports.useCodebuddyCliOverview());
  assert.equal(current.accounts.length, accounts.length);
  view.replayEffects();
  await settlePromises();
  assert.deepEqual(calls, ['workbuddy-oauth:a', 'workbuddy-oauth:b']);
  assert.equal(view.flush().batch, true);
  tasks[1].resolve();
  await settlePromises();
  assert.equal(calls[2], 'workbuddy-oauth:c');
  for (const task of tasks) task.resolve();
  await settlePromises();
  assert.equal(calls.length, 5);
  assert.equal(view.flush().batch, false);
  view.unmount();
});

test('leaving the CLI overview stops dispatching outstanding first-view checks', async () => {
  const { view, tasks, calls } = setup(5);
  view.render(() => view.exports.useCodebuddyCliOverview());
  await settlePromises();
  view.unmount();
  tasks.forEach(task => task.resolve());
  await settlePromises();
  assert.equal(calls.length, 2);
});

test('the dashboard and manual mode do not start a billing query, with explicit refresh still available', async () => {
  const observer = setup(5);
  observer.view.render(() => observer.view.exports.useCodebuddyCliAccounts());
  await settlePromises();
  assert.equal(observer.calls.length, 0);
  observer.view.unmount();
  const { view, tasks, calls, accounts } = setup(0);
  view.render(() => view.exports.useCodebuddyCliOverview());
  await settlePromises();
  assert.equal(calls.length, 0);
  const op = view.flush().refreshMany([accounts[5]]);
  assert.deepEqual(calls, ['workbuddy-oauth:zero']);
  tasks[0].resolve();
  await op;
  view.unmount();
});
