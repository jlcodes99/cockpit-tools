import test from 'node:test';
import assert from 'node:assert/strict';
import { createAccountGroupRevisionSync } from './accountGroupRevisionSync';

const unexpectedError = (error: unknown): never => { throw error; };

test('external group revision refreshes once, unchanged snapshots do not reload', async () => {
  let revision = 6;
  let reloads = 0;
  const sync = createAccountGroupRevisionSync(async () => revision, async () => { reloads++; }, unexpectedError);
  await sync.check();
  await sync.check();
  assert.equal(reloads, 1);
  revision = 12;
  await sync.check();
  assert.equal(reloads, 2);
});

test('focus during an outstanding read coalesces and checks again for changes', async () => {
  let release!: (revision: number) => void;
  let reads = 0;
  let reloads = 0;
  const sync = createAccountGroupRevisionSync(
    () => ++reads === 1 ? new Promise(resolve => { release = resolve; }) : Promise.resolve(12),
    async () => { reloads++; }, unexpectedError,
  );
  const pending = sync.check();
  void sync.check();
  void sync.check();
  assert.equal(reads, 1);
  release(6);
  await pending;
  assert.equal(reads, 2);
  assert.equal(reloads, 2);
});

test('failed group reload is retried at the same revision', async () => {
  let attempts = 0;
  const errors: unknown[] = [];
  const sync = createAccountGroupRevisionSync(async () => 12, async () => {
    if (++attempts === 1) throw new Error('temporary storage error');
  }, error => errors.push(error));
  await sync.check();
  await sync.check();
  assert.equal(attempts, 2);
  assert.equal(errors.length, 1);
});

test('read error keeps the previous groups and a later check recovers', async () => {
  let attempts = 0;
  let reloads = 0;
  const errors: unknown[] = [];
  const sync = createAccountGroupRevisionSync(async () => {
    if (++attempts === 1) throw new Error('temporary read error');
    return 12;
  }, async () => { reloads++; }, error => errors.push(error));
  await sync.check();
  assert.equal(reloads, 0);
  await sync.check();
  assert.equal(reloads, 1);
  assert.equal(errors.length, 1);
});

test('disposal ignores an outstanding read and further checks', async () => {
  let release!: (revision: number) => void;
  let reads = 0;
  let reloads = 0;
  const sync = createAccountGroupRevisionSync(() => {
    reads++;
    return new Promise(resolve => { release = resolve; });
  }, async () => { reloads++; }, unexpectedError);
  const pending = sync.check();
  sync.dispose();
  release(12);
  await pending;
  await sync.check();
  assert.equal(reads, 1);
  assert.equal(reloads, 0);
});

test('invalid revisions cannot replace the displayed groups', async () => {
  let reloads = 0;
  const errors: unknown[] = [];
  for (const revision of [-1, NaN, 1.5]) {
    const sync = createAccountGroupRevisionSync(async () => revision,
      async () => { reloads++; }, error => errors.push(error));
    await sync.check();
  }
  assert.equal(reloads, 0);
  assert.equal(errors.length, 3);
});
