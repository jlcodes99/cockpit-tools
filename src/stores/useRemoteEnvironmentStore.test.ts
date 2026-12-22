import assert from 'node:assert/strict';
import { test } from 'node:test';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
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
