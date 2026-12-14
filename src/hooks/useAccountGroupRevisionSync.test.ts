import assert from 'node:assert/strict';
import test, { type TestContext } from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';
import * as revisionSync from '../utils/accountGroupRevisionSync';

function mount(t: TestContext, shown: boolean, read?: () => Promise<number>) {
  t.mock.timers.enable({ apis: ['setInterval'] });
  let visible = shown;
  let revision = 6;
  let reads = 0;
  let reloads = 0;
  const listeners = new Set<() => void>();
  const intervals = new Set<ReturnType<typeof setInterval>>();
  const window = Object.assign(new EventTarget(), {
    setInterval(callback: () => void, delay: number) {
      const timer = setInterval(callback, delay);
      intervals.add(timer);
      return timer;
    },
    clearInterval(timer: ReturnType<typeof setInterval>) {
      intervals.delete(timer);
      clearInterval(timer);
    },
  });
  const harness = loadHookModule(new URL('./useAccountGroupRevisionSync.ts', import.meta.url), {
    '@tauri-apps/api/core': {
      async invoke(command: string, args: { platform: string }) {
        assert.equal(command, 'load_account_group_snapshot');
        assert.equal(args.platform, 'codex');
        reads++;
        return { revision: await (read ? read() : Promise.resolve(revision)) };
      },
    },
    '../utils/accountGroupRevisionSync': revisionSync,
    '../utils/mainWindowContentVisibility': {
      isMainWindowContentVisible: () => visible,
      subscribeMainWindowContentVisibility(listener: () => void) {
        listeners.add(listener);
        return () => listeners.delete(listener);
      },
    },
  }, { window });
  const reload = async () => { reloads++; };
  harness.render(() => harness.exports.useAccountGroupRevisionSync('codex', reload));
  t.after(() => harness.unmount());
  return {
    counts: () => ({ reads, reloads, timers: intervals.size, listeners: listeners.size }),
    changeRevision(next: number) { revision = next; },
    visibility(next: boolean) { visible = next; for (const listener of listeners) listener(); },
    focus() { window.dispatchEvent(new Event('focus')); },
    unmount() { harness.unmount(); },
    async advance(ms: number) { t.mock.timers.tick(ms); await settlePromises(); },
  };
}

test('visible Codex page picks up an external group change without quota refresh', async (t) => {
  const page = mount(t, true);
  await settlePromises();
  assert.deepEqual(page.counts(), { reads: 1, reloads: 1, timers: 1, listeners: 1 });
  await page.advance(5_000);
  assert.equal(page.counts().reloads, 1);
  page.changeRevision(12);
  await page.advance(5_000);
  assert.equal(page.counts().reloads, 2);
  page.changeRevision(13);
  page.focus();
  await settlePromises();
  assert.equal(page.counts().reloads, 3);
});

test('hidden or minimized window stops polling and restoration immediately synchronizes', async (t) => {
  const page = mount(t, false);
  page.focus();
  await page.advance(10_000);
  assert.deepEqual(page.counts(), { reads: 0, reloads: 0, timers: 0, listeners: 1 });
  page.visibility(true);
  await settlePromises();
  assert.equal(page.counts().reloads, 1);
  page.visibility(false);
  page.changeRevision(12);
  page.focus();
  await page.advance(10_000);
  assert.equal(page.counts().reads, 1);
  assert.equal(page.counts().timers, 0);
  page.visibility(true);
  await settlePromises();
  assert.equal(page.counts().reloads, 2);
  assert.equal(page.counts().timers, 1);
});

test('unmount removes timers and listeners and ignores late IPC completion', async (t) => {
  const pending = deferred<number>();
  const page = mount(t, true, () => pending.promise);
  page.unmount();
  pending.resolve(12);
  await settlePromises();
  page.focus();
  page.visibility(true);
  await page.advance(10_000);
  assert.deepEqual(page.counts(), { reads: 1, reloads: 0, timers: 0, listeners: 0 });
});

test('hiding ignores an in-flight snapshot and cancels a queued focus refresh', async (t) => {
  const pending = deferred<number>();
  let reads = 0;
  const page = mount(t, true, () => ++reads === 1 ? pending.promise : Promise.resolve(12));
  page.focus();
  page.visibility(false);
  pending.resolve(6);
  await settlePromises();
  assert.deepEqual(page.counts(), { reads: 1, reloads: 0, timers: 0, listeners: 1 });
  page.visibility(true);
  await settlePromises();
  assert.deepEqual(page.counts(), { reads: 2, reloads: 1, timers: 1, listeners: 1 });
});
