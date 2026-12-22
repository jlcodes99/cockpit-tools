import test from 'node:test';
import assert from 'node:assert/strict';
import { getClaudeSubscription } from './claudeSubscription';

const now = new Date('2026-12-22T12:00:00Z').getTime();
const read = (subscriptionDetails: unknown, quota_error: unknown = null) =>
  getClaudeSubscription(
    { claude_usage_raw: { endpoints: { subscriptionDetails } }, quota_error } as Parameters<
      typeof getClaudeSubscription
    >[0],
    now,
  );

test('an App Store subscription is active without any billing date', () => {
  assert.deepEqual(
    read({
      status: 'active',
      next_charge_at: null,
      next_charge_date: null,
      plan_ending_at: null,
      payment_paused_until: null,
    }),
    { state: 'active', status: 'active', date: null },
  );
});

test('a bare charge date stays on the same calendar day in every time zone', () => {
  const date = read({ status: 'active', next_charge_date: '2027-01-05' })?.date;
  assert.deepEqual([date?.getFullYear(), date?.getMonth(), date?.getDate()], [2027, 0, 5]);
});

test('a plan that will end takes precedence over its active status', () => {
  const ends = '2027-01-05T08:00:00Z';
  assert.equal(read({ status: 'active', plan_ending_at: ends })?.state, 'ending');
  assert.equal(read({ status: 'active', plan_ending_at: ends })?.date?.getTime(), Date.parse(ends));
  assert.equal(read({ status: 'active', plan_ending_at: '2026-12-01T08:00:00Z' })?.state, 'ended');
});

test('payment problems, pauses and cancellations are told apart', () => {
  assert.equal(read({ status: 'past_due' })?.state, 'payment_failed');
  assert.equal(read({ status: 'canceled' })?.state, 'ended');
  assert.equal(
    read({ status: 'active', payment_paused_until: '2027-02-01T00:00:00Z' })?.state,
    'paused',
  );
  assert.deepEqual(read({ status: 'trialing' }), { state: 'other', status: 'trialing', date: null });
});

test('nothing is shown after a failed refresh or without subscription data', () => {
  assert.equal(read({ status: 'active' }, { message: 'offline', timestamp: 0 }), null);
  assert.equal(read(null), null);
  assert.equal(getClaudeSubscription({ claude_usage_raw: undefined, quota_error: null }), null);
});
