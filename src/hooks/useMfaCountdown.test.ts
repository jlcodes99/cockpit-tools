import test from 'node:test';
import assert from 'node:assert/strict';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';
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
