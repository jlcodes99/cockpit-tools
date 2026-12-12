import assert from 'node:assert/strict';
import { setImmediate as settle } from 'node:timers/promises';
import { test, type TestContext } from 'node:test';
import { emit } from '@tauri-apps/api/event';
import { clearMocks, mockIPC, mockWindows } from '@tauri-apps/api/mocks';
import { subscribeCodexLocalAccessStateUpdates } from './codexLocalAccessStateUpdates';

const STATE_UPDATED = 'codex-local-access-state-updated';
const WINDOW_VISIBILITY = 'main-window-content-visibility';
const POLL_INTERVAL_MS = 60_000;

async function setup(
  t: TestContext,
  refresh: () => Promise<unknown>,
  { hidden = false, poll, windows = false }: {
    hidden?: boolean;
    poll?: () => Promise<unknown>;
    windows?: boolean;
  } = {},
) {
  const intervals = new Set<ReturnType<typeof setInterval>>();
  const browser = Object.assign(new EventTarget(), {
    crypto: globalThis.crypto,
    setInterval(callback: () => void, interval: number) {
      const timer = setInterval(callback, interval);
      intervals.add(timer);
      return timer;
    },
    clearInterval(timer: ReturnType<typeof setInterval>) {
      clearInterval(timer);
      intervals.delete(timer);
    },
  });
  const page = Object.assign(new EventTarget(), { hidden });
  Object.defineProperty(globalThis, 'window', { configurable: true, value: browser });
  Object.defineProperty(globalThis, 'document', { configurable: true, value: page });
  const originalNavigator = Object.getOwnPropertyDescriptor(globalThis, 'navigator');
  const originalIsTauri = Object.getOwnPropertyDescriptor(globalThis, 'isTauri');
  if (windows) {
    Object.defineProperty(globalThis, 'navigator', { configurable: true, value: { platform: 'Win32' } });
    Object.defineProperty(globalThis, 'isTauri', { configurable: true, value: true });
    mockWindows('main');
  }
  mockIPC((command) => {
    if (windows && command === 'plugin:window|is_visible') return false;
    if (windows && command === 'plugin:window|is_minimized') return false;
    assert.fail(`Unexpected command: ${command}`);
  }, { shouldMockEvents: true });
  const unregisterNative = t.mock.method(window.__TAURI_EVENT_PLUGIN_INTERNALS__, 'unregisterListener');

  const unsubscribe = subscribeCodexLocalAccessStateUpdates(refresh, poll);
  t.after(async () => {
    unsubscribe();
    await settle();
    clearMocks();
    Reflect.deleteProperty(globalThis, 'document');
    Reflect.deleteProperty(globalThis, 'window');
    if (originalNavigator) Object.defineProperty(globalThis, 'navigator', originalNavigator);
    else Reflect.deleteProperty(globalThis, 'navigator');
    if (originalIsTauri) Object.defineProperty(globalThis, 'isTauri', originalIsTauri);
    else Reflect.deleteProperty(globalThis, 'isTauri');
  });
  await settle();

  return {
    notifyWindow: () => browser.dispatchEvent(new Event(STATE_UPDATED)),
    notifyNative: () => emit(STATE_UPDATED),
    setNativeVisible: (visible: boolean) => emit(WINDOW_VISIBILITY, visible),
    setHidden(next: boolean) {
      page.hidden = next;
      page.dispatchEvent(new Event('visibilitychange'));
    },
    unsubscribe,
    unregisterNative,
    intervals,
  };
}

test('visible service updates refresh immediately and a clean restore does no extra read', async (t) => {
  const refresh = t.mock.fn(async () => {});
  const view = await setup(t, refresh);

  assert.equal(refresh.mock.callCount(), 0);
  view.notifyWindow();
  assert.equal(refresh.mock.callCount(), 1);
  await view.notifyNative();
  assert.equal(refresh.mock.callCount(), 2);

  view.setHidden(true);
  view.setHidden(false);
  await settle();
  assert.equal(refresh.mock.callCount(), 2);
});

test('native and window notifications received while hidden coalesce on restore', async (t) => {
  const refresh = t.mock.fn(async () => {});
  const view = await setup(t, refresh, { hidden: true });

  view.notifyWindow();
  await view.notifyNative();
  view.notifyWindow();
  await settle();
  assert.equal(refresh.mock.callCount(), 0);

  view.setHidden(false);
  await settle();
  assert.equal(refresh.mock.callCount(), 1);
  view.setHidden(true);
  view.setHidden(false);
  await settle();
  assert.equal(refresh.mock.callCount(), 1);
});

test('an in-flight read defers queued work through hide and restore without overlapping reads', async (t) => {
  let completeFirstRead!: () => void;
  const firstRead = new Promise<void>((resolve) => {
    completeFirstRead = resolve;
  });
  const refresh = t.mock.fn(() => firstRead);
  const view = await setup(t, refresh);

  view.notifyWindow();
  view.setHidden(true);
  await view.notifyNative();
  view.setHidden(false);
  await settle();
  assert.equal(refresh.mock.callCount(), 1);

  view.setHidden(true);
  completeFirstRead();
  await settle();
  assert.equal(refresh.mock.callCount(), 1);

  view.setHidden(false);
  await settle();
  assert.equal(refresh.mock.callCount(), 2);
});

test('unsubscribing discards pending notifications and detaches both event sources', async (t) => {
  const refresh = t.mock.fn(async () => {});
  const view = await setup(t, refresh, { hidden: true });

  view.notifyWindow();
  await view.notifyNative();
  view.unsubscribe();
  await settle();
  view.setHidden(false);
  view.notifyWindow();
  await settle();

  assert.equal(refresh.mock.callCount(), 0);
  assert.equal(view.unregisterNative.mock.callCount(), 1);
});

test('the optional minute poll pauses in a hidden document and refreshes once on restore', async (t) => {
  t.mock.timers.enable({ apis: ['setInterval'] });
  const refresh = t.mock.fn(async () => {});
  const poll = t.mock.fn(async () => {});
  const view = await setup(t, refresh, { poll });

  assert.equal(view.intervals.size, 1);
  assert.equal(poll.mock.callCount(), 0);
  t.mock.timers.tick(POLL_INTERVAL_MS);
  await settle();
  assert.equal(poll.mock.callCount(), 1);

  view.setHidden(true);
  assert.equal(view.intervals.size, 0);
  t.mock.timers.tick(2 * POLL_INTERVAL_MS);
  assert.equal(poll.mock.callCount(), 1);

  view.setHidden(false);
  view.setHidden(false);
  await settle();
  assert.equal(poll.mock.callCount(), 2);
  assert.equal(refresh.mock.callCount(), 0);
  t.mock.timers.tick(POLL_INTERVAL_MS - 1);
  assert.equal(poll.mock.callCount(), 2);
  t.mock.timers.tick(1);
  assert.equal(poll.mock.callCount(), 3);

  view.unsubscribe();
  assert.equal(view.intervals.size, 0);
  t.mock.timers.tick(POLL_INTERVAL_MS);
  assert.equal(poll.mock.callCount(), 3);
});

test('Windows native visibility pauses polling even while the document stays visible', async (t) => {
  t.mock.timers.enable({ apis: ['setInterval'] });
  const refresh = t.mock.fn(async () => {});
  const poll = t.mock.fn(async () => {});
  const view = await setup(t, refresh, { poll, windows: true });

  t.mock.timers.tick(2 * POLL_INTERVAL_MS);
  assert.equal(poll.mock.callCount(), 0);
  assert.equal(view.intervals.size, 0);
  await view.setNativeVisible(true);
  await view.setNativeVisible(true);
  assert.equal(poll.mock.callCount(), 1);
  assert.equal(view.intervals.size, 1);
  await view.setNativeVisible(false);
  t.mock.timers.tick(2 * POLL_INTERVAL_MS);
  assert.equal(poll.mock.callCount(), 1);
  assert.equal(view.intervals.size, 0);
});

test('a queued service update covers the restore when a poll was in flight before hiding', async (t) => {
  t.mock.timers.enable({ apis: ['setInterval'] });
  let finishPoll!: () => void;
  const pendingPoll = new Promise<void>((resolve) => { finishPoll = resolve; });
  const refresh = t.mock.fn(async () => {});
  const poll = t.mock.fn(() => pendingPoll);
  const view = await setup(t, refresh, { poll });

  t.mock.timers.tick(POLL_INTERVAL_MS);
  assert.equal(poll.mock.callCount(), 1);
  view.setHidden(true);
  await view.notifyNative();
  view.setHidden(false);
  await settle();
  assert.equal(poll.mock.callCount(), 1);
  assert.equal(refresh.mock.callCount(), 0);

  finishPoll();
  await settle();
  assert.equal(poll.mock.callCount(), 1);
  assert.equal(refresh.mock.callCount(), 1);
});
