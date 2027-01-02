import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';
import type { WorkbuddyCliCreditRow, WorkbuddyCliCredits } from '../types/codexLocalAccess';

const a = 'workbuddy-oauth:first';
const b = 'workbuddy-oauth:second';
const row = (memberId: string, funds: number, time: number): WorkbuddyCliCreditRow => ({
  memberId,
  credits: { remaining: funds, expiring24h: 1, nextExpiryAt: time + 5000, updatedAt: time,
    stale: false, refreshing: false, error: null },
});

function fixture() {
  const initial = deferred<WorkbuddyCliCreditRow[]>();
  let listener!: (event: { payload: WorkbuddyCliCreditRow }) => void;
  let stops = 0;
  const calls: string[] = [];
  const requests = [deferred<WorkbuddyCliCreditRow>(), deferred<WorkbuddyCliCreditRow>()];
  const view = loadHookModule(new URL('./useWorkbuddyCliCredits.ts', import.meta.url), {
    '@tauri-apps/api/core': {
      invoke: (cmd: string, args?: { memberId: string }) => {
        if (cmd === 'get_workbuddy_cli_credit_status') return initial.promise;
        assert.equal(cmd, 'refresh_workbuddy_cli_credits');
        calls.push(args!.memberId);
        return requests[calls.length - 1].promise;
      },
    },
    '../utils/tauriEventListener': {
      listenSafely: async (event: string, handler: typeof listener) => {
        assert.equal(event, 'workbuddy-cli-credits-updated');
        listener = handler;
        return () => { stops++; };
      },
    },
  });
  let members: WorkbuddyCliCreditRow[] | undefined;
  view.render(() => view.exports.useWorkbuddyCliCredits(members));
  return {
    initial, calls, requests, view, stops: () => stops,
    service: (...next: WorkbuddyCliCreditRow[]) => { members = next; view.flush(); },
    send: (payload: WorkbuddyCliCreditRow) => listener({ payload }),
    read: (id: string, seed?: WorkbuddyCliCredits) => view.flush().lookup(id, seed) as WorkbuddyCliCredits | undefined,
    refresh: (id: string) => {
      const ui = view.flush();
      return ui.refresh(id, ui.lookup(id)) as Promise<void>;
    },
  };
}

test('a newer login list snapshot takes precedence over an older observation for the same member', async () => {
  const f = fixture();
  const old = row(a, 32, 100);
  f.initial.resolve([{ memberId: a, credits: { ...old.credits, revision: 4 } }]);
  await settlePromises();
  const changed = { ...old.credits, revision: 5, error: 'identity_unverified' };
  assert.equal(f.read(a, changed)?.remaining, null);
  f.send({ memberId: a, credits: { ...old.credits, revision: 6, remaining: 24 } });
  assert.equal(f.read(a, changed)?.remaining, 24);
  f.view.unmount();
});

test('CLI credit events are isolated by member and outrank an earlier snapshot or late manual result', async () => {
  const f = fixture();
  await settlePromises();
  f.send(row(a, 0, 200));
  f.initial.resolve([row(a, 99, 100), row(b, 12.5, 100)]);
  await settlePromises();
  assert.equal(f.read(a)?.remaining, 0);
  assert.equal(f.read(b)?.remaining, 12.5);
  assert.equal(f.read('other'), undefined);
  const operation = f.refresh(b);
  await f.refresh(b);
  assert.deepEqual(f.calls, [b]);
  assert.ok(f.read(b)?.refreshing);
  assert.equal(f.read(a)?.refreshing, false);
  f.send(row(b, 7.2, 201));
  f.requests[0].resolve(row(b, 6.2, 200));
  await operation;
  assert.equal(f.read(b)?.remaining, 7.2);
  assert.equal(f.read(b)?.refreshing, false);
  assert.equal(f.read(b, row(b, 19, 100).credits)?.remaining, 7.2);
  f.service(row(b, 8, 301));
  assert.equal(f.read(b)?.remaining, 8);
  f.view.unmount();
  assert.equal(f.stops(), 1);
});

test('CLI refresh failure or a wrong member response retains the prior timestamp without exposing details', async () => {
  const f = fixture();
  f.initial.resolve([row(a, 22, 100)]);
  await settlePromises();
  const first = f.refresh(a);
  f.requests[0].reject(new Error('X:/private/profiles/example'));
  await first;
  assert.equal(f.read(a)?.remaining, 22);
  assert.equal(f.read(a)?.updatedAt, 100);
  assert.equal(f.read(a)?.error, 'quota_unavailable');
  assert.equal(f.read(a)?.stale, true);
  const next = f.refresh(a);
  f.requests[1].resolve(row(b, 99, 200));
  await next;
  assert.equal(f.read(a)?.remaining, 22);
  assert.equal(f.read(a)?.refreshing, false);
  assert.equal(f.read(b), undefined);
  f.view.unmount();
});

test('changed service snapshots update stale and expiry without losing an event to an unchanged poll', async () => {
  const f = fixture();
  const initial = row(a, 10, 101);
  f.service(initial);
  f.initial.resolve([initial]);
  await settlePromises();
  const failed = { memberId: a, credits: { ...initial.credits, stale: true, error: 'timeout' } };
  f.send(failed);
  f.service({ ...initial });
  assert.equal(f.read(a)?.error, 'timeout');
  f.service(failed);
  const running = f.refresh(a);
  f.service({ memberId: a, credits: { ...initial.credits, stale: true, error: null, expiring24h: null } });
  f.requests[0].resolve(initial);
  await running;
  assert.equal(f.read(a)?.stale, true);
  assert.equal(f.read(a)?.expiring24h, null);
  f.service(row(a, 42, 202));
  assert.equal(f.read(a)?.remaining, 42);
  assert.equal(f.read(a)?.stale, false);
  f.service({ memberId: a, credits: { ...initial.credits, updatedAt: null, error: 'identity_unverified' } });
  assert.equal(f.read(a)?.remaining, null);
  f.service(row(a, 15, 303));
  assert.equal(f.read(a)?.remaining, 15);
  f.view.unmount();
});

test('identity changes clear old values even when the API panel still has the last successful snapshot', async () => {
  const f = fixture();
  const old = row(a, 222.5, 202);
  f.initial.resolve([old]);
  await settlePromises();
  const task = f.refresh(a);
  f.send({ memberId: a, credits: { ...old.credits, groups: [{ kind: 'benefit', remaining: 7, total: 12, resetAtMs: null, expiresAtMs: null }], error: 'identity_mismatch', updatedAt: null } });
  f.requests[0].resolve(old);
  await task;
  assert.equal(f.read(a, old.credits)?.remaining, null);
  assert.equal(f.read(a, old.credits)?.groups?.length, 0);
  assert.equal(f.read(a, old.credits)?.nextExpiryAt, null);
  assert.equal(f.read(a, old.credits)?.updatedAt, null);
  f.send(row(a, 11, 303));
  assert.equal(f.read(a, old.credits)?.remaining, 11);
  f.view.unmount();
});

test('no CLI binding leaves the desktop account UI alone and StrictMode detaches listeners', async () => {
  const f = fixture();
  f.view.replayEffects();
  f.initial.resolve([]);
  await settlePromises();
  assert.equal(f.read(a), undefined);
  assert.equal(f.calls.length, 0);
  f.view.unmount();
  assert.equal(f.stops(), 2);
});

test('queue, execution and completion share one revision order even when the last balance time is unchanged', async () => {
  const f = fixture();
  const next = (revision: number, changes: Partial<WorkbuddyCliCredits> = {}) => ({
    memberId: a, credits: { ...row(a, 1800, 1234).credits, revision, queued: false, ...changes },
  });
  f.service(next(1));
  const first = f.refresh(a);
  const queued = next(2, { queued: true, refreshing: true });
  f.send(queued);
  f.initial.resolve([next(1, { error: 'busy' })]);
  await settlePromises();
  assert.equal(f.read(a)?.queued, true);
  await f.refresh(a);
  assert.equal(f.calls.length, 1);
  f.service(next(3, { refreshing: true }));
  f.send(queued);
  assert.equal(f.read(a)?.queued, false);
  assert.equal(f.read(a)?.refreshing, true);
  f.send(next(4, { error: 'queue_timeout' }));
  assert.equal(f.read(a)?.refreshing, false);
  assert.equal(f.read(a)?.stale, false);
  assert.equal(f.read(a)?.remaining, 1800);
  const retry = f.refresh(a);
  assert.equal(f.calls.length, 2);
  f.send(next(5, { queued: true, refreshing: true }));
  f.requests[0].resolve(next(4, { error: 'queue_timeout' }));
  await first;
  assert.equal(f.read(a)?.queued, true);
  f.send(next(6, { refreshing: true }));
  f.requests[1].resolve(next(7, { remaining: 1799.05, updatedAt: 1235 }));
  await retry;
  f.service(next(4, { error: 'queue_timeout' }));
  f.send(next(6, { refreshing: true }));
  assert.equal(f.read(a)?.error, null);
  assert.equal(f.read(a)?.remaining, 1799.05);
  assert.equal(f.read(a)?.refreshing, false);
  assert.equal(f.read(a)?.queued, false);
  f.view.unmount();
});

test('two consumers subscribe once, share updates and reject a delayed pre-logout observation', async () => {
  const snapshots = deferred<WorkbuddyCliCreditRow[]>();
  let listener!: (event: { payload: WorkbuddyCliCreditRow }) => void;
  let subscriptions = 0;
  let reads = 0;
  let stops = 0;
  const view = loadHookModule(new URL('./useWorkbuddyCliCredits.ts', import.meta.url), {
    '@tauri-apps/api/core': { invoke: async () => { reads++; return snapshots.promise; } },
    '../utils/tauriEventListener': {
      listenSafely: async (_: string, cb: typeof listener) => {
        listener = cb;
        subscriptions++;
        return () => { stops++; };
      },
    },
  });
  const seed = { ...row(a, 10, 10), credits: { ...row(a, 10, 10).credits, revision: 1 } };
  view.render(() => [view.exports.useWorkbuddyCliCredits(), view.exports.useWorkbuddyCliCredits([seed])]);
  await settlePromises();
  assert.equal(subscriptions, 1);
  assert.equal(reads, 1);
  listener({ payload: { memberId: a, credits: { ...seed.credits, revision: 3, remaining: null, updatedAt: null, error: 'identity_mismatch' } } });
  snapshots.resolve([seed]);
  await settlePromises();
  listener({ payload: { memberId: a, credits: { ...seed.credits, revision: 2 } } });
  for (const subscriber of view.flush()) {
    assert.equal(subscriber.lookup(a)?.remaining, null);
    assert.equal(subscriber.lookup(a)?.error, 'identity_mismatch');
  }
  view.unmount();
  assert.equal(stops, 1);
});

test('a newer command reply clears an intervening warning but a later old snapshot cannot revive it', async () => {
  const f = fixture();
  const base = row(a, 3, 102);
  f.initial.resolve([{ ...base, credits: { ...base.credits, revision: 1 } }]);
  await settlePromises();
  const action = f.refresh(a);
  const timeout = { memberId: a, credits: { ...base.credits, revision: 2, error: 'queue_timeout' } };
  f.send(timeout);
  f.requests[0].resolve({ memberId: a, credits: { ...base.credits, revision: 3, remaining: 2.5 } });
  await action;
  f.service(timeout);
  assert.equal(f.read(a)?.remaining, 2.5);
  assert.equal(f.read(a)?.error, null);
  f.view.unmount();
});
