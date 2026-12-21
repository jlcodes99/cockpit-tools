import assert from 'node:assert/strict';
import test from 'node:test';
import type { TFunction } from 'i18next';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';
import { getCodexWakeupNotice, getCodexWakeupTaskResult } from '../components/codex/codexWakeupTaskResult';
import { codexWakeupResultLabel } from '../hooks/useCodexAccountWakeupResults';

test('legacy quota switches are dropped on load and save', async () => {
  const state = {
    enabled: true,
    tasks: [{ id: 'task', enabled: true, name: 'Test', accountIds: ['one'], schedule: { kind: 'daily', skipExhaustedAccounts: false } }],
  };
  const service = loadHookModule(new URL('./codexWakeupService.ts', import.meta.url), {
    '@tauri-apps/api/core': {
      async invoke(command: string, args?: { tasks: { schedule: { skipExhaustedAccounts?: boolean } }[] }) {
        if (command === 'codex_wakeup_get_state') return state;
        assert.equal(command, 'codex_wakeup_save_state');
        assert.equal(args?.tasks[0].schedule.skipExhaustedAccounts, undefined);
        return args;
      },
    },
  }).exports;
  const restored = await service.getCodexWakeupState();
  assert.equal(restored.tasks[0].schedule.skip_exhausted_accounts, undefined);
  const saved = await service.saveCodexWakeupState(true, restored.tasks, []);
  assert.equal(saved.tasks[0].schedule.skip_exhausted_accounts, undefined);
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
  const skipped = { records: [record], success_count: 0, failure_count: 0 };
  for (const kind of ['Task', 'Test'] as const) {
    assert.equal(getCodexWakeupNotice(skipped, kind, t), 'codex.wakeup.quotaExhausted');
    const mixed = { ...skipped, records: [record, { ...record, status: undefined, success: true }], success_count: 1 };
    assert.equal(getCodexWakeupNotice(mixed, kind, t), `codex.wakeup.notice${kind}Finished · codex.wakeup.quotaSkipped 1`);
  }
  assert.equal(getCodexWakeupTaskResult(task, t).summary, 'codex.wakeup.quotaExhausted');
});
