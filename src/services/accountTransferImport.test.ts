import assert from 'node:assert/strict';
import test from 'node:test';
import { mockIPC, clearMocks } from '@tauri-apps/api/mocks';
import { ACCOUNT_TRANSFER_SCHEMA, ACCOUNT_TRANSFER_VERSION, buildAccountTransferBundle, exportAllAccountsTransferJson } from './accountTransferService';
import { DATA_TRANSFER_SCHEMA, DATA_TRANSFER_VERSION, exportDataTransferBundle, importDataTransferJson } from './dataTransferService';
import { createManagedBackup } from './scheduledBackupService';
import { importFromJson } from './accountService';
import { importClaudeFromJson } from './claudeService';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';

const antigravity = [{ email: 'first@example.invalid', refresh_token: 'fixture' }, { email: 'expired@example.invalid' }];
const claude = [{ id: 'claude_apikey_fixture', auth_mode: 'api_key' }, { id: 'claude_apikey_invalid' }];
const bundle = {
  schema: ACCOUNT_TRANSFER_SCHEMA,
  version: ACCOUNT_TRANSFER_VERSION,
  platforms: { antigravity, claude_manager: { account_count: 2, exported_data: claude } },
};
const settings = { includeAccounts: true, includeConfig: false };

test('account and data backups keep saved counts and show failures without interrupting other platforms', async (t) => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: {} });
  t.after(() => { clearMocks(); Reflect.deleteProperty(globalThis, 'window'); });
  mockIPC((command) => {
    if (command === 'import_from_json') {
      return { imported: [{ id: 'ag' }], failed: [{ email: '#2', error: 'expired' }] };
    }
    if (command === 'import_claude_from_json') {
      return { imported: [{ id: 'cl' }], failed: [{ index: 1, error: 'missing key' }] };
    }
    throw new Error('unexpected command: ' + command);
  });
  for (const input of [bundle, { schema: DATA_TRANSFER_SCHEMA, version: DATA_TRANSFER_VERSION, accounts: bundle }]) {
    const result = await importDataTransferJson(JSON.stringify(input), settings);
    assert.equal(result.imported_account_count, 2);
    assert.equal(result.account_result?.platform_failed_count, 2);
    assert.equal(result.account_result?.platform_success_count, 0);
    const rows = result.account_result?.details.filter((row) => !row.skipped);
    assert.equal(rows?.length, 2);
    assert.match(rows?.find((row) => row.platform === 'antigravity')?.error ?? '', /expired/);
    assert.match(rows?.find((row) => row.platform === 'claude_manager')?.error ?? '', /missing key/);
    assert.ok(rows?.every((row) => row.imported_count === 1));
  }
  for (const rows of [antigravity, claude]) {
    const result = await importDataTransferJson(JSON.stringify(rows), settings);
    assert.equal(result.imported_account_count, 1);
    assert.equal(result.account_result?.platform_failed_count, 1);
    assert.match(result.account_result?.details[0].error ?? '', rows === claude ? /missing key/ : /expired/);
  }
  assert.deepEqual(await importFromJson(JSON.stringify(antigravity)), [{ id: 'ag' }]);
  assert.deepEqual(await importClaudeFromJson(JSON.stringify(claude)), [{ id: 'cl' }]);
});

test('a platform with no saved rows does not interrupt the other adapters or count their successes as failures', async (t) => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: {} });
  t.after(() => { clearMocks(); Reflect.deleteProperty(globalThis, 'window'); });
  mockIPC((command) => {
    if (command === 'import_from_json') return { imported: [], failed: [{ email: '#1', error: 'revoked' }] };
    if (command === 'import_claude_from_json') return { imported: [{ id: 'cl' }], failed: [] };
    if (command === 'import_codex_from_json') return [{ id: 'cx' }];
    throw new Error('unexpected command: ' + command);
  });
  const input = { ...bundle, platforms: { ...bundle.platforms, codex: [{ id: 'cx' }] } };
  const progress: Array<[string, number]> = [];
  const result = await importDataTransferJson(JSON.stringify(input), {
    ...settings,
    onAccountProgress: (state) => {
      const detail = state.details.find((item) => item.platform === 'antigravity')!;
      progress.push([detail.status, detail.imported_count]);
    },
  });
  assert.deepEqual(progress[progress.length - 1], ['failed', 0]);
  assert.equal(result.imported_account_count, 2);
  assert.equal(result.account_result?.platform_failed_count, 1);
  assert.equal(result.account_result?.platform_success_count, 2);
  assert.match(result.account_result?.details.find((row) => row.platform === 'antigravity')?.error ?? '', /revoked/);
});

test('generic account transfer removes local Codex login notes and skips unrecoverable pending cards', async (t) => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: {} });
  t.after(() => { clearMocks(); Reflect.deleteProperty(globalThis, 'window'); });
  mockIPC((command) => {
    if (command === 'list_codex_accounts') {
      return [
        { id: 'codex-authorized', email: 'authorized@example.invalid' },
        { id: 'codex-pending', email: 'pending@example.invalid' },
      ];
    }
    if (command === 'export_codex_accounts') {
      return JSON.stringify([
        {
          id: 'codex-authorized',
          email: 'authorized@example.invalid',
          tokens: { access_token: 'access-fixture', refresh_token: 'refresh-fixture' },
          account_note: 'private note',
          two_factor_secret: 'mfa-fixture',
          account_password: 'password-fixture',
          phone_number: '+10000000000',
          mail_url: 'https://mail.example.invalid/query',
        },
        {
          id: 'codex-pending',
          email: 'pending@example.invalid',
          authorization_status: ' PENDING ',
          account_password: 'pending-password',
        },
      ]);
    }
    return [];
  });

  const bundle = await buildAccountTransferBundle('backup');
  const payload = bundle.platforms.codex;
  assert.equal(payload.account_count, 1);
  assert.deepEqual(payload.exported_data, [{
    id: 'codex-authorized',
    email: 'authorized@example.invalid',
    tokens: { access_token: 'access-fixture', refresh_token: 'refresh-fixture' },
  }]);
});

test('managed backup serializes sanitized Codex transfer data before writing an auto backup', async (t) => {
  const events: string[] = [];
  Object.defineProperty(globalThis, 'window', { configurable: true, value: { dispatchEvent: () => true } });
  t.after(() => { clearMocks(); Reflect.deleteProperty(globalThis, 'window'); });
  let written = '';
  mockIPC((command, args) => {
    if (command === 'list_codex_accounts') {
      return [
        { id: 'authorized', email: 'authorized@example.invalid' },
        { id: 'legacy-pending', email: 'pending@example.invalid' },
        { id: 'api', email: 'api@example.invalid' },
      ];
    }
    if (command === 'export_codex_accounts') {
      return JSON.stringify([
        {
          id: 'authorized', email: 'authorized@example.invalid', token_generation: 3,
          tokens: { id_token: 'id-fixture', access_token: 'access-fixture', refresh_token: 'refresh-fixture' },
          accountNote: 'private-note-fixture', accountTwoFactorSecret: 'private-mfa-fixture',
          password: 'private-password-fixture', accountPhoneNumber: 'private-phone-fixture',
          mailQueryUrl: 'private-mail-fixture',
        },
        { id: 'legacy-pending', email: 'pending@example.invalid', two_factor_secret: 'private-pending-fixture' },
        { id: 'api', email: 'api@example.invalid', auth_mode: 'apikey', openai_api_key: 'api-key-fixture', note: 'private-api-note' },
      ]);
    }
    if (command === 'write_auto_backup_file') {
      events.push(command);
      written = String((args as { content: string }).content);
      return '/fixture/backup.json';
    }
    if (command === 'cleanup_auto_backup_files') return [];
    return [];
  });

  const selection = { includeAccounts: true, includeConfig: false };
  const transfer = await exportDataTransferBundle(selection, 'transfer');
  assert.equal(transfer.accounts?.platforms.codex.account_count, 2);
  assert.doesNotMatch(JSON.stringify(transfer), /private-|legacy-pending/);
  await createManagedBackup({
    trigger: 'auto', selection, retentionDays: 7, markAsLastRun: false,
    refreshedCodexAccount: {
      id: 'authorized', token_generation: 3,
      tokens: { id_token: 'id-fixture', access_token: 'access-fixture', refresh_token: 'refresh-fixture' },
    } as Parameters<typeof createManagedBackup>[0]['refreshedCodexAccount'],
  });
  assert.deepEqual(events, ['write_auto_backup_file']);
  assert.doesNotMatch(written, /private-|legacy-pending/);
  assert.deepEqual(JSON.parse(written).accounts.platforms.codex.exported_data, [
    {
      id: 'authorized', email: 'authorized@example.invalid', token_generation: 3,
      tokens: { id_token: 'id-fixture', access_token: 'access-fixture', refresh_token: 'refresh-fixture' },
    },
    { id: 'api', email: 'api@example.invalid', auth_mode: 'apikey', openai_api_key: 'api-key-fixture' },
  ]);
});

test('an empty or malformed Codex export never becomes an accounts-only backup', async (t) => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: { dispatchEvent: () => true } });
  t.after(() => { clearMocks(); Reflect.deleteProperty(globalThis, 'window'); });
  let output = JSON.stringify([{ id: 'draft', authorizationStatus: 'pending', password: 'private-fixture' }]);
  let writes = 0;
  mockIPC((command) => {
    if (command === 'list_codex_accounts') return [{ id: 'draft' }];
    if (command === 'export_codex_accounts') return output;
    if (command === 'write_auto_backup_file') writes++;
    return [];
  });
  const run = () => createManagedBackup({ trigger: 'auto', selection: settings, retentionDays: 7 });
  await assert.rejects(exportAllAccountsTransferJson(), { message: 'backup_accounts_missing' });
  await assert.rejects(exportDataTransferBundle(settings), { message: 'backup_accounts_missing' });
  await assert.rejects(run(), { message: 'backup_accounts_missing' });
  for (const invalid of ['private-fixture', '{"password":"private-fixture"}', '[]', '[null]', '[["private-fixture"]]',
    '[{"id":"draft","accounts":[{"password":"private-fixture"}]}]', '[{"id":"unexpected","password":"private-fixture"}]',
    '[{"id":"draft","tokens":{"password":"private-fixture"}}]', '[{"id":"draft"},{"id":"draft"}]']) {
    output = invalid;
    await assert.rejects(run(), { message: invalid === 'private-fixture'
      ? 'invalid_export_json:codex' : 'invalid_export_shape:codex' });
  }
  assert.equal(writes, 0);
});

test('Codex export preserves usable identities, partial tokens and accounts on other platforms', async (t) => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: {} });
  t.after(() => { clearMocks(); Reflect.deleteProperty(globalThis, 'window'); });
  const rows = [
    { id: 'agent', agent_identity: { agent_runtime_id: 'fixture' } },
    { id: 'api', auth_mode: 'apikey', api_credential_ref: 'fixture' },
    { id: 'old-api', openai_api_key: 'fixture' },
    { id: 'access', tokens: { access_token: 'fixture' } },
    { id: 'refresh', authorization_status: 'pending', tokens: { refreshToken: 'fixture' } },
    { id: 'id', idToken: 'fixture' },
  ];
  const other = [{ id: 'other', account_note: 'other platform' }];
  mockIPC((command) => {
    if (command === 'list_codex_accounts') return rows;
    if (command === 'export_codex_accounts') return JSON.stringify(rows.map(row => ({
      ...row, accountNote: 'fixture', account_two_factor_secret: 'fixture', accountPassword: 'fixture',
      account_phone_number: 'fixture', mailAddress: 'fixture',
    })));
    if (command === 'list_claude_accounts') return other;
    if (command === 'export_claude_accounts') return JSON.stringify(other);
    return [];
  });
  const bundle = await buildAccountTransferBundle();
  assert.deepEqual(bundle.platforms.codex.exported_data, rows);
  assert.deepEqual(bundle.platforms.claude_manager.exported_data, other);
  assert.equal(bundle.summary.account_count, rows.length + other.length);
});

test('configuration export skips pending Codex references and keeps the original wakeup task intact', async () => {
  const rows = [
    { id: 'first', email: 'draft@example.invalid', authorization_status: 'pending', agent_identity: null },
    { id: 'second', email: 'legacy@example.invalid', password: 'local-fixture' },
    { id: 'third', email: 'saved@example.invalid', tokens: { refresh_token: 'fixture' } },
  ];
  const ids = rows.map(row => row.id);
  const task = Object.freeze({ id: 'task', account_ids: Object.freeze([...ids]), enabled: true });
  const { exports: service } = loadHookModule(new URL('./dataTransferService.ts', import.meta.url), {
    '../types/platform': { ALL_PLATFORM_IDS: ['codex'] },
    './codexService': { listCodexAccounts: async () => rows },
    '@tauri-apps/api/core': { invoke: async (cmd: string, args?: { platform?: string; config?: Record<string, unknown> }) => {
      if (cmd === 'data_transfer_get_user_config') return { codex_auto_switch_selected_account_ids: ids };
      if (cmd === 'data_transfer_get_instance_store') {
        return { defaultSettings: { bindAccountId: args?.platform === 'codex' ? 'first' : null }, instances: [] };
      }
      if (cmd === 'data_transfer_apply_user_config') {
        assert.deepEqual(Array.from(args?.config?.codex_auto_switch_selected_account_ids as string[]), ['third']);
        throw new Error('stop-before-configuration-write');
      }
      throw new Error(cmd);
    } },
    '../utils/durableUiSettings': { hydrateDurableUiSettings() {}, readDurableUiSetting: () => null, exportDurableUiSettings() {} },
    '../utils/codexTopLayoutPreferences': { loadCodexTopLayoutPreference: () => ({ order: [] }) },
    '../utils/codexAccountOverview': { readCodexCustomSortActive: () => false, readCodexCustomSortOrder: () => ids },
    '../utils/userMemory': { hydrateUserMemory() {}, mergeIdLists: () => ids },
    '../utils/uiPreferences': { exportPlatformLayout() {} },
    '../utils/currentAccountRefresh': { loadCurrentAccountRefreshMinutesMap: () => ({}) },
    './platformGroupService': { invalidatePlatformGroupCache() {} },
    './groupService': { getGroupSettings: () => ({}) },
    './accountGroupService': { getAccountGroups: () => [] },
    './codexAccountGroupService': { getCodexAccountGroups: () => [{ id: 'group', accountIds: ids }] },
    './codexModelProviderService': { listCodexModelProviders: () => [] },
    './antigravityWakeupStateService': { loadAntigravityWakeupState: () => ({ tasks: [] }) },
    './codexWakeupService': { getCodexWakeupState: () => ({ tasks: [task] }), getCodexWakeupCliStatus: () => ({}) },
    './mfaRecoveryService': { readSavedMfaRecordsForBackup: () => [], readMfaHistoryRecordsForBackup: () => [] },
  });
  const { config } = JSON.parse(JSON.stringify(await service.exportDataTransferBundle({
    includeAccounts: false, includeConfig: true,
  })));
  const refs = [{ platform: 'codex', email: 'saved@example.invalid' }];
  assert.deepEqual(config.codex_account_groups[0].accountRefs, refs);
  assert.deepEqual(config.user_config.codex_auto_switch_selected_account_refs, refs);
  assert.deepEqual(config.codex_account_sort.account_refs, refs);
  assert.deepEqual(config.codex_wakeup.tasks, [{ id: 'task', enabled: true, account_refs: refs }]);
  assert.equal(config.instance_stores.codex.defaultSettings.bindAccountRef, null);
  assert.deepEqual(task.account_ids, ids);
  // An older backup may still reference a draft. Never bind it as an authorized account.
  const legacy = { schema: DATA_TRANSFER_SCHEMA, version: DATA_TRANSFER_VERSION, config: {
    user_config: { codex_auto_switch_selected_account_refs: [
      ...refs, { platform: 'codex', email: 'draft@example.invalid' },
    ] },
  } };
  await assert.rejects(service.importDataTransferJson(JSON.stringify(legacy), {
    includeAccounts: false, includeConfig: true,
  }), /stop-before-configuration-write/);
});
