import test from 'node:test';
import assert from 'node:assert/strict';
import type { WorkbuddyModelProbeResult } from './workbuddyService';
import { probeCell, recordProbeRun } from './workbuddyProbeHistory';

test('probe history records fixed diagnostics without raw replies, credentials or conversation IDs', () => {
  const result = {
    status: 'rate_limited', reply: 'reply-secret', httpStatus: 429, conversationId: 'conversation-secret',
    message: 'sample-private-error 2026-02-16T04:00:00Z', cleanupError: 'private',
  } as WorkbuddyModelProbeResult;
  const cell = probeCell('a', 'm', result);
  assert.deepEqual(cell, { accountId: 'a', model: 'm', status: 'rate_limited', httpStatus: 429,
    resetAt: Date.parse('2026-02-16T04:00:00Z') });
  assert.equal(probeCell('a', 'm', undefined, new Error('WORKBUDDY_PROBE_TIMEOUT')).diagnostic, 'WORKBUDDY_PROBE_TIMEOUT');
  const timed = probeCell('a', 'm', { ...result, message: 'WORKBUDDY_PROBE_RATE_LIMITED 2027-01-01T08:00:00+08:00' });
  assert.equal(timed.diagnostic, 'WORKBUDDY_PROBE_RATE_LIMITED');
  assert.equal(timed.resetAt, Date.parse('2027-01-01T00:00:00Z'));
  assert.deepEqual(probeCell('a', 'm', undefined, 'private'), { accountId: 'a', model: 'm', status: 'failed' });
});

test('only newly finished cells are batched, and a delayed earlier run cannot replace a newer one', async () => {
  const values = new Map<string, unknown>();
  const written: number[] = [];
  let last = 0;
  const store = {
    clear() { values.clear(); },
    put(value: unknown, key: string | string[]) {
      values.set(String(key), value);
      if (Array.isArray(key)) last++;
    },
    get(key: string) {
      const request = { result: values.get(key), onsuccess: () => {} };
      queueMicrotask(() => request.onsuccess());
      return request;
    },
  } as unknown as IDBObjectStore;
  const persist = async (_platform: string, _mode: string, work: (db: IDBObjectStore) => void) => {
    last = 0;
    work(store);
    await Promise.resolve();
    written.push(last);
  };
  const fail = () => assert.fail('storage');
  const first = recordProbeRun('workbuddy', ['one'], ['m'], fail, persist);
  const next = recordProbeRun('workbuddy', ['two'], ['m'], fail, persist);
  for (let i = 0; i < 35; i++) next.add(probeCell('two', 'm' + i));
  await next.finish();
  assert.deepEqual(written, [0, 0, 16, 16, 3]);
  first.add(probeCell('one', 'm'));
  await first.finish();
  assert.equal(values.has('one,m'), false);
  assert.equal(values.has('two,m34'), true);
});

test('failed probe history writes report the error while later batches can still run', async () => {
  let failures = 0;
  const run = recordProbeRun('codebuddy_cn', ['a'], ['m'], () => { failures++; },
    async () => { throw new Error('disk'); });
  run.add(probeCell('a', 'm'));
  await run.finish();
  assert.equal(failures, 2);
});
