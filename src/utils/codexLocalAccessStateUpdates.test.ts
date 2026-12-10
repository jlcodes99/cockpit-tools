import assert from 'node:assert/strict';
import { setImmediate as settle } from 'node:timers/promises';
import { test, type TestContext } from 'node:test';
import { emit } from '@tauri-apps/api/event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { subscribeCodexLocalAccessStateUpdates } from './codexLocalAccessStateUpdates';

const STATE_UPDATED = 'codex-local-access-state-updated';

async function setup(t: TestContext, refresh: () => Promise<unknown>, hidden = false) {
  const browser = Object.assign(new EventTarget(), { crypto: globalThis.crypto });
  const page = Object.assign(new EventTarget(), { hidden });
  Object.defineProperty(globalThis, 'window', { configurable: true, value: browser });
  Object.defineProperty(globalThis, 'document', { configurable: true, value: page });
  mockIPC((command) => assert.fail(`Unexpected command: ${command}`), { shouldMockEvents: true });
  const unregisterNative = t.mock.method(window.__TAURI_EVENT_PLUGIN_INTERNALS__, 'unregisterListener');

  const unsubscribe = subscribeCodexLocalAccessStateUpdates(refresh);
  t.after(async () => {
    unsubscribe();
    await settle();
    clearMocks();
    Reflect.deleteProperty(globalThis, 'document');
    Reflect.deleteProperty(globalThis, 'window');
  });
  await settle();

  return {
    notifyWindow: () => browser.dispatchEvent(new Event(STATE_UPDATED)),
    notifyNative: () => emit(STATE_UPDATED),
    setHidden(next: boolean) {
      page.hidden = next;
      page.dispatchEvent(new Event('visibilitychange'));
    },
    unsubscribe,
    unregisterNative,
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
  const view = await setup(t, refresh, true);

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
  const view = await setup(t, refresh, true);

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
