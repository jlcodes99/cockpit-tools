import assert from 'node:assert/strict';
import { test, type TestContext } from 'node:test';
import { setImmediate as settle } from 'node:timers/promises';
import { emit } from '@tauri-apps/api/event';
import { clearMocks, mockIPC, mockWindows } from '@tauri-apps/api/mocks';
import {
  isMainWindowContentVisible,
  subscribeMainWindowContentVisibility,
  subscribeVisibleInterval,
} from './mainWindowContentVisibility';

const EVENT = 'main-window-content-visibility';

function setup(t: TestContext, platform: string, isShown: boolean | Promise<boolean> = true) {
  const page = Object.assign(new EventTarget(), { hidden: false });
  const globals = {
    window: { crypto: globalThis.crypto, setInterval, clearInterval },
    document: page,
    navigator: { platform },
    isTauri: true,
  };
  const originals = new Map<string, PropertyDescriptor | undefined>();
  for (const [key, value] of Object.entries(globals)) {
    originals.set(key, Object.getOwnPropertyDescriptor(globalThis, key));
    Object.defineProperty(globalThis, key, { configurable: true, value });
  }

  const windowsQuery = t.mock.fn((command: string) => {
    if (command === 'plugin:window|is_visible') return isShown;
    if (command === 'plugin:window|is_minimized') return false;
    assert.fail(`Unexpected command: ${command}`);
  });
  mockIPC(windowsQuery, { shouldMockEvents: true });
  mockWindows('main');
  assert.ok('__TAURI_INTERNALS__' in window);
  const ipc = window.__TAURI_INTERNALS__ as { invoke: typeof import('@tauri-apps/api/core').invoke };
  const invoke = t.mock.method(ipc, 'invoke');
  const unregister = t.mock.method(window.__TAURI_EVENT_PLUGIN_INTERNALS__, 'unregisterListener');
  const subscriptions: Array<() => void> = [];
  t.after(async () => {
    for (const unsubscribe of subscriptions) unsubscribe();
    await settle();
    clearMocks();
    for (const [key, descriptor] of originals) {
      if (descriptor) Object.defineProperty(globalThis, key, descriptor);
      else Reflect.deleteProperty(globalThis, key);
    }
  });
  return {
    windowsQuery,
    invoke,
    unregister,
    subscribe(listener: () => void) {
      const unsubscribe = subscribeMainWindowContentVisibility(listener);
      subscriptions.push(unsubscribe);
      return unsubscribe;
    },
    setDocumentHidden(hidden: boolean) {
      page.hidden = hidden;
      page.dispatchEvent(new Event('visibilitychange'));
    },
  };
}

test('other platforms use only document visibility and publish changes', async (t) => {
  const view = setup(t, 'MacIntel');
  const observed: boolean[] = [];
  view.subscribe(() => observed.push(isMainWindowContentVisible()));
  assert.equal(isMainWindowContentVisible(), true);
  view.setDocumentHidden(true);
  view.setDocumentHidden(true);
  view.setDocumentHidden(false);

  assert.deepEqual(observed, [false, true]);
  assert.equal(view.invoke.mock.callCount(), 0);
});

test('a Windows window hidden at startup coalesces duplicate updates until restored', async (t) => {
  const view = setup(t, 'Win32', false);
  const keepListening = t.mock.fn();
  const unsubscribe = view.subscribe(keepListening);
  const observed = t.mock.fn(() => isMainWindowContentVisible());
  const unsubscribeLast = view.subscribe(observed);
  assert.equal(isMainWindowContentVisible(), false);
  await settle();

  const [listenCommand, listenArgs] = view.invoke.mock.calls[0].arguments;
  assert.equal(listenCommand, 'plugin:event|listen');
  assert.ok(listenArgs && 'target' in listenArgs);
  assert.deepEqual(listenArgs.target, { kind: 'WebviewWindow', label: 'main' });
  assert.equal(view.windowsQuery.mock.callCount(), 2);
  assert.equal(isMainWindowContentVisible(), false);
  await emit(EVENT, false);
  assert.equal(observed.mock.callCount(), 0);
  unsubscribe();
  await emit(EVENT, true);
  await emit(EVENT, true);
  assert.equal(observed.mock.callCount(), 1);
  assert.equal(observed.mock.calls[0].result, true);
  assert.equal(keepListening.mock.callCount(), 0);
  unsubscribeLast();
  await settle();
  assert.equal(view.unregister.mock.callCount(), 1);
});

test('an event received while reading Windows visibility takes precedence over the snapshot', async (t) => {
  let finishSnapshot!: (visible: boolean) => void;
  const isShown = new Promise<boolean>((resolve) => { finishSnapshot = resolve; });
  const view = setup(t, 'Win32', isShown);
  const observed: boolean[] = [];
  view.subscribe(() => observed.push(isMainWindowContentVisible()));
  await settle();
  assert.equal(view.windowsQuery.mock.callCount(), 2);

  await emit(EVENT, true);
  await emit(EVENT, false);
  finishSnapshot(true);
  await settle();
  assert.deepEqual(observed, [true, false]);
  assert.equal(isMainWindowContentVisible(), false);

  view.setDocumentHidden(true);
  await emit(EVENT, true);
  assert.equal(isMainWindowContentVisible(), false);
  view.setDocumentHidden(false);
  assert.deepEqual(observed, [true, false, true]);
});

test('status polls wait for native visibility and never add a second read on restore', async (t) => {
  t.mock.timers.enable({ apis: ['setInterval'] });
  const view = setup(t, 'Win32', false);
  const poll = t.mock.fn();
  const stop = subscribeVisibleInterval(poll, 750);
  t.after(stop);
  await settle();
  t.mock.timers.tick(3_000);
  assert.equal(poll.mock.callCount(), 0);
  await emit(EVENT, true);
  await emit(EVENT, true);
  t.mock.timers.tick(749);
  assert.equal(poll.mock.callCount(), 0);
  t.mock.timers.tick(1);
  assert.equal(poll.mock.callCount(), 1);
  view.setDocumentHidden(true);
  await emit(EVENT, false);
  view.setDocumentHidden(false);
  t.mock.timers.tick(3_000);
  assert.equal(poll.mock.callCount(), 1);
  await emit(EVENT, true);
  t.mock.timers.tick(750);
  assert.equal(poll.mock.callCount(), 2);
  stop();
  t.mock.timers.tick(750);
  assert.equal(poll.mock.callCount(), 2);
});

test('a batch cannot start another usage query after hide, restore or disposal', async (t) => {
  t.mock.timers.enable({ apis: ['setInterval'] });
  const view = setup(t, 'Win32');
  const batches: Array<() => boolean> = [];
  const stop = subscribeVisibleInterval((canContinue) => batches.push(canContinue), 30_000);
  t.after(stop);
  await settle();
  t.mock.timers.tick(30_000);
  assert.equal(batches.length, 1);
  assert.equal(batches[0](), true);
  await emit(EVENT, false);
  assert.equal(batches[0](), false);
  t.mock.timers.tick(60_000);
  assert.equal(batches.length, 1);
  await emit(EVENT, true);
  assert.equal(batches[0](), false);
  t.mock.timers.tick(30_000);
  assert.equal(batches.length, 2);
  assert.equal(batches[1](), true);
  view.setDocumentHidden(true);
  assert.equal(batches[1](), false);
  view.setDocumentHidden(false);
  t.mock.timers.tick(30_000);
  assert.equal(batches.length, 3);
  stop();
  assert.equal(batches[2](), false);
});
