import test from 'node:test';
import assert from 'node:assert/strict';
import { PACKAGE_CODE, type WorkbuddyAccount } from '../types/codebuddy-suite';
import { moveWorkbuddyAccount, sortWorkbuddyAccounts, workbuddySortValue } from './workbuddyAccountSort';

function account(id: string, created: number, left?: number): WorkbuddyAccount {
  return {
    id, email: id, created_at: created, last_used: created, access_token: 'test',
    quota_raw: left == null ? null : { userResource: { data: {
      resourceSummary: { Packages: [{ CycleRemainCapacity: String(left) }] },
    } } },
  };
}

const items = [account('A', 1, 7052.07), account('B', 2, 7944.12), account('C', 3), account('D', 4, 0)];
const ids = (rows: WorkbuddyAccount[]) => rows.map(row => row.id);

test('balance sort respects zero, decimals and unknowns, without pinning current', () => {
  assert.deepEqual(ids(sortWorkbuddyAccounts(items, 'credits', 'desc', 'A', [])), ['B', 'A', 'D', 'C']);
  assert.deepEqual(ids(sortWorkbuddyAccounts(items, 'credits', 'asc', 'A', [])), ['D', 'A', 'B', 'C']);
  assert.equal(workbuddySortValue({ ...items[0], enterprise_id: 'company' }, 'credits'), null);
  assert.deepEqual(ids(items), ['A', 'B', 'C', 'D']);
});

test('credit categories use remaining amounts from the same active resources as the cards', () => {
  const row = account('A', 1);
  row.quota_raw = { userResource: { data: { resources: [
    PACKAGE_CODE.freeMon, PACKAGE_CODE.bonus28, PACKAGE_CODE.activity, PACKAGE_CODE.extra38,
  ].map((PackageCode, index) => ({
    PackageCode, Status: 0, CycleCapacitySizePrecise: 100, CycleCapacityRemainPrecise: index + 1,
  })) } } };
  assert.deepEqual(['planBase', 'planBonus', 'benefit', 'addon', 'credits'].map(field =>
    workbuddySortValue(row, field)), [1, 2, 3, 4, 10]);
  assert.equal(workbuddySortValue(items[0], 'benefit'), null);
});

test('default order pins current, name and activity use the visible fields', () => {
  assert.deepEqual(ids(sortWorkbuddyAccounts(items, 'created_at', 'desc', 'A', [])), ['A', 'D', 'C', 'B']);
  const rows = [
    { ...items[0], email: 'user10', last_switched_at: 20, usage_updated_at: 1700000001 },
    { ...items[1], email: 'user2', last_switched_at: 10, usage_updated_at: 1700000000000 },
    { ...items[2], email: 'user20' },
  ];
  for (const field of ['name', 'switched', 'refreshed']) {
    assert.deepEqual(ids(sortWorkbuddyAccounts(rows, field, 'asc', 'A', [])), ['B', 'A', 'C']);
  }
});

test('custom order survives filtering, removed accounts and new arrivals', () => {
  const order = ids(sortWorkbuddyAccounts(items, 'custom', 'asc', 'A', ['C', 'removed', 'B']));
  assert.deepEqual(order, ['C', 'B', 'D', 'A']);
  const visible = ['C', 'D', 'A'];
  assert.deepEqual(moveWorkbuddyAccount(order, visible, 'A', 'C'), ['A', 'B', 'C', 'D']);
  assert.deepEqual(moveWorkbuddyAccount(order, visible, 'C', 'A'), ['D', 'B', 'A', 'C']);
  assert.equal(moveWorkbuddyAccount(order, visible, 'C', 'B'), order);
  assert.equal(moveWorkbuddyAccount(order, visible, 'A', 'A'), order);
  assert.deepEqual(ids(sortWorkbuddyAccounts(items, 'custom', 'desc', 'A', [])), ['D', 'C', 'B', 'A']);
});
