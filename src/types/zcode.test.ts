import assert from 'node:assert/strict';
import test from 'node:test';
import { getZcodeQuotaGroups, getZcodeRemainingOnly, hasZcodeQuotaData, type ZcodeAccount } from './zcode';

test('ZCode distinguishes missing balances, exhausted balances and derived remaining amounts', () => {
  const account = (rows: unknown) => ({ quota_raw: rows } as ZcodeAccount);
  for (const rows of [null, [], [{}], [{ total_units: 10 }], [{ total_units: 'bad', used_units: 3 }]]) {
    assert.equal(hasZcodeQuotaData(account(rows)), false);
    assert.equal(getZcodeQuotaGroups(account(rows), k => k)[0].visible, false);
  }
  const valid = account([
    { total_units: '100', used_units: 30, remaining_units: 0 },
    { total_units: 100, used_units: 10, remaining_units: null, available_units: 7 },
    { total_units: 10, used_units: '3' },
  ]);
  assert.ok(hasZcodeQuotaData(valid));
  assert.deepEqual(getZcodeQuotaGroups(valid, k => k)[0].items.map(r => r.remain), [0, 7, 7]);
});

test('ZCode preserves an explicit remaining amount without inventing a limit', () => {
  const account = { quota_raw: [{ remaining_units: 0 }], quota_remaining: 0 } as ZcodeAccount;
  assert.equal(getZcodeRemainingOnly(account), 0);
  assert.ok(hasZcodeQuotaData(account));
  assert.equal(getZcodeQuotaGroups(account, k => k)[0].visible, false);
  assert.equal(getZcodeRemainingOnly({ ...account, quota_total: 100 }), null);
});
