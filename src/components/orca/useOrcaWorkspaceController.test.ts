import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';

async function setup(orcaRunning: boolean) {
  const workspace = { orcaRunning, bindings: [], codexAccounts: [] };
  const startup = deferred<typeof workspace>();
  const calls: boolean[][] = [];
  const state = { accounts: [], fetchAccounts: async () => {} };
  const store = Object.assign((select: (data: typeof state) => unknown) => select(state), {
    getState: () => state,
  });
  const hook = loadHookModule(
    new URL('./useOrcaWorkspaceController.ts', import.meta.url),
    {
      '@tauri-apps/api/event': { listen: async () => () => {} },
      '@tauri-apps/plugin-clipboard-manager': {},
      'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
      '../../hooks/useDurableUiSetting': { useDurableUiBooleanSetting: () => [false, () => {}] },
      '../../services/orcaService': {
        getOrcaWorkspace: async () => workspace,
        getOrcaApiServiceQuota: async () => null,
        startOrRestartOrca: (...args: boolean[]) => {
          calls.push(args);
          return startup.promise;
        },
      },
      '../../stores/useAccountStore': { useAccountStore: store },
      '../../stores/useClaudeAccountStore': { useClaudeAccountStore: store },
      '../../stores/useCodexAccountStore': { useCodexAccountStore: store },
      '../../utils/accountSyncEvents': {},
      '../../utils/codexSwitchAuthFailure': {
        normalizeCodexSwitchError: (error: string) => ({ message: error }),
      },
      '../../utils/privacy': {
        isPrivacyModeEnabledByDefault: () => false,
        maskSensitiveValue: (value: string) => value,
      },
      '../t3code/t3codePresentation': {},
    },
    { window: { addEventListener() {}, removeEventListener() {} } },
  );
  hook.render(hook.exports.useOrcaWorkspaceController);
  await settlePromises();
  return { hook, startup, calls, workspace };
}

test('starts Orca directly and displays the launch result', async () => {
  const { hook, startup, calls, workspace } = await setup(false);
  const action = hook.flush().handleStartOrRestart();
  assert.deepEqual(calls, [[false]]);
  assert.equal(hook.flush().restarting, true);
  assert.equal(hook.flush().codexConfirmation, null);

  startup.resolve({ ...workspace, orcaRunning: true });
  await action;
  assert.equal(hook.flush().restarting, false);
  assert.equal(hook.flush().message.text, 'orca.messages.launchedSuccess');
  hook.unmount();
});

test('restarts Orca directly and displays synchronization errors on the page', async () => {
  const { hook, startup, calls } = await setup(true);
  const action = hook.flush().handleStartOrRestart();
  assert.deepEqual(calls, [[true]]);

  startup.reject('Codex configuration was updated, but Orca has not confirmed the account.');
  await action;
  const controller = hook.flush();
  assert.equal(controller.codexConfirmation, null);
  assert.equal(controller.restarting, false);
  assert.equal(controller.message.tone, 'error');
  assert.equal(controller.message.text, 'Codex configuration was updated, but Orca has not confirmed the account.');
  hook.unmount();
});
