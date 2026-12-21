import assert from 'node:assert/strict';
import test from 'node:test';
import type { TFunction } from 'i18next';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';
import { getCodexWakeupTaskResult } from '../components/codex/codexWakeupTaskResult';
import { codexWakeupResultLabel } from '../hooks/useCodexAccountWakeupResults';

test('Codex wakeup schedules start with quota skipping off and keep an explicit opt-in', async () => {
  const state = {
    enabled: true,
    tasks: [{ id: 'task', enabled: true, name: 'Test', accountIds: ['one'], schedule: { kind: 'daily' } }],
  };
  const service = loadHookModule(new URL('./codexWakeupService.ts', import.meta.url), {
    '@tauri-apps/api/core': {
      async invoke(command: string, args?: { tasks: { schedule: { skipExhaustedAccounts?: boolean } }[] }) {
        if (command === 'codex_wakeup_get_state') return state;
        assert.equal(command, 'codex_wakeup_save_state');
        assert.equal(args?.tasks[0].schedule.skipExhaustedAccounts, true);
        return args;
      },
    },
  }).exports;
  const restored = await service.getCodexWakeupState();
  assert.equal(restored.tasks[0].schedule.skip_exhausted_accounts, false);
  restored.tasks[0].schedule.skip_exhausted_accounts = true;
  const saved = await service.saveCodexWakeupState(true, restored.tasks, []);
  assert.equal(saved.tasks[0].schedule.skip_exhausted_accounts, true);
});

test('quota skips survive progress and history mapping and are not labeled as failures', async () => {
  const item = {
    id: 'r', runId: 'run', timestamp: 1, triggerType: 'scheduled', accountId: 'one',
    accountEmail: 'test@example.invalid', success: false, status: 'skipped_quota',
  };
  const service = loadHookModule(new URL('./codexWakeupService.ts', import.meta.url), {
    '@tauri-apps/api/core': { invoke: async () => ({ records: [item] }) },
  }).exports;
  const progress = service.fromRawWakeupProgressPayload({ item });
  assert.equal(progress.item.status, 'skipped_quota');
  const [record] = (await service.loadCodexWakeupHistory()).records;
  assert.equal(codexWakeupResultLabel(record, key => key), 'codex.wakeup.tab · codex.wakeup.quotaExhausted');
  const task = { last_status: record.status } as Parameters<typeof getCodexWakeupTaskResult>[0];
  const t = ((key: string) => key) as TFunction;
  assert.equal(getCodexWakeupTaskResult(task, t).summary, 'codex.wakeup.quotaExhausted');
});
