import assert from 'node:assert/strict';
import { test } from 'node:test';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { deferred } from '../../tests/helpers/reactHookHarness';
import {
  isPageSupportedInRemoteEnvironment,
  isPlatformSupportedInRemoteEnvironment,
  LOCAL_ENVIRONMENT_ID,
  resolveRemoteAgentFromPage,
  useRemoteEnvironmentStore,
} from './useRemoteEnvironmentStore';
import type { RemoteEnvironment } from '../types/remoteEnvironment';

function makeEnv(id = 'env-1', name = 'GPU Box'): RemoteEnvironment {
  return {
    id,
    name,
    connection: {
      mode: 'ssh_config_host',
      host_alias: 'gpu-box',
      config_file: null,
    },
    agent_paths: {
      codex_home: '~/.codex',
      claude_home: '~/.claude',
      antigravity_home: '~/.gemini',
    },
    agent_states: {},
    bound_accounts: {},
    created_at: 1000,
    updated_at: 1000,
  };
}

test('remote environment platform and page helpers match supported agents', () => {
  assert.equal(isPlatformSupportedInRemoteEnvironment('codex'), true);
  assert.equal(isPlatformSupportedInRemoteEnvironment('claude_manager'), true);
  assert.equal(isPlatformSupportedInRemoteEnvironment('antigravity'), true);
  assert.equal(isPlatformSupportedInRemoteEnvironment('cursor'), false);

  assert.equal(isPageSupportedInRemoteEnvironment('codex'), true);
  assert.equal(isPageSupportedInRemoteEnvironment('claude'), true);
  assert.equal(isPageSupportedInRemoteEnvironment('overview'), true);
  assert.equal(isPageSupportedInRemoteEnvironment('cursor'), false);

  assert.equal(resolveRemoteAgentFromPage('codex'), 'codex');
  assert.equal(resolveRemoteAgentFromPage('claude'), 'claude');
  assert.equal(resolveRemoteAgentFromPage('claude-cli'), 'claude');
  assert.equal(resolveRemoteAgentFromPage('overview'), 'antigravity');
  assert.equal(resolveRemoteAgentFromPage('settings'), null);
});

test('remote environment store manages environments, switching, probing, and bindings', async (context) => {
  let environments: RemoteEnvironment[] = [makeEnv()];

  Object.defineProperty(globalThis, 'window', { configurable: true, value: globalThis });
  context.after(() => {
    clearMocks();
    Reflect.deleteProperty(globalThis, 'window');
    useRemoteEnvironmentStore.setState({
      activeEnvironmentId: LOCAL_ENVIRONMENT_ID,
      environments: [],
      loaded: false,
      loading: false,
      error: null,
    });
  });

  mockIPC((command, args) => {
    const payload = (args ?? {}) as Record<string, unknown>;
    if (command === 'list_remote_environments') {
      return environments;
    }
    if (command === 'switch_remote_agent_account') {
      const envId = String(payload.envId);
      const agent = String(payload.agent) as 'codex' | 'claude' | 'antigravity';
      const accountId = String(payload.accountId);
      const state = {
        active_account_id: accountId,
        observed_email: 'alice@example.com',
        observed_label: 'alice@example.com',
        unmanaged_detected: false,
        installed: true,
        last_switched_at: 2000,
        last_probed_at: 2000,
        last_error: null,
      };
      return {
        environment_id: envId,
        environment_name: 'GPU Box',
        agent,
        account_id: accountId,
        account_label: 'alice@example.com',
        state,
        message: 'Switched',
      };
    }
    if (command === 'set_remote_account_binding') {
      const envId = String(payload.envId);
      const agent = String(payload.agent) as 'codex' | 'claude' | 'antigravity';
      const accountId = String(payload.accountId);
      const bound = Boolean(payload.bound);
      environments = environments.map((env) =>
        env.id === envId
          ? {
              ...env,
              bound_accounts: {
                ...env.bound_accounts,
                [agent]: bound ? [accountId] : [],
              },
            }
          : env,
      );
      return environments;
    }
    if (command === 'delete_remote_environment') {
      const envId = String(payload.envId);
      environments = environments.filter((env) => env.id !== envId);
      return environments;
    }
    throw new Error(`Unexpected IPC command: ${command}`);
  });

  const store = useRemoteEnvironmentStore.getState();
  await store.fetchEnvironments();
  assert.equal(useRemoteEnvironmentStore.getState().environments.length, 1);

  store.setActiveEnvironmentId('env-1');
  assert.equal(useRemoteEnvironmentStore.getState().activeEnvironmentId, 'env-1');

  await store.switchAgentAccount('env-1', 'codex', 'acc-42');
  assert.equal(
    useRemoteEnvironmentStore.getState().environments[0]?.agent_states.codex?.active_account_id,
    'acc-42',
  );

  await store.setAccountBinding('env-1', 'codex', 'acc-42', true);
  assert.deepEqual(
    useRemoteEnvironmentStore.getState().environments[0]?.bound_accounts.codex,
    ['acc-42'],
  );

  // Deleting active environment falls back to local.
  await store.deleteEnvironment('env-1');
  assert.equal(useRemoteEnvironmentStore.getState().activeEnvironmentId, LOCAL_ENVIRONMENT_ID);
  assert.equal(useRemoteEnvironmentStore.getState().environments.length, 0);
});

test('a pending environment list cannot undo a saved selection or restore a deleted server', async (t) => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: globalThis });
  const store = useRemoteEnvironmentStore.getState();
  t.after(() => {
    clearMocks();
    Reflect.deleteProperty(globalThis, 'window');
    useRemoteEnvironmentStore.setState(useRemoteEnvironmentStore.getInitialState(), true);
  });
  const env = makeEnv('new');
  let resolveList!: (value: RemoteEnvironment[]) => void;
  mockIPC(command => {
    if (command === 'list_remote_environments') {
      return new Promise<RemoteEnvironment[]>(resolve => { resolveList = resolve; });
    }
    if (command === 'upsert_remote_environment') return [env];
    if (command === 'delete_remote_environment') return [];
    throw new Error(command);
  });
  const first = store.fetchEnvironments();
  await store.upsertEnvironment(env);
  store.setActiveEnvironmentId(env.id);
  resolveList([]);
  assert.deepEqual(await first, [env]);
  assert.equal(useRemoteEnvironmentStore.getState().activeEnvironmentId, env.id);
  assert.equal(useRemoteEnvironmentStore.getState().loading, false);
  const pending = store.fetchEnvironments();
  await store.deleteEnvironment(env.id);
  resolveList([env]);
  await pending;
  assert.deepEqual(useRemoteEnvironmentStore.getState().environments, []);
  assert.equal(useRemoteEnvironmentStore.getState().activeEnvironmentId, LOCAL_ENVIRONMENT_ID);
});

test('SSH probes are single-flight per target and cannot overwrite a changed host or later switch', async (t) => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: globalThis });
  t.after(() => {
    clearMocks();
    Reflect.deleteProperty(globalThis, 'window');
    useRemoteEnvironmentStore.setState(useRemoteEnvironmentStore.getInitialState(), true);
  });
  const first = makeEnv();
  const second = makeEnv();
  second.connection = { mode: 'ssh_config_host', host_alias: 'other' };
  const replies: Array<(result: unknown) => void> = [];
  const reply = (id: string) => ({
    environment_id: first.id, agent: 'codex',
    state: { active_account_id: id, installed: true, unmanaged_detected: false },
  });
  mockIPC(command => {
    if (command === 'probe_remote_agent') return new Promise(resolve => replies.push(resolve));
    if (command === 'upsert_remote_environment') return [second];
    if (command === 'switch_remote_agent_account') return reply('chosen');
    throw new Error(command);
  });
  const store = useRemoteEnvironmentStore;
  store.setState({ environments: [first] });
  const probe = () => store.getState().probeAgent(first.id, 'codex');
  const old = probe();
  assert.equal(probe(), old);
  await store.getState().upsertEnvironment(second);
  const current = probe();
  assert.equal(replies.length, 2);
  replies[0](reply('old-host'));
  await old;
  assert.equal(store.getState().environments[0].agent_states.codex, undefined);
  assert.equal(store.getState().probingKeys['env-1:codex'], true);
  await store.getState().switchAgentAccount(first.id, 'codex', 'chosen');
  replies[1](reply('before-switch'));
  await current;
  assert.equal(store.getState().environments[0].agent_states.codex?.active_account_id, 'chosen');
  assert.equal(store.getState().probingKeys['env-1:codex'], false);
});

test('a committed remote action can report a storage warning without patching a replacement host', async (t) => {
  const store = useRemoteEnvironmentStore;
  Object.defineProperty(globalThis, 'window', { configurable: true, value: globalThis });
  t.after(() => {
    clearMocks();
    Reflect.deleteProperty(globalThis, 'window');
    store.setState(store.getInitialState(), true);
  });
  const env = makeEnv();
  const edited = makeEnv();
  edited.agent_paths.codex_home = '~/another-profile';
  const action = deferred<unknown>();
  const completed = {
    environment_id: env.id, agent: 'codex', account_id: 'confirmed', account_label: 'Example',
    state: { active_account_id: 'confirmed', installed: true, unmanaged_detected: false },
    status_save_error: 'file busy',
  };
  mockIPC(command => {
    if (command === 'switch_remote_agent_account') return completed;
    if (command === 'import_remote_agent_account') return action.promise;
    throw Error(command);
  });
  store.setState({ environments: [env] });
  const result = await store.getState().switchAgentAccount(env.id, 'codex', 'confirmed');
  assert.equal(result.account_id, 'confirmed');
  assert.equal(store.getState().environments[0].agent_states.codex?.status_save_error, 'file busy');
  const importing = store.getState().importRemoteAccount(env.id, 'codex');
  store.setState({ environments: [edited] });
  action.resolve(completed);
  assert.equal((await importing).account_id, 'confirmed');
  assert.equal(store.getState().environments[0].agent_states.codex, undefined);
  assert.equal(store.getState().importingKeys['env-1:codex'], false);
});

test('a list reload with unchanged values keeps the in-flight SSH probe usable', async (t) => {
  const store = useRemoteEnvironmentStore;
  Object.defineProperty(globalThis, 'window', { configurable: true, value: globalThis });
  t.after(() => {
    clearMocks();
    Reflect.deleteProperty(globalThis, 'window');
    store.setState(store.getInitialState(), true);
  });
  const env = makeEnv();
  const state = { installed: true, unmanaged_detected: false, last_probed_at: 1 };
  env.agent_states.codex = state;
  const read = deferred<unknown>();
  mockIPC(command => {
    if (command === 'list_remote_environments') return structuredClone([env]);
    if (command === 'probe_remote_agent') return read.promise;
    throw Error(command);
  });
  store.setState({ environments: [env] });
  const checking = store.getState().probeAgent(env.id, 'codex');
  await store.getState().fetchEnvironments();
  read.resolve({ environment_id: env.id, agent: 'codex', state: { ...state, last_probed_at: 2 } });
  await checking;
  assert.equal(store.getState().environments[0].agent_states.codex?.last_probed_at, 2);
});
