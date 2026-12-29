import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';

function launchFixture(confirmEnable: boolean, firstError?: string) {
  const calls: unknown[] = [];
  const h = loadHookModule(new URL('./codexInstanceService.ts', import.meta.url), {
    '@tauri-apps/api/core': {
      invoke: async (command: string, args: { instanceId: string; enableApiService?: boolean }) => {
        assert.ok(!('maintenance' in args), 'Configuration changes have their own commands');
        calls.push([command, args.instanceId, args.enableApiService]);
        if (firstError && !args.enableApiService) throw firstError;
        return { id: args.instanceId, launchMode: 'app' };
      },
    },
    '@tauri-apps/plugin-dialog': {
      confirm: async (message: string) => { calls.push(message); return confirmEnable; },
    },
    i18next: { t: (key: string) => key },
    '../utils/cliLaunchPath': {},
    '../stores/useCodexPathRecoveryStore': {
      codexPathRecoveryKey: () => 'start',
      withCodexPathRecovery: (run: () => Promise<unknown>) => run(),
    },
    '../utils/codexProxyEnginePrerequisite': { withProxyEnginePrerequisite: (p: Promise<unknown>) => p },
    './platform/createPlatformInstanceService': { createPlatformInstanceService: () => ({}) },
  }, { performance });
  return { calls, start: h.exports.startInstance };
}

test('a disabled API Service asks before starting its bound instance and cancel never replays', async () => {
  const marker = 'CODEX_API_SERVICE_ENABLE_REQUIRED';
  for (const id of ['__default__', 'second']) {
    const original = ['codex_start_instance', id, undefined];
    const prompt = 'codex.localAccess.enableBeforeActivateMessage';
    const cancelled = launchFixture(false, marker);
    await assert.rejects(cancelled.start(id), /CODEX_START_CANCELLED/);
    assert.deepEqual(cancelled.calls, [original, prompt]);
    const confirmed = launchFixture(true, marker);
    assert.equal((await confirmed.start(id)).id, id);
    assert.deepEqual(confirmed.calls, [original, prompt, ['codex_start_instance', id, true]]);
  }
});

test('ordinary launches and real errors stay on the selected instance without replay or an enable prompt', async () => {
  for (const id of ['__default__', 'second']) {
    for (const error of [undefined, 'CODEX_CONFIG_CHANGED', 'CODEX_START_CONFIRMATION_UNCERTAIN:{}', 'failed to start listener']) {
      const { calls, start } = launchFixture(true, error);
      if (error) await assert.rejects(start(id), (cause) => cause === error);
      else assert.equal((await start(id)).id, id);
      assert.deepEqual(calls, [['codex_start_instance', id, undefined]]);
    }
  }
});
