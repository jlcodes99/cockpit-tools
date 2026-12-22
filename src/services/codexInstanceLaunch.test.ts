import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';

function launchFixture(confirmEnable: boolean, firstError?: string) {
  const calls: unknown[] = [];
  const h = loadHookModule(new URL('./codexInstanceService.ts', import.meta.url), {
    '@tauri-apps/api/core': {
      invoke: async (command: string, args: { instanceId: string; enableApiService?: boolean; maintenance?: unknown }) => {
        calls.push([command, args.instanceId, args.enableApiService, ...(args.maintenance ? [args.maintenance] : [])]);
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

test('ordinary launches and real errors never trigger a second dispatch or an enable prompt', async () => {
  for (const error of [undefined, 'CODEX_START_CONFIRMATION_UNCERTAIN:{}', 'failed to start listener']) {
    const { calls, start } = launchFixture(true, error);
    if (error) await assert.rejects(start('second'), (cause) => cause === error);
    else await start('second');
    assert.deepEqual(calls, [['codex_start_instance', 'second', undefined]]);
  }
});


test('config maintenance stays on the selected instance and does not replay on failure', async () => {
  for (const action of ['reset', 'undo', { websocket: { provider: 'openai', enabled: false } }]) {
    for (const id of ['__default__', 'second']) {
      const { calls, start } = launchFixture(true, 'CODEX_CONFIG_CHANGED');
      await assert.rejects(start(id, { maintenance: action }), cause => cause === 'CODEX_CONFIG_CHANGED');
      assert.deepEqual(calls, [['codex_start_instance', id, undefined, action]]);
    }
  }
});
