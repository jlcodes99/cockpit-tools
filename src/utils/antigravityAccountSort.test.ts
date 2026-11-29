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

test('overall quota sort reflects locally restored percentages once reset_time has passed', () => {
  const pastReset = new Date(Date.now() - 60_000).toISOString();
  const futureReset = new Date(Date.now() + 60 * 60_000).toISOString();
  const accounts = [
    {
      id: 'active-mid',
      created_at: 1,
      last_used: 1,
      token: { access_token: '', refresh_token: '', expires_in: 0, expiry_timestamp: 0, token_type: '' },
      quota: {
        last_updated: 0,
        models: [{ name: 'claude-sonnet-4-6', percentage: 60, reset_time: futureReset }],
      },
    },
    {
      id: 'expired-reset',
      created_at: 2,
      last_used: 2,
      token: { access_token: '', refresh_token: '', expires_in: 0, expiry_timestamp: 0, token_type: '' },
      quota: {
        last_updated: 0,
        models: [{ name: 'claude-sonnet-4-6', percentage: 0, reset_time: pastReset }],
      },
    },
  ] as Account[];

  const ordered = accounts
    .slice()
    .sort(
      createAntigravityAccountComparator({
        sortBy: 'overall',
        sortDirection: 'desc',
        displayGroups: [],
      }),
    )
    .map((account) => account.id);

  assert.deepEqual(ordered, ['expired-reset', 'active-mid']);
});
