import assert from 'node:assert/strict';
import test from 'node:test';
import { getResetCreditExpiry, resetCreditCount, resetCreditState } from './codexResetCreditExpiry';

test('used, pending, unknown and expired cards are not counted as available', () => {
  const credits = [
    { redeemed_at: 1, expires_at: 501 }, { status: 'pending', expires_at: 502 },
    { raw_status: 'invalid', expires_at: 503 }, { status: 'available', expires_at: 499 },
    { expires_at: 800 }, { status: ' AVAILABLE ', expires_at: 900 },
  ];
  assert.deepEqual(credits.map(c => resetCreditState(c, 500)),
    ['redeemed', 'unknown', 'unknown', 'expired', 'available', 'available']);
  assert.equal(getResetCreditExpiry({ credits }, 500)?.expiresAt, 800);
  assert.equal(resetCreditCount({ reset_credits: credits }, 500), 2);
  assert.equal(resetCreditCount({ reset_credits: credits, reset_credits_available: 0 }, 500), 0);
  assert.equal(resetCreditCount({ reset_credits: credits, reset_credits_available: 3 }, 500), 2);
  assert.equal(resetCreditCount({ reset_credits: credits.slice(4), reset_credits_available: 3 }, 500), 3);
  assert.equal(resetCreditCount({ reset_credits: credits.slice(4), reset_credits_available: 1 }, 500), 1);
  assert.equal(resetCreditCount({ reset_credits: credits.slice(3), reset_credits_available: 1 }, 500), 1);
  assert.equal(resetCreditCount({ reset_credits: credits.slice(0, 4), reset_credits_available: 1 }, 500), 0);
  assert.equal(resetCreditCount({ reset_credits_available: 1 }, 500), 1);
  assert.equal(resetCreditCount({}, 500), null);
});

test('an expiration already reflected in the summary is not deducted again', () => {
  const details = [{ status: 'available', expires_at: 100 }, { status: 'available', expires_at: 200 }];
  const quota = { reset_credits: details, reset_credits_available: 3, reset_credits_next_expires_at: 200 };
  assert.equal(resetCreditCount(quota, 150), 3);
  assert.equal(resetCreditCount(quota, 201), 2);
  assert.equal(resetCreditCount({ ...quota, reset_credits_available: 0 }, 150), 0);
  assert.equal(resetCreditCount({ ...quota, reset_credits_available: 1 }, 201), 0);
});
