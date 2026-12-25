import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, settlePromises } from '../../tests/helpers/reactHookHarness';
import { prefetchDashboardAccounts, storeAccountRead } from './dashboardAccountPrefetch';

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

test('three stalled stores leave bounded room for other platforms and retry joins live work', async () => {
  const gates = Array.from({ length: 3 }, () => deferred<void>());
  const calls = Array(20).fill(0);
  const statuses = new Map<number, string>();
  const tasks = calls.map((_, i) => async () => {
    calls[i]++;
    if (i < 3) return gates[i].promise;
    if (i === 4) throw new Error('unavailable');
  });
  const report = (read: () => Promise<unknown>, status: string) => statuses.set(tasks.indexOf(read as typeof tasks[number]), status);
  const first = prefetchDashboardAccounts(tasks, report, { timeoutMs: 10 });
  try {
    await first;
    assert.equal(calls[19], 1);
    assert.equal(statuses.get(0), 'timeout');
    assert.equal(statuses.get(4), 'failed');
    assert.equal(statuses.get(19), 'ready');
    await prefetchDashboardAccounts([tasks[0]], report, { timeoutMs: 10 });
    assert.equal(calls[0], 1);
  } finally {
    gates.forEach(gate => gate.resolve());
    await first;
  }
  await settlePromises();
  assert.equal(statuses.get(0), 'ready');
});

test('a store error is visible with cached data and can be retried', async () => {
  const store = { accounts: ['cached'], error: null as string | null,
    async fetchAccounts() { this.error = 'offline'; } };
  const read = storeAccountRead({ getState: () => store });
  const reports: string[] = [];
  const record = (_: unknown, state: string) => reports.push(state);
  await prefetchDashboardAccounts([read], record);
  assert.deepEqual(store.accounts, ['cached']);
  store.fetchAccounts = async () => { store.error = null; };
  await prefetchDashboardAccounts([read], record);
  assert.deepEqual(reports, ['failed','ready']);
});

test('a completely stalled pool has a hard limit and resumes waiting reads after a slot frees', async () => {
  const hold = deferred<void>();
  let calls = 0;
  const tasks = Array.from({length: 19}, () => async () => { calls++; await hold.promise; });
  const statuses: string[] = [];
  const controller = new AbortController();
  const round = prefetchDashboardAccounts(tasks, (_, state) => statuses.push(state),
    { timeoutMs: 10, signal: controller.signal });
  try {
    await round;
    assert.equal(calls, 4);
    assert.equal(statuses.filter(state => state === 'waiting').length, 15);
    controller.abort();
  } finally { hold.resolve(); }
  await round;
  for (let i = 0; i < tasks.length; i++) await settlePromises();
  assert.equal(calls, 19);
  assert.ok(!statuses.includes('ready'));
});
