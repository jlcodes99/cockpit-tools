import assert from 'node:assert/strict';
import test, { type TestContext } from 'node:test';
import { loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';
import * as chart from './codex/codexQuotaHistoryChart';

function renderHistory(t: TestContext, platform: 'antigravity' | 'cursor', now: number) {
  t.mock.timers.enable({ apis: ['Date', 'setTimeout'], now });
  const window = Object.assign(new EventTarget(), { setTimeout, clearTimeout });
  const document = Object.assign(new EventTarget(), { visibilityState: 'visible' });
  const calendar = {};
  const queries: { from: number; to: number }[] = [];
  const view = loadHookModule(new URL('./PlatformQuotaHistoryButton.tsx', import.meta.url), {
    '@tauri-apps/api/core': {
      invoke: async (command: string, query: { platform: string; from: number; to: number }) => {
        assert.equal(command, 'get_platform_quota_history');
        assert.equal(query.platform, platform);
        queries.push({ from: query.from, to: query.to });
        return { series: [], selected: null, points: [] };
      },
    },
    'react-dom': { createPortal: (child: unknown) => child },
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key, i18n: { language: 'en' } }) },
    '../hooks/useEscClose': { useEscCloseTopmost: () => {} },
    '../hooks/useLocalCalendarRollover': calendar,
    '../hooks/useModalFocusTrap': { useModalFocusTrap: () => {} },
    '../hooks/useModalScrollLock': { useModalScrollLock: () => {} },
    './SingleSelectDropdown': {},
    './codex/codexQuotaHistoryChart': chart,
  }, { document, Date });
  Object.assign(calendar, loadHookModule(
    new URL('../hooks/useLocalCalendarRollover.ts', import.meta.url),
    { react: view.hooks }, { window, document, Date },
  ).exports);
  const button = view.render(() => {
    const wrapper = view.exports.PlatformQuotaHistoryButton({
      platform, accounts: [{ value: 'fixture', label: 'Fixture', createdAt: 1 }],
    });
    const dialog = wrapper.props.children[1];
    return dialog ? dialog.type(dialog.props) : wrapper.props.children[0];
  });
  t.after(view.unmount);
  button.props.onClick();
  view.flush();

  function findButton(node: any, label: string): any {
    if (Array.isArray(node)) return node.map((child) => findButton(child, label)).find(Boolean);
    if (node?.type === 'button' && (node.props['aria-label'] === label || node.props.children === label)) return node;
    return node?.props?.children && findButton(node.props.children, label);
  }

  return {
    queries, window, document,
    latestQuery: () => queries[queries.length - 1],
    press(label: string) {
      const control = findButton(view.flush(), label);
      assert.ok(control, `Cannot find button: ${label}`);
      control.props.onClick();
      view.flush();
    },
    async settle() {
      await settlePromises();
      view.flushPending();
    },
  };
}

const midnight = (day: number) => new Date(2026, 11, day).getTime();

for (const platform of ['antigravity', 'cursor'] as const) {
  test(`${platform} daily history reloads at local midnight`, async (t) => {
    const history = renderHistory(t, platform, midnight(12) - 1_000);
    history.press('codex.apiService.statsRange.today');
    await history.settle();
    assert.deepEqual(history.latestQuery(), { from: midnight(11), to: midnight(12) });

    t.mock.timers.tick(1_000);
    await history.settle();
    assert.deepEqual(history.latestQuery(), { from: midnight(12), to: midnight(13) });
  });
}

test('current week reloads on Monday and current month reloads on its first day', async (t) => {
  const history = renderHistory(t, 'antigravity', midnight(7) - 1_000);
  history.press('codex.apiService.statsRange.thisWeek');
  await history.settle();
  assert.deepEqual(history.latestQuery(), { from: midnight(0), to: midnight(7) });

  t.mock.timers.tick(1_000);
  await history.settle();
  assert.deepEqual(history.latestQuery(), { from: midnight(7), to: midnight(14) });

  history.press('codex.apiService.statsRange.thisMonth');
  await history.settle();
  assert.deepEqual(history.latestQuery(), { from: midnight(1), to: midnight(32) });
  t.mock.timers.tick(midnight(32) - midnight(7));
  await history.settle();
  assert.deepEqual(history.latestQuery(), { from: midnight(32), to: new Date(2027, 1, 1).getTime() });
});

test('focus and visibility refresh the current day after the clock advances', async (t) => {
  const history = renderHistory(t, 'cursor', midnight(11) + 1_000);
  history.press('codex.apiService.statsRange.today');
  await history.settle();
  assert.deepEqual(history.latestQuery(), { from: midnight(11), to: midnight(12) });
  t.mock.timers.setTime(midnight(12) + 1_000);
  history.window.dispatchEvent(new Event('focus'));
  await history.settle();
  assert.deepEqual(history.latestQuery(), { from: midnight(12), to: midnight(13) });

  t.mock.timers.setTime(midnight(13) + 1_000);
  history.document.dispatchEvent(new Event('visibilitychange'));
  await history.settle();
  assert.deepEqual(history.latestQuery(), { from: midnight(13), to: midnight(14) });
});

test('a browsed day stays selected on refresh after midnight', async (t) => {
  const history = renderHistory(t, 'cursor', midnight(12) - 1_000);
  history.press('codex.apiService.statsRange.today');
  history.press('pagination.prev');
  await history.settle();
  const browsed = { from: midnight(10), to: midnight(11) };
  assert.deepEqual(history.latestQuery(), browsed);
  const count = history.queries.length;

  t.mock.timers.tick(1_000);
  history.window.dispatchEvent(new Event('focus'));
  await history.settle();
  assert.equal(history.queries.length, count);
  history.press('common.refresh');
  await history.settle();
  assert.deepEqual(history.latestQuery(), browsed);

  history.press('pagination.next');
  await history.settle();
  assert.deepEqual(history.latestQuery(), { from: midnight(11), to: midnight(12) });
  history.press('pagination.next');
  await history.settle();
  assert.deepEqual(history.latestQuery(), { from: midnight(12), to: midnight(13) });
});
