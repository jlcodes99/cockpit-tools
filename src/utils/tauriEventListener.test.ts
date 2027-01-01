import assert from 'node:assert/strict';
import test from 'node:test';
import { setImmediate as settle } from 'node:timers/promises';
import { subscribeTauriEvent } from './tauriEventListener';

test('late registrations never deliver to a disposed page and are released exactly once', async (t) => {
  const original = Object.getOwnPropertyDescriptor(globalThis, 'window');
  t.after(() => {
    if (original) Object.defineProperty(globalThis, 'window', original);
    else Reflect.deleteProperty(globalThis, 'window');
  });
  const listeners = new Map<number, () => void>();
  let next = 0;
  let removed = 0;
  let delivered = 0;
  Object.defineProperty(globalThis, 'window', { configurable: true, value: {
    __TAURI_INTERNALS__: {
      transformCallback(fn: () => void) { listeners.set(++next, fn); return next; },
      async invoke(command: string, args: { handler?: number }) {
        if (command === 'plugin:event|listen') return args.handler;
        assert.equal(command, 'plugin:event|unlisten');
      },
    },
    __TAURI_EVENT_PLUGIN_INTERNALS__: {
      unregisterListener(_event: string, id: number) {
        removed++;
        assert.ok(listeners.delete(id));
      },
    },
  } });
  for (let i = 0; i < 1000; i++) {
    const stop = subscribeTauriEvent('accounts:refresh', () => { delivered++; });
    stop();
    stop();
  }
  const active = subscribeTauriEvent('accounts:refresh', () => { delivered++; });
  for (const handler of listeners.values()) handler();
  assert.equal(delivered, 1);
  await settle();
  assert.equal(listeners.size, 1);
  assert.equal(removed, 1000);
  active();
  assert.equal(listeners.size, 0);
});
