import assert from 'node:assert/strict';
import test from 'node:test';
import type { Account } from '../types/account';
import { createAntigravityAccountComparator } from './antigravityAccountSort';

test('switch-time order uses successful switches and places unknown times last', () => {
  const accounts = [
    { id: 'unknown', created_at: 1, last_used: 300 },
    { id: 'latest', created_at: 2, last_used: 200, last_switched_at: 30 },
    { id: 'oldest', created_at: 3, last_used: 100, last_switched_at: 10 },
  ] as Account[];
  const options = {
    displayGroups: [],
    currentAccountId: 'latest',
  };
  const order = (sortBy: string, sortDirection: 'asc' | 'desc') =>
    accounts.slice().sort(createAntigravityAccountComparator({
      ...options,
      sortBy,
      sortDirection,
    })).map((account) => account.id);

  assert.deepEqual(order('last_switched_at', 'asc'), ['oldest', 'latest', 'unknown']);
  assert.deepEqual(order('last_switched_at', 'desc'), ['latest', 'oldest', 'unknown']);
  assert.deepEqual(order('created_at', 'asc'), ['latest', 'unknown', 'oldest']);
});

test('custom order and switch time take precedence over the current account', () => {
  const accounts = [
    { id: 'idle', last_switched_at: 30 },
    { id: 'main', last_switched_at: 10 },
    { id: 'secondary', last_switched_at: 20 },
  ] as Account[];
  const sort = (sortBy: string) => accounts.slice().sort(createAntigravityAccountComparator({
    sortBy,
    sortDirection: 'desc',
    displayGroups: [],
    currentAccountId: 'main',
    customSortOrderIndex: new Map([['idle', 0], ['main', 1], ['secondary', 2]]),
  })).map((account) => account.id);

  assert.deepEqual(sort('custom'), ['idle', 'main', 'secondary']);
  assert.deepEqual(sort('last_switched_at'), ['idle', 'secondary', 'main']);
});

test('quota sorting reads each account once per sort, including group ties', () => {
  const reads = new Map<string, number>();
  const accounts = [40, 90, 10, 60].map((other) => ({
    id: String(other),
    get quota() {
      const id = String(other);
      reads.set(id, (reads.get(id) ?? 0) + 1);
      return { last_updated: 0, models: [
        { name: 'claude', percentage: 50, reset_time: '' },
        { name: 'gemini', percentage: other, reset_time: '' },
      ] };
    },
  })) as Account[];
  for (const sortBy of ['overall', 'group']) {
    reads.clear();
    const sorted = accounts.slice().sort(createAntigravityAccountComparator({
      sortBy, sortDirection: 'desc',
      displayGroups: [{ id: 'group', name: 'Claude', models: ['claude'] }],
    }));
    assert.deepEqual(sorted.map(({ id }) => id), ['90', '60', '40', '10']);
    assert.deepEqual(accounts.map(({ id }) => reads.get(id)), [1, 1, 1, 1]);
  }
});

test('the same account objects are ranked afresh after a local quota reset', (t) => {
  const now = Date.UTC(2026, 0, 1);
  t.mock.timers.enable({ apis: ['Date'], now });
  const accounts = [10, 80].map((percentage, i) => ({
    id: String(i),
    quota: { last_updated: 0, models: [{
      name: 'gemini-5h', percentage, reset_time: new Date(now + (i + 1) * 1000).toISOString(),
    }] },
  })) as Account[];
  const sorted = () => accounts.slice().sort(createAntigravityAccountComparator({
    sortBy: 'overall', sortDirection: 'desc', displayGroups: [],
  })).map(({ id }) => id);
  assert.deepEqual(sorted(), ['1', '0']);
  t.mock.timers.tick(1000);
  assert.deepEqual(sorted(), ['0', '1']);
});

test('weekly reset order uses the next displayed weekly window and keeps unknown times last', (t) => {
  const now = Date.UTC(2026, 0, 1);
  t.mock.timers.enable({ apis: ['Date'], now });
  const at = (seconds: number) => new Date(now + seconds * 1000).toISOString();
  const accounts = [
    { id: 'unknown' },
    { id: 'later', quota: { models: [
      { name: 'gemini-5h', reset_time: at(1) },
      { name: 'gemini-weekly', reset_time: at(50) },
    ] } },
    { id: 'first', quota: { models: [
      { name: 'claude:weekly', reset_time: at(90) },
      { name: 'carbon:weekly', reset_time: at(20) },
    ] } },
    { id: 'expired', quota: { models: [{ name: '3p-weekly', reset_time: at(-10) }] } },
    { id: 'summary', quota: { models: [], quota_summary_groups: [
      { id: 'gemini', windows: [{ id: 'gemini-weekly', period: 'weekly', reset_time: at(30) }] },
    ] } },
    { id: 'invalid', quota: { models: [{ name: 'gemini-weekly', reset_time: 'invalid' }] } },
  ] as Account[];
  const order = (sortDirection: 'asc' | 'desc') => accounts.slice().sort(createAntigravityAccountComparator({
    sortBy: 'weekly_reset', sortDirection, displayGroups: [],
  })).map(({ id }) => id);
  assert.deepEqual(order('asc'), ['first', 'summary', 'later', 'unknown', 'expired', 'invalid']);
  assert.deepEqual(order('desc'), ['later', 'summary', 'first', 'unknown', 'expired', 'invalid']);
  t.mock.timers.tick(20_000);
  assert.deepEqual(order('asc'), ['summary', 'later', 'first', 'unknown', 'expired', 'invalid']);
});
