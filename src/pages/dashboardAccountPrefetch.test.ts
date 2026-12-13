import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, settlePromises } from '../../tests/helpers/reactHookHarness';
import { prefetchDashboardAccounts } from './dashboardAccountPrefetch';

test('dashboard starts without platform timers, shares work and progresses past slow or failed sources', async () => {
  const hold = deferred<void>();
  const calls: number[] = [];
  let active = 0;
  let peak = 0;
  const tasks = Array.from({ length: 19 }, (_, index) => async () => {
    calls.push(index);
    active++;
    peak = Math.max(peak, active);
    try {
      if (index === 0) await hold.promise;
      if (index === 1) throw new Error('failed source');
    } finally {
      active--;
    }
  });
  const first = prefetchDashboardAccounts(tasks);
  const second = prefetchDashboardAccounts(tasks);
  for (let i = 0; i < tasks.length; i++) await settlePromises();
  assert.equal(calls.length, 19);
  assert.equal(new Set(calls).size, 19);
  assert.ok(peak <= 3);
  hold.resolve();
  await Promise.all([first, second]);
  await prefetchDashboardAccounts([tasks[1]]);
  assert.equal(calls.length, 20);
});
