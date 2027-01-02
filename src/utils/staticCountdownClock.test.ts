import assert from 'node:assert/strict';
import test from 'node:test';
import {
  DEFAULT_STATIC_COUNTDOWN_INTERVAL_MS,
  collectAntigravityResetTargetMs,
  collectCodexResetTargetMs,
  getNextStaticCountdownDelayMs,
  parseStaticCountdownTargetMs,
  scheduleStaticCountdownTick,
} from './staticCountdownClock';
import { formatResetTime, formatResetTimeDisplay } from './account';
import { formatCodexResetTime, getCodexCodeReviewQuotaMetric, type CodexAccount } from '../types/codex';

const mockT = (key: string) => (key === 'common.shared.quota.resetDone' ? '已重置' : key);

test('parseStaticCountdownTargetMs handles RFC3339, Unix seconds, Unix ms, and invalid values', () => {
  const iso = '2026-12-26T12:00:00Z';
  const expectedMs = Date.parse(iso);
  assert.equal(parseStaticCountdownTargetMs(iso), expectedMs);
  assert.equal(parseStaticCountdownTargetMs(Math.floor(expectedMs / 1000)), expectedMs);
  assert.equal(parseStaticCountdownTargetMs(expectedMs), expectedMs);
  assert.equal(parseStaticCountdownTargetMs(''), null);
  assert.equal(parseStaticCountdownTargetMs('   '), null);
  assert.equal(parseStaticCountdownTargetMs('not-a-date'), null);
  assert.equal(parseStaticCountdownTargetMs(0), null);
  assert.equal(parseStaticCountdownTargetMs(-100), null);
  assert.equal(parseStaticCountdownTargetMs(Number.NaN), null);
  assert.equal(parseStaticCountdownTargetMs(null), null);
  assert.equal(parseStaticCountdownTargetMs(undefined), null);
});

test('getNextStaticCountdownDelayMs caps 7-day targets and aligns near-expiry wakeups', () => {
  const nowMs = Date.parse('2026-12-19T12:00:00Z');
  const sevenDaysMs = nowMs + 7 * 24 * 60 * 60 * 1000;
  assert.equal(
    getNextStaticCountdownDelayMs([sevenDaysMs], nowMs),
    DEFAULT_STATIC_COUNTDOWN_INTERVAL_MS,
  );
  assert.equal(
    getNextStaticCountdownDelayMs([nowMs + 5_000], nowMs),
    5_250,
  );
  assert.equal(getNextStaticCountdownDelayMs([nowMs - 1_000], nowMs), null);
  assert.equal(getNextStaticCountdownDelayMs([], nowMs), null);
});

test('scheduleStaticCountdownTick fires once after expiry and cancels cleanly', async () => {
  const nowMs = Date.now();
  let fired = 0;
  const cancel = scheduleStaticCountdownTick(
    [nowMs + 20],
    () => {
      fired += 1;
    },
    { nowMs, maxIntervalMs: 30_000 },
  );
  assert.ok(cancel);
  await new Promise((resolve) => setTimeout(resolve, 350));
  assert.equal(fired, 1);

  let canceledFired = 0;
  const cancelEarly = scheduleStaticCountdownTick(
    [nowMs + 50],
    () => {
      canceledFired += 1;
    },
    { nowMs, maxIntervalMs: 30_000 },
  );
  assert.ok(cancelEarly);
  cancelEarly();
  await new Promise((resolve) => setTimeout(resolve, 350));
  assert.equal(canceledFired, 0);
});

test('collectAntigravityResetTargetMs keeps stale cached quotas and skips retired argon windows', () => {
  const weeklyIso = '2026-12-26T12:00:00Z';
  const summaryIso = '2026-12-25T08:00:00Z';
  const targets = collectAntigravityResetTargetMs([
    null,
    {
      quota: {
        last_updated: 0,
        quota_data_stale: true,
        models: [
          { name: 'gemini:weekly', percentage: 40, reset_time: weeklyIso },
          { name: 'argon:weekly', percentage: 10, reset_time: '2026-12-20T00:00:00Z' },
          { name: 'gemini:5h', percentage: 80, reset_time: '' },
        ],
        quota_summary_groups: [
          {
            id: 'claude',
            name: 'Claude',
            windows: [
              { id: 'claude:weekly', period: 'weekly', percentage: 50, reset_time: summaryIso },
              { id: 'gemini-argon-wtu-weekly', period: 'weekly', percentage: 20, reset_time: '2026-12-21T00:00:00Z' },
            ],
          },
        ],
      },
    },
  ]);

  assert.deepEqual(targets, [Date.parse(weeklyIso), Date.parse(summaryIso)]);
});

test('collectCodexResetTargetMs collects persisted weekly and hourly reset targets', () => {
  const hourlySec = Math.floor(Date.parse('2026-12-19T17:00:00Z') / 1000);
  const weeklySec = Math.floor(Date.parse('2026-12-26T12:00:00Z') / 1000);
  const account = {
    quota: {
      hourly_percentage: 70,
      hourly_reset_time: hourlySec,
      hourly_window_minutes: 300,
      hourly_window_present: true,
      weekly_percentage: 55,
      weekly_reset_time: weeklySec,
      weekly_window_minutes: 10_080,
      weekly_window_present: true,
    },
  } as unknown as CodexAccount;
  const targets = collectCodexResetTargetMs([account]);
  assert.ok(targets.includes(hourlySec * 1000));
  assert.ok(targets.includes(weeklySec * 1000));
});

test('7-day countdown advances purely from start anchor and local nowMs without refreshing external data', () => {
  const startMs = Date.parse('2026-12-19T12:00:00Z');
  const targetMs = startMs + 7 * 24 * 60 * 60 * 1000;
  const targetIso = new Date(targetMs).toISOString();
  const targetSec = Math.floor(targetMs / 1000);

  assert.equal(formatResetTime(targetIso, mockT, startMs + 60_000), '6d 23h 59m');
  assert.equal(formatResetTime(targetIso, mockT, startMs + 120_000), '6d 23h 58m');
  assert.equal(formatResetTime(targetIso, mockT, targetMs - 30_000), '<1m');
  assert.equal(formatResetTime(targetIso, mockT, targetMs), '已重置');
  assert.equal(formatResetTimeDisplay(targetIso, mockT, targetMs), '已重置');

  assert.match(formatCodexResetTime(targetSec, mockT, startMs + 60_000), /^6d 23h 59m \(/);
  assert.match(formatCodexResetTime(targetSec, mockT, startMs + 120_000), /^6d 23h 58m \(/);
  assert.match(formatCodexResetTime(targetSec, mockT, targetMs - 30_000), /^<1m \(/);
  assert.equal(formatCodexResetTime(targetSec, mockT, targetMs), '已重置');
});

test('Codex Code Review countdown handles millisecond and missing reset timestamps', (t) => {
  const nowMs = Date.parse('2026-12-19T12:00:00Z');
  const targetMs = nowMs + 3_600_000;
  t.mock.timers.enable({ apis: ['Date'], now: nowMs });

  for (const [resetAt, resetAfterSeconds] of [
    [targetMs / 1000, 60],
    [targetMs, 60],
    [0, 3600],
    [undefined, 3600],
  ] as const) {
    const metric = getCodexCodeReviewQuotaMetric({
      hourly_percentage: 100,
      weekly_percentage: 100,
      raw_data: {
        code_review_rate_limit: {
          primary_window: {
            used_percent: 30,
            reset_at: resetAt,
            reset_after_seconds: resetAfterSeconds,
          },
        },
      },
    });

    assert.equal(metric?.resetTime, targetMs / 1000);
    assert.match(formatCodexResetTime(metric?.resetTime, mockT, nowMs), /^1h \(/);
    assert.equal(formatCodexResetTime(metric?.resetTime, mockT, targetMs), '已重置');
  }
});
