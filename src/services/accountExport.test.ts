import assert from 'node:assert/strict';
import test from 'node:test';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { accountExporter, mergeAccountExport, type AccountExport } from './accountExport';

const initial: AccountExport = {
  requestedIds: ['missing', 'ok', 'excluded', 'failed'],
  failedIds: ['missing', 'failed'], excludedIds: ['excluded'], exported: 1,
  json: JSON.stringify([{ id: 'ok', extra: 'preserved' }]),
};

test('retry preserves successes, order and deliberate exclusions in the importable payload', async (t) => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: {} });
  t.after(() => { clearMocks(); Reflect.deleteProperty(globalThis, 'window'); });
  mockIPC((command, args) => {
    assert.equal(command, 'export_codex_accounts');
    assert.deepEqual(args, { accountIds: ['missing', 'failed'], includeReport: true });
    return {
      requestedIds: initial.failedIds, failedIds: [], excludedIds: ['failed'],
      exported: 1, json: JSON.stringify([{ id: 'missing', extra: 'recovered' }]),
    };
  });
  const retry = await accountExporter('export_codex_accounts')(initial.failedIds, true);
  const result = mergeAccountExport(initial, retry);
  assert.equal(result.exported, 2);
  assert.deepEqual(result.failedIds, []);
  assert.deepEqual(result.excludedIds, ['excluded', 'failed']);
  assert.deepEqual(JSON.parse(result.json), [
    { id: 'missing', extra: 'recovered' }, { id: 'ok', extra: 'preserved' },
  ]);
});

test('a bad retry cannot replace a successful account or include an unrequested one', () => {
  const retry = { ...initial, requestedIds: initial.failedIds, failedIds: ['failed'], excludedIds: [] };
  for (const id of ['ok', 'other']) {
    assert.throws(() => mergeAccountExport(initial, { ...retry, json: JSON.stringify([{ id }]) }));
  }
  assert.equal(JSON.parse(initial.json)[0].extra, 'preserved');
});

test('retry keeps the exact numbers and nested values returned by the desktop', () => {
  const first = { ...initial,
    json: String.raw`[{"id":"ok","external":9223372036854775807,"note":"}]},\"","nested":[{"s":"x"}]}]`,
  };
  const merged = mergeAccountExport(first, {
    requestedIds: initial.failedIds, exported: 2, failedIds: [], excludedIds: [],
    json: '[{"id":"missing","total":9007199254740993},{"id":"failed","extra":{"array":[1,2]}}]',
  });
  assert.match(merged.json, /9223372036854775807/);
  assert.match(merged.json, /9007199254740993/);
  assert.deepEqual(JSON.parse(merged.json).map((row: { id: string }) => row.id), ['missing', 'ok', 'failed']);
});

test('Zed retries keep the original version and current account, and Antigravity backups omit internal IDs', () => {
  const before = {
    ...initial, requestedIds: ['b','a'], exportedIds: ['a'], failedIds: ['b'], excludedIds: [],
    json: JSON.stringify({ version: '1.0', current_account_id: '[a]', accounts: [{id:'a', note:']'}] }),
  };
  const later = {
    ...before, requestedIds: ['b'], exportedIds: ['b'], failedIds: [],
    json: JSON.stringify({ version: '1.0', current_account_id: 'b', accounts: [{id:'b'}] }),
  };
  assert.deepEqual(JSON.parse(mergeAccountExport(before, later).json), {
    version:'1.0', current_account_id:'[a]', accounts:[{id:'b'}, {id:'a',note:']'}],
  });
  const plain = mergeAccountExport(
    {...before, json: '[{"email":"a@test.invalid"}]'},
    {...later, json: '[{"email":"b@test.invalid"}]'},
  );
  assert.deepEqual(JSON.parse(plain.json), [{email:'b@test.invalid'}, {email:'a@test.invalid'}]);
  assert.deepEqual(plain.exportedIds, ['b','a']);
  assert.throws(() => mergeAccountExport(before, {...later, exportedIds: ['c']}));
});

test('wrapped exports with a trailing bracket after accounts still merge cleanly', () => {
  const before: AccountExport = {
    requestedIds: ['b', 'a'],
    exportedIds: ['a'],
    failedIds: ['b'],
    excludedIds: [],
    exported: 1,
    json: JSON.stringify({
      version: '1.0',
      accounts: [{ id: 'a', note: 'first' }],
      current_account_id: '[a]',
    }),
  };
  const retry: AccountExport = {
    requestedIds: ['b'],
    exportedIds: ['b'],
    failedIds: [],
    excludedIds: [],
    exported: 1,
    json: JSON.stringify({
      version: '1.0',
      accounts: [{ id: 'b', note: 'second' }],
      current_account_id: '[b]',
    }),
  };
  assert.deepEqual(JSON.parse(mergeAccountExport(before, retry).json), {
    version: '1.0',
    accounts: [{ id: 'b', note: 'second' }, { id: 'a', note: 'first' }],
    current_account_id: '[a]',
  });
});
