import assert from 'node:assert/strict';
import { test } from 'node:test';
import { loadHookModule } from '../../../tests/helpers/reactHookHarness';
import { fitCardValues } from './CodexCardInlineValues';

const translation = { useTranslation: () => ({ t: (key: string) => key }) };

test('an inline row fits whole values, releases space again and counts undisplayed tags', () => {
  const ends = [31, 72.25, 118, 154.5];
  for (const width of [155, 154.5, 154.25, 133, 55, 45, 15, 155]) {
    const fit = fitCardValues(width, ends, 16);
    const count = ends.length - fit.hidden;
    assert.equal(fit.visible, ends[count - 1] ?? 0);
    if (width >= 154.5) assert.equal(fit.hidden, 0);
    else {
      assert.ok(!count || fit.visible + 16 <= width);
      assert.ok(ends[count] + 16 > width);
    }
  }
  assert.deepEqual(fitCardValues(188, ends, 33, 11), { visible: 154.5, hidden: 7 });
  assert.deepEqual(fitCardValues(140, ends, 33, 11), { visible: 72.25, hidden: 9 });
});

test('pool membership, notes and resets have separate actions and keep unavailable options absent', () => {
  const calls: string[] = [];
  const hook = loadHookModule(new URL('./CodexCardHeading.tsx', import.meta.url), {
    'react-i18next': translation,
    '../../utils/codexAccountProxy': { canUseCodexAccountProxy: () => true },
    '../workspace/workspaceAccountModel': { workspaceMessage: (value: string) => value },
    './CodexAccountProxyButton': { CodexAccountProxyButton: 'proxy' },
    './CodexCardPopover': { CodexCardPopover: 'popover' },
    './CodexCardInlineValues': { CodexCardInlineValues: 'values' },
  });
  const defaults = {
    account: { id: 'id', account_password: 'not-a-tooltip' }, name: 'visible@example.test',
    mask: () => 'masked', summary: 'Studio', plan: 'TEAM', tags: [], member: false, canJoin: true,
    busyAccountId: null, reset: 'reset', editNote: () => calls.push('note'), hasNote: true,
    join: () => calls.push('join'), remove: () => calls.push('remove'),
  };
  const view = (changes = {}) => hook.render(() => hook.exports.CodexCardHeading({ ...defaults, ...changes })).props.children;
  const [context, row] = view();
  assert.equal(context.props.children.props.heading, 'masked');
  const [join, proxy, note, reset] = row.props.children;
  assert.equal(join.props.disabled, false);
  assert.equal(proxy.type, 'proxy');
  assert.equal(proxy.props.account.id, 'id');
  assert.equal(reset, 'reset');
  assert.equal(note.props.title, 'codex.accountNote.short');
  note.props.onClick();
  join.props.onClick();
  const joined = view({ member: true, canJoin: false })[1].props.children[0];
  assert.equal(joined.type, 'popover');
  assert.equal(joined.props.onClick, undefined);
  assert.deepEqual(calls, ['note', 'join']);
  joined.props.children.props.onClick();
  assert.deepEqual(calls, ['note', 'join', 'remove']);
  assert.equal(view({ busyAccountId: 'other' })[1].props.children[0].props.disabled, true);
  assert.equal(view({ member: true, busyAccountId: 'id' })[1].props.children[0].props.disabled, true);
  const api = view({ apiKey: true, canJoin: false, reset: null })[1].props.children;
  assert.ok(!api[0] && !api[2] && !api[3]);
  assert.equal(api[1].type, 'proxy');
});

test('card details stay within the viewport, close with Escape, and release listeners and focus', () => {
  let escape = () => {};
  const listeners = new Map<string, () => void>();
  const events = {
    addEventListener: (key: string, handler: () => void) => listeners.set(key, handler),
    removeEventListener: (key: string) => listeners.delete(key),
  };
  const document = { ...events, activeElement: {} };
  const anchor = { closest: () => null, getBoundingClientRect: () => ({ top: 290, bottom: 320, left: 398, right: 438 }),
    focus: () => { document.activeElement = anchor; } };
  const close = { focus: () => { document.activeElement = close; } };
  const panel = {
    style: {} as Record<string, string>, dir: '', scrollHeight: 620,
    getBoundingClientRect: () => ({ width: 330 }),
    contains: (node: unknown) => node === close,
    querySelector: () => close,
  };
  const hook = loadHookModule(new URL('./CodexCardPopover.tsx', import.meta.url), {
    'react-i18next': translation, 'react-dom': { createPortal: (element: unknown) => element },
    '../../hooks/useEscClose': { useEscCloseTopmost(open: boolean, callback: () => void) { if (open) escape = callback; } },
  }, { document, window: { ...events, innerHeight: 350, innerWidth: 460 }, getComputedStyle: () => ({ direction: 'rtl' }) });
  const [trigger] = hook.render(() => {
    const result = hook.exports.CodexCardPopover({ heading: 'Studio', label: 'Profile' });
    const [button, popup] = result.props.children;
    button.props.ref.current = anchor;
    if (popup) popup.props.ref.current = panel;
    return result;
  }).props.children;
  assert.equal(listeners.size, 0);
  trigger.props.onClick();
  assert.equal(hook.flush().props.children[0].props['aria-expanded'], true);
  assert.equal(document.activeElement, close);
  assert.equal(panel.dir, 'rtl');
  assert.equal(panel.style.left, '108px');
  assert.equal(panel.style.bottom, '66px');
  assert.equal(panel.style.maxHeight, '274px');
  assert.ok(listeners.has('scroll'));
  escape();
  assert.equal(hook.flush().props.children[0].props['aria-expanded'], false);
  assert.equal(document.activeElement, anchor);
  assert.equal(listeners.size, 0);
  hook.unmount();
});

test('the host time zone prevails when the WebView reports UTC', async () => {
  const clock = loadHookModule(new URL('../../utils/localTimeZone.ts', import.meta.url), {
    '@tauri-apps/api/core': { invoke: async () => 345 },
  }, { Date: class extends Date { getTimezoneOffset() { return 0; } } });
  await clock.exports.initLocalTimeZone();
  assert.equal(clock.exports.getLocalOffsetMinutes(new Date('2026-12-26T18:30:00Z')), 345);
  assert.equal(clock.exports.getLocalOffsetMinutes(), 345);
});
