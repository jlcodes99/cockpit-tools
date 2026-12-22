import test from 'node:test';
import assert from 'node:assert/strict';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';
import { codexOtpPreview } from '../utils/codexLoginOtp';
import { getMfaOtpToken, getMfaTimeRemaining } from '../utils/mfaVault';

test('standard TOTP changes at the wall-clock boundary and resumes immediately after throttling', (t) => {
  // RFC 6238 SHA1 example, truncated to six digits.
  const secret = 'GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ';
  let now = 59900;
  t.mock.method(Date, 'now', () => now);
  assert.equal(getMfaOtpToken(secret), '287082');
  assert.equal(getMfaTimeRemaining(), 1);
  let delay = 0;
  const schedule = (_fn: () => void, ms: number) => { delay = ms; return 1; };
  const window = Object.assign(new EventTarget(), {
    setInterval: schedule, clearInterval() {}, setTimeout: schedule, clearTimeout() {},
  });
  const document = Object.assign(new EventTarget(), { visibilityState: 'visible' });
  const hook = loadHookModule(new URL('./useMfaCountdown.ts', import.meta.url), {}, { window, document, Date });
  assert.equal(hook.render(() => hook.exports.useMfaCountdown(true)), 1);
  assert.equal(delay, 100);
  now = 60000;
  assert.equal(getMfaOtpToken(secret), '359152');
  now = 70000;
  document.dispatchEvent(new Event('visibilitychange'));
  assert.equal(hook.flushPending(), 20);
  now = 91000;
  window.dispatchEvent(new Event('focus'));
  assert.equal(hook.flushPending(), 29);
  hook.unmount();
  now = 92000;
  window.dispatchEvent(new Event('focus'));
  assert.equal(hook.flushPending(), undefined);
});

test('a render before a delayed timer still hides expiring codes and shows the new period', () => {
  const secret = 'GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ';
  let now = 56850;
  let nextTimer = 0;
  const timers = new Map<number, () => void>();
  const window = Object.assign(new EventTarget(), {
    setTimeout(callback: () => void) { timers.set(++nextTimer, callback); return nextTimer; },
    clearTimeout(id: number) { timers.delete(id); },
  });
  const document = Object.assign(new EventTarget(), { visibilityState: 'visible' });
  const hook = loadHookModule(new URL('./useMfaCountdown.ts', import.meta.url), {}, {
    window, document, Date: { now: () => now },
  });
  const preview = () => hook.render(() => codexOtpPreview(secret, hook.exports.useMfaSecond(true)));
  assert.deepEqual(preview(), { remaining: 4, code: '287082' });
  // A foreground task delays the timer. A render during that task must not
  // commit the previous second, even before the timer callback gets its turn.
  now = 57080;
  assert.deepEqual(preview(), { remaining: 3, code: '' });
  now = 60080;
  assert.deepEqual(preview(), { remaining: 30, code: '359152' });
  assert.equal(timers.size, 1);
  hook.unmount();
  assert.equal(timers.size, 0);
});
