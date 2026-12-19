import assert from 'node:assert/strict';
import test from 'node:test';

import { createResetCreditLoader } from '../src/utils/codexResetCreditLoader';
import type { CodexResetCreditsSnapshot } from '../src/types/codex';

const snapshot = (available_count: number): CodexResetCreditsSnapshot => ({
  available_count,
  credits: [],
});

async function flush() {
  await Promise.resolve();
  await Promise.resolve();
}

test('invalidating an in-flight refresh isolates its response from the next generation', async () => {
  let clock = 1_800_000_000_000;
  let nextTimer = 0;
  const timers = new Map<number, () => void>();
  const stored = new Map<string, string>();
  const pending: Array<(value: CodexResetCreditsSnapshot) => void> = [];
  const loader = createResetCreditLoader(
    () => new Promise(resolve => pending.push(resolve)),
    {
      now: () => clock,
      random: () => 0,
      storage: {
        getItem: key => stored.get(key) ?? null,
        setItem: (key, value) => stored.set(key, value),
        removeItem: key => stored.delete(key),
      },
      setTimer: callback => {
        const id = ++nextTimer;
        timers.set(id, callback);
        return id as unknown as ReturnType<typeof setTimeout>;
      },
      clearTimer: timer => timers.delete(timer as unknown as number),
    },
  );

  const oldPromise = loader.load('account', 1, true);
  for (const callback of [...timers.values()]) callback();
  await flush();
  assert.equal(pending.length, 1);

  loader.invalidate('account');
  const newPromise = loader.load('account', 1, true);
  assert.notEqual(newPromise, oldPromise);
  for (const callback of [...timers.values()]) callback();
  assert.equal(pending.length, 1, 'an invalidated request must not run in parallel with its replacement');

  pending[0](snapshot(1));
  await flush();
  for (const callback of [...timers.values()]) callback();
  await flush();
  assert.equal(pending.length, 2);

  pending[1](snapshot(2));
  assert.deepEqual(await oldPromise, snapshot(1));
  assert.deepEqual(await newPromise, snapshot(2));
  assert.deepEqual(loader.peek('account', 1), snapshot(2));
  assert.equal(JSON.parse(stored.get('cockpit.codex.reset-expiry.v1.account')!).snapshot.available_count, 2);
  clock += 1;
});

test('invalidating a queued refresh rejects only the obsolete promise', async () => {
  const timers = new Map<number, () => void>();
  let nextTimer = 0;
  const loader = createResetCreditLoader(async () => snapshot(1), {
    random: () => 0,
    setTimer: callback => {
      const id = ++nextTimer;
      timers.set(id, callback);
      return id as unknown as ReturnType<typeof setTimeout>;
    },
    clearTimer: timer => timers.delete(timer as unknown as number),
  });
  const obsolete = loader.load('account', 1, true);
  loader.invalidate('account');
  await assert.rejects(obsolete, /invalidated/);
  const current = loader.load('account', 1, true);
  for (const callback of [...timers.values()]) callback();
  assert.deepEqual(await current, snapshot(1));
});
