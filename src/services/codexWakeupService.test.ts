import assert from 'node:assert/strict';
import test from 'node:test';
import type { TFunction } from 'i18next';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';
import { getCodexWakeupNotice, getCodexWakeupTaskResult } from '../components/codex/codexWakeupTaskResult';
import { codexWakeupResultLabel } from '../hooks/useCodexAccountWakeupResults';
import type { CodexWakeupTask } from '../types/codexWakeup';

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
  assert.equal(getCodexWakeupTaskResult({ ...task, last_status: 'skipped_auth_required' }, t).summary,
    'codex.wakeup.skippedAuth');
});

test('codexWakeupService maps accountStaggerMinutes, staggerProgress, and cancelStaggerRound', async () => {
  const calls: Array<{ command: string; payload: unknown }> = [];
  const rawTaskResponse = {
    id: 'task-1',
    name: 'Staggered',
    enabled: true,
    accountIds: ['acc-b', 'acc-a', 'acc-c'],
    useApiServicePool: false,
    schedule: {
      kind: 'quota_reset',
      weeklyDays: [],
      quotaResetWindow: 'primary_window',
      quotaResetDelayMinutes: 0,
      accountStaggerMinutes: 60,
    },
    createdAt: 1000,
    updatedAt: 2000,
    nextRunAt: 5600,
    staggerProgress: {
      roundId: 'round-1',
      anchorAccountId: 'acc-b',
      anchorResetAt: 2000,
      totalCount: 3,
      completedCount: 1,
      successCount: 1,
      failureCount: 0,
      skippedCount: 0,
      nextAccountId: 'acc-a',
      nextDueAt: 5600,
    },
  };

  const h = loadHookModule(new URL('./codexWakeupService.ts', import.meta.url), {
    '@tauri-apps/api/core': {
      invoke: async (command: string, payload?: unknown) => {
        calls.push({ command, payload });
        if (command === 'codex_wakeup_cancel_stagger_round') {
          return {
            enabled: true,
            tasks: [{ ...rawTaskResponse, staggerProgress: undefined }],
            modelPresets: [],
            modelPresetMigrations: [],
          };
        }
        return {
          enabled: true,
          tasks: [rawTaskResponse],
          modelPresets: [],
          modelPresetMigrations: [],
        };
      },
    },
  });

  const loaded = await h.exports.getCodexWakeupState();
  assert.equal(loaded.tasks[0].schedule.account_stagger_minutes, 60);
  assert.deepEqual(JSON.parse(JSON.stringify(loaded.tasks[0].account_ids)), ['acc-b', 'acc-a', 'acc-c']);
  assert.deepEqual(JSON.parse(JSON.stringify(loaded.tasks[0].stagger_progress)), {
    round_id: 'round-1',
    anchor_account_id: 'acc-b',
    anchor_reset_at: 2000,
    total_count: 3,
    completed_count: 1,
    success_count: 1,
    failure_count: 0,
    skipped_count: 0,
    next_account_id: 'acc-a',
    next_due_at: 5600,
  });

  const taskInput: CodexWakeupTask = loaded.tasks[0];
  await h.exports.saveCodexWakeupState(true, [taskInput], [], []);
  const saveCall = calls.find((c) => c.command === 'codex_wakeup_save_state');
  assert.ok(saveCall);
  const savedTask = (saveCall.payload as { tasks: Array<Record<string, unknown>> }).tasks[0];
  assert.deepEqual(JSON.parse(JSON.stringify(savedTask.accountIds)), ['acc-b', 'acc-a', 'acc-c']);
  assert.equal((savedTask.schedule as Record<string, unknown>).accountStaggerMinutes, 60);
  assert.equal('staggerProgress' in savedTask, false);

  const cancelled = await h.exports.cancelCodexWakeupStaggerRound('task-1');
  assert.equal(cancelled.tasks[0].stagger_progress, undefined);
  assert.deepEqual(
    JSON.parse(JSON.stringify(calls.find((c) => c.command === 'codex_wakeup_cancel_stagger_round')?.payload)),
    { taskId: 'task-1' },
  );

  h.unmount();
});

test('session wakeups preserve ordered session IDs and quota reset timing across save and load', async () => {
  const ordered = ['12345678-1234-1234-1234-123456789012', '12345678-1234-1234-1234-123456789013'];
  const raw = { enabled: true, tasks: [{ id: 'session-task', enabled: true, name: 'Continue',
    accountIds: ['api-key'], sessionIds: ordered, prompt: 'continue work', model: 'fixture-model',
    modelReasoningEffort: 'high', schedule: { kind: 'quota_reset', quotaResetWindow: 'primary_window', quotaResetDelayMinutes: 5 } }] };
  const h = loadHookModule(new URL('./codexWakeupService.ts', import.meta.url), {
    '@tauri-apps/api/core': {
      async invoke(command: string, args?: { tasks: typeof raw.tasks }) {
        if (command === 'codex_wakeup_get_state') return raw;
        assert.equal(command, 'codex_wakeup_save_state');
        assert.deepEqual(args?.tasks[0].sessionIds, ordered);
        assert.equal(args?.tasks[0].schedule.quotaResetDelayMinutes, 5);
        assert.equal(args?.tasks[0].modelReasoningEffort, 'high');
        return args;
      },
    },
  });
  const loaded = await h.exports.getCodexWakeupState();
  assert.deepEqual(loaded.tasks[0].session_ids, ordered);
  const saved = await h.exports.saveCodexWakeupState(true, loaded.tasks, []);
  assert.deepEqual(saved.tasks[0].session_ids, ordered);
  assert.equal(saved.tasks[0].prompt, 'continue work');
  h.unmount();
});

test('two sessions on the same login retain independent completion records and failure counts', async () => {
  const { completeWakeupRecords } = await import('../components/codex/codexWakeupPresentation');
  const initial = ['first', 'second'].map(id => ({ id, accountId: 'shared', accountEmail: 'test@example.invalid',
    status: 'pending' as const, triggerType: 'scheduled' }));
  const common = { account_id: 'shared', account_email: 'test@example.invalid', trigger_type: 'scheduled', timestamp: 100, run_id: 'r' };
  const rows = completeWakeupRecords(initial, [
    { ...common, id: 'a', success: true, account_context_text: 'session A', reply: 'started' },
    { ...common, id: 'b', success: false, account_context_text: 'session B', error: 'busy' },
  ]);
  assert.deepEqual(rows.map(item => [item.status, item.accountContextText]), [['success', 'session A'], ['error', 'session B']]);
  assert.equal(rows[0].error, undefined);
  assert.equal(rows[1].error, 'busy');
  const t = ((key: string) => key) as TFunction;
  const result = getCodexWakeupTaskResult({ session_ids: ['a','b'], last_duration_ms: 100,
    last_status: 'error', last_failure_count: 1, last_success_count: 1 } as CodexWakeupTask, t);
  assert.equal(result.summary, 'sessionWakeup.result');
});
