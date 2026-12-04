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

test('instance account sorting puts all in-use accounts ahead of the saved sort', () => {
  const accounts = [
    { id: 'idle', last_switched_at: 30 },
    { id: 'main', last_switched_at: 10 },
    { id: 'secondary', last_switched_at: 20 },
  ] as Account[];
  const sort = (sortBy: string) => accounts.slice().sort(createAntigravityAccountComparator({
    sortBy,
    sortDirection: 'desc',
    displayGroups: [],
    activeAccountIds: new Set(['main', 'secondary']),
    customSortOrderIndex: new Map([['idle', 0], ['main', 1], ['secondary', 2]]),
  })).map((account) => account.id);

  assert.deepEqual(sort('custom'), ['main', 'secondary', 'idle']);
  assert.deepEqual(sort('last_switched_at'), ['secondary', 'main', 'idle']);
});
