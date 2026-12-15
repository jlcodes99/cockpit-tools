import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';

function backupFixture(failing: string) {
  const calls: string[] = [];
  const warnings: string[] = [];
  const { exports: backup } = loadHookModule(new URL('./scheduledBackupService.ts', import.meta.url), {
    '@tauri-apps/api/core': {
      async invoke(command: string) {
        calls.push(command);
        if (command === failing) throw new Error('read-only');
        if (command === 'get_auto_backup_settings') {
          return { enabled: true, include_accounts: true, retention_days: 7 };
        }
        if (command === 'write_auto_backup_file') return '/fixture/backup.json';
        if (command === 'cleanup_auto_backup_files') return ['expired.json'];
        assert.equal(command, 'update_auto_backup_last_run');
      },
    },
    '../types/platform': { ALL_PLATFORM_IDS: [] },
    './dataTransferService': { exportDataTransferBundle: async () => ({ accounts: {} }) },
    './webdavSyncService': {
      getWebdavSyncSettings: async () => ({ enabled: true, username: 'fixture', has_password: true }),
      uploadAutoBackupToWebdav: async (name: string) => { calls.push(name); },
    },
  }, { console: { warn: (message: string) => warnings.push(message) } });
  return { backup, calls, warnings };
}

test('expired backup cleanup does not prevent recording or uploading the new backup', async () => {
  const { backup, calls, warnings } = backupFixture('cleanup_auto_backup_files');
  const result = await backup.runAutoBackupCycle();
  assert.equal(result.path, '/fixture/backup.json');
  assert.ok(calls.includes('update_auto_backup_last_run'));
  assert.equal(calls[calls.length - 1], result.file_name);
  assert.match(result.cleanup_error, /read-only/);
  assert.equal(warnings.length, 1);
});

test('failed timestamp save is visible without retrying an already committed backup', async () => {
  const { backup, calls } = backupFixture('update_auto_backup_last_run');
  const result = await backup.runAutoBackupCycle();
  assert.equal(result.deleted_files[0], 'expired.json');
  assert.match(result.last_run_error, /read-only/);
  assert.equal(calls.filter(command => command === result.file_name).length, 1);
  assert.equal(backup.backupMaintenanceWarning((key: string) => key, result),
    'settings.transfer.backup.feedback.timeSaveFailed');
});

test('failed backup write still stops cleanup, timestamp update and WebDAV upload', async () => {
  const { backup, calls } = backupFixture('write_auto_backup_file');
  await assert.rejects(backup.runAutoBackupCycle(), /read-only/);
  assert.deepEqual(calls, ['get_auto_backup_settings', 'write_auto_backup_file']);
});

test('token refresh backups serialize exports, coalesce the waiting account and recover after a write failure', async () => {
  const hold = deferred<void>();
  let reads = 0;
  const written: number[] = [];
  const account = (generation: number) => ({
    id: 'one', token_generation: generation, tokens: { refresh_token: 'fixture-' + generation },
  });
  const { exports: service } = loadHookModule(new URL('./scheduledBackupService.ts', import.meta.url), {
    '@tauri-apps/api/core': {
      async invoke(command: string, args: { content: string }) {
        if (command === 'get_auto_backup_settings') return { enabled: true, include_accounts: true, retention_days: 7 };
        if (command === 'write_auto_backup_file') {
          written.push(JSON.parse(args.content).accounts.platforms.codex.exported_data[0].token_generation);
          if (written.length === 1) throw new Error('read-only');
          return '/fixture/latest';
        }
        if (command === 'cleanup_auto_backup_files') return [];
        throw new Error(command);
      },
    },
    './dataTransferService': {
      async exportDataTransferBundle() {
        const snapshot = account(++reads === 1 ? 1 : 3);
        await hold.promise;
        return { accounts: { platforms: { codex: { exported_data: [snapshot] } } } };
      },
    },
  }, { crypto: { randomUUID: () => 'fixture' } });
  const first = service.backUpRefreshedCodexAccount(account(1));
  await settlePromises();
  const second = service.backUpRefreshedCodexAccount(account(2));
  const third = service.backUpRefreshedCodexAccount(account(3));
  await settlePromises();
  assert.equal(reads, 1);
  hold.resolve();
  await assert.rejects(first, /read-only/);
  assert.equal((await second).path, '/fixture/latest');
  assert.equal((await third).path, '/fixture/latest');
  assert.deepEqual(written, [1, 3]);
});

test('repair cleanup explicitly selects the narrow command scope and preserves normal cleanup', async () => {
  const calls: unknown[] = [];
  const { exports: backup } = loadHookModule(new URL('./scheduledBackupService.ts', import.meta.url), {
    '@tauri-apps/api/core': {
      async invoke(command: string, options: unknown) {
        calls.push({ command, options });
        return { deleted_directory_count: 1, deleted_size_bytes: 4096 };
      },
    },
    '../types/platform': { ALL_PLATFORM_IDS: [] },
    './dataTransferService': {},
    './webdavSyncService': {},
  });
  await backup.cleanupBehaviorBackups(true);
  await backup.cleanupBehaviorBackups();
  assert.deepEqual(JSON.parse(JSON.stringify(calls)), [
    { command: 'cleanup_behavior_backups', options: { repairOnly: true } },
    { command: 'cleanup_behavior_backups', options: { repairOnly: false } },
  ]);
});
