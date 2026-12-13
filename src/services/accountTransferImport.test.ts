import assert from 'node:assert/strict';
import test from 'node:test';
import { mockIPC, clearMocks } from '@tauri-apps/api/mocks';
import { ACCOUNT_TRANSFER_SCHEMA, ACCOUNT_TRANSFER_VERSION } from './accountTransferService';
import { DATA_TRANSFER_SCHEMA, DATA_TRANSFER_VERSION, importDataTransferJson } from './dataTransferService';
import { importFromJson } from './accountService';
import { importClaudeFromJson } from './claudeService';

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
