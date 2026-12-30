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
  f.send({ memberId: a, credits: { ...old.credits, error: 'identity_mismatch', updatedAt: null } });
  f.requests[0].resolve(old);
  await task;
  assert.equal(f.read(a, old.credits)?.remaining, null);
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
