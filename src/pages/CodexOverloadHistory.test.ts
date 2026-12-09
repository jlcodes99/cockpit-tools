import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';
import type { CodexOverloadAttempt } from '../services/codexLocalAccessService';

function createOverloadHarness({
  queryCodexOverloadCounts = async (..._args: unknown[]) => ({}),
  queryCodexOverloadAttempts = async (..._args: unknown[]): Promise<CodexOverloadAttempt[]> => [],
} = {}) {
  const document = Object.assign(new EventTarget(), { visibilityState: 'hidden' });
  const timers = new Map<number, () => void>();
  const visibility = new EventTarget();
  let nativeWindowVisible = true;
  let nextTimer = 0;
  const t = (key: string) => key;
  const harness = loadHookModule(new URL('./CodexOverloadHistory.tsx', import.meta.url), {
    '../services/codexLocalAccessService': { queryCodexOverloadCounts, queryCodexOverloadAttempts },
    '../utils/codexRequestDiagnostics': { formatRequestDiagnosticError: String },
    '../utils/mainWindowContentVisibility': {
      isMainWindowContentVisible: () => document.visibilityState === 'visible' && nativeWindowVisible,
      subscribeMainWindowContentVisibility: (callback: () => void) => {
        visibility.addEventListener('change', callback);
        return () => visibility.removeEventListener('change', callback);
      },
    },
    'react-i18next': { useTranslation: () => ({ t, i18n: { language: 'en' } }) },
  }, {
    document,
    window: {
      setInterval: (callback: () => void, delay: number) => {
        assert.equal(delay, 5_000);
        timers.set(++nextTimer, callback);
        return nextTimer;
      },
      clearInterval: (id: number) => timers.delete(id),
    },
  });
  return {
    ...harness,
    timers,
    setDocumentVisibility(visibilityState: 'hidden' | 'visible') {
      document.visibilityState = visibilityState;
      document.dispatchEvent(new Event('visibilitychange'));
      visibility.dispatchEvent(new Event('change'));
    },
    setNativeWindowVisibility(visible: boolean) {
      nativeWindowVisible = visible;
      visibility.dispatchEvent(new Event('change'));
    },
  };
}

test('overload counts wait for visibility and use the latest range after an in-flight read', async () => {
  const first = deferred<Record<string, number>>();
  const calls: unknown[][] = [];
  const harness = createOverloadHarness({
    queryCodexOverloadCounts: async (...args: unknown[]) => {
      calls.push(args);
      return calls.length === 1 ? first.promise : { latest: 2 };
    },
  });
  let active = true;
  let startAt = 10;
  harness.render(() => harness.exports.useCodexOverloadCounts(startAt, 100, active));
  assert.deepEqual(calls, []);
  assert.equal(harness.timers.size, 0);

  harness.setDocumentVisibility('visible');
  assert.deepEqual(calls, [[10, 100]]);
  harness.setDocumentVisibility('hidden');
  assert.equal(harness.timers.size, 0);
  harness.setDocumentVisibility('visible');
  startAt = 20;
  harness.flush();
  assert.deepEqual(calls, [[10, 100]]);
  first.resolve({ stale: 1 });
  await settlePromises();
  assert.deepEqual(calls, [[10, 100], [20, 100]]);
  assert.deepEqual(harness.flush().counts, { latest: 2 });

  active = false;
  harness.flush();
  harness.setDocumentVisibility('hidden');
  harness.setDocumentVisibility('visible');
  assert.equal(calls.length, 2);
  assert.equal(harness.timers.size, 0);
  harness.unmount();
});

test('overload history pauses when the native window hides with a visible document', async () => {
  const first = deferred<CodexOverloadAttempt[]>();
  const second = deferred<CodexOverloadAttempt[]>();
  const calls: unknown[][] = [];
  const harness = createOverloadHarness({
    queryCodexOverloadAttempts: async (...args: unknown[]) => {
      calls.push(args);
      return calls.length === 1 ? first.promise : second.promise;
    },
  });
  harness.setDocumentVisibility('visible');
  harness.setNativeWindowVisibility(false);
  harness.render(() => harness.exports.CodexOverloadHistory({
    accountId: 'account',
    accountName: 'Example',
    startAt: 10,
    endAt: 100,
    onClose: () => {},
  }));
  assert.equal(calls.length, 0);

  harness.setNativeWindowVisibility(true);
  const staleTick = [...harness.timers.values()][0];
  harness.setNativeWindowVisibility(false);
  staleTick();
  assert.equal(harness.timers.size, 0);
  harness.setNativeWindowVisibility(true);
  harness.setNativeWindowVisibility(false);
  harness.setNativeWindowVisibility(true);
  assert.equal(calls.length, 1);

  first.resolve([]);
  await settlePromises();
  assert.deepEqual(calls, [
    ['account', 10, 100, undefined],
    ['account', 10, 100, undefined],
  ]);
  for (const tick of harness.timers.values()) tick();
  harness.setNativeWindowVisibility(false);
  harness.setNativeWindowVisibility(true);
  harness.unmount();
  second.resolve([]);
  await settlePromises();
  harness.setNativeWindowVisibility(false);
  harness.setNativeWindowVisibility(true);
  assert.equal(harness.timers.size, 0);
  assert.equal(calls.length, 2);
});
