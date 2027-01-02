import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule } from '../../tests/helpers/reactHookHarness';
import { providerOverviewTabs } from '../components/platform/providerOverviewTabs';
import { getAccountsForDriver, getT3codePlatformSpec } from '../components/t3code/t3codePlatformRegistry';
import type { T3CodeProviderWorkspaceView } from '../types/t3code';

function signIn() {
  const first = deferred<unknown[]>();
  const login = deferred<string>();
  const calls: Array<{ command: string; params?: Record<string, unknown> }> = [];
  const { exports: m } = loadHookModule(new URL('./useCodebuddyCliLoginStore.ts', import.meta.url), {
    '@tauri-apps/api/core': {
      invoke(command: string, params?: Record<string, unknown>) {
        calls.push({ command, params });
        if (command === 'list_codebuddy_cli_logins') {
          return calls.length === 1 ? first.promise : Promise.resolve([{ id: 'signed-in' }]);
        }
        if (command === 'start_codebuddy_cli_login') return login.promise;
        if (command === 'cancel_codebuddy_cli_login') return Promise.resolve();
        throw new Error('Unexpected desktop or provider change');
      },
    },
  });
  return { first, login, calls, state: m.useCodebuddyCliLoginStore.getState };
}

test('CodeBuddy CLI is a distinct platform and T3 Code routes desktop and CLI identities independently', () => {
  assert.deepEqual(providerOverviewTabs('codebuddy_cli'), ['overview', 'sessions', 'instances']);
  assert.deepEqual(providerOverviewTabs('codebuddy_cn'), ['overview', 'sessions', 'instances']);
  assert.deepEqual(providerOverviewTabs('codebuddy'), ['overview', 'sessions', 'instances']);
  const workspace = { extraAccounts: { codebuddy_cn: [{ id: 'ide' }], workbuddy: [{ id: 'cli' }] } } as unknown as T3CodeProviderWorkspaceView;
  assert.equal(getT3codePlatformSpec('workbuddy').navPage, 'codebuddy-cli');
  assert.equal(getT3codePlatformSpec('workbuddy').platformId, 'codebuddy_cli');
  assert.equal(getT3codePlatformSpec('codebuddy_cn').navPage, 'codebuddy-cn');
  for (const [driver, account] of [['codebuddy_cn','ide'], ['workbuddy','cli']] as const) {
    assert.deepEqual(getAccountsForDriver(workspace, driver).map(x => x.id), [account]);
  }
});

test('CodeBuddy CLI only launches one sign-in and ignores a pre-login list that arrives late', async () => {
  const { first, login, state, calls } = signIn();
  const pendingList = state().load();
  assert.equal(state().load(), pendingList);
  const add = state().signIn();
  await state().signIn();
  assert.equal(calls.filter(c => c.command === 'start_codebuddy_cli_login').length, 1);
  assert.equal(calls[1].params?.accountId, null);
  login.resolve('signed-in');
  await add;
  first.resolve([]);
  await pendingList;
  assert.equal(state().accounts[0].id, 'signed-in');
  assert.equal(state().success, 'signed-in');
  assert(!state().pending);
});

test('cancelling sign-in targets that request and leaves the saved CLI row intact', async () => {
  const { login, state, calls, first } = signIn();
  const reading = state().load();
  first.resolve([{ id: 'first' }]);
  await reading;
  const reauthorize = state().signIn('first');
  assert.equal(calls[1].params?.accountId, 'first');
  await state().cancel();
  assert.equal(calls[2].params?.requestId, calls[1].params?.requestId);
  login.reject('CODEBUDDY_CLI_CANCELLED');
  await reauthorize;
  assert.equal(state().accounts[0].id, 'first');
  assert(!state().pending && !state().error && !state().success);
});

test('a mismatched CLI account never replaces a saved login or exposes a raw error', async () => {
  const { state, first, login } = signIn();
  const reading = state().load();
  first.resolve([{ id: 'first' }]);
  await reading;
  const reauthorize = state().signIn('first');
  login.reject('CODEBUDDY_CLI_MISMATCH');
  await reauthorize;
  assert.equal(state().error, 'common.shared.oauth.reauthorizationAccountMismatch');
  assert.equal(state().accounts[0].id, 'first');
  assert(!state().success);
});

test('editing labels preserves notes, recycle hides only confirmed accounts and a delayed read cannot restore them', async () => {
  const late = deferred<unknown[]>();
  let accounts = [{ id: 'a', notes: 'keep', tags: ['old'] }, { id: 'b', notes: 'other', tags: [] }];
  let delayNext = false;
  const { exports: m } = loadHookModule(new URL('./useCodebuddyCliLoginStore.ts', import.meta.url), {
    '@tauri-apps/api/core': { invoke: async (command: string, args: any) => {
      if (command === 'list_codebuddy_cli_logins') {
        if (delayNext) { delayNext = false; return late.promise; }
        return [...accounts];
      }
      if (command === 'update_codebuddy_cli_labels') {
        accounts = accounts.map(a => a.id === args.accountId ? { ...a, tags: args.tags, notes: args.notes } : a);
        return;
      }
      if (command === 'recycle_codebuddy_cli_accounts') {
        if (args.accountIds.includes('missing')) throw Error('CODEBUDDY_CLI_MISSING');
        accounts = accounts.filter(a => !args.accountIds.includes(a.id));
        return;
      }
      throw Error('unexpected command');
    } },
  });
  const state = m.useCodebuddyCliLoginStore.getState;
  await state().load();
  await state().updateAccountTags('a', ['new']);
  assert.equal(state().accounts[0].notes, 'keep');
  assert.equal(state().accounts[0].tags[0], 'new');
  await assert.rejects(state().recycle(['a', 'missing']));
  assert.equal(state().accounts.length, 2);
  const snapshot = [...accounts];
  delayNext = true;
  const prior = state().load();
  await state().recycle(['a']);
  late.resolve(snapshot);
  await prior;
  assert.equal(state().accounts.length, 1);
  assert.equal(state().accounts[0].id, 'b');
});
