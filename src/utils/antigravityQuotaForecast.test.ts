import assert from 'node:assert/strict';
import test, { type TestContext } from 'node:test';
import type { Account } from '../types/account';
import type { QuotaCalibrationResponse } from '../types/antigravityTokenUsage';
import { buildAntigravityQuotaForecast, nextForecastMidnight, quotaForecastHistoryRange } from './antigravityQuotaForecast';

const local = (day: number, hour = 0) => new Date(2026, 11, day, hour).getTime();

function account(id: string, now: number, weekly: number, short: number, weeklyReset: number, shortReset: number): Account {
  return {
    id, email: `${id}@example.test`, created_at: 1, last_used: 0,
    token: { access_token: '', refresh_token: '', expires_in: 0, expiry_timestamp: 0, token_type: '' },
    quota: {
      subscription_tier: 'g1-pro-tier', last_updated: Math.floor(now / 1000), models: [
        { name: 'gemini-weekly', percentage: weekly, reset_time: new Date(weeklyReset).toISOString() },
        { name: 'gemini-5h', percentage: short, reset_time: new Date(shortReset).toISOString() },
      ],
    },
  };
}

function history(now: number, accounts: Account[]): QuotaCalibrationResponse {
  const { sinceMs, untilMs } = quotaForecastHistoryRange(now);
  return {
    generatedAtMs: now, hasQuotaHistory: true, resolvedTier: 'pro', selectedAccountId: null,
    attributionMode: 'attributed', availableTiers: ['pro'], resetEvents: [], eras: [],
    accounts: accounts.map(({ id, email }) => ({
      accountId: id, email, tier: 'pro', inScope: true, latestObservedAt: now,
      weeklyRemaining: 100, h5Remaining: 100, thirdPartyRemaining: null,
      weeklyResetAt: null, h5ResetAt: null, thirdPartyResetAt: null,
    })),
    customWindow: {
      id: 'custom', index: 0, isCurrent: true, startMs: sinceMs, endMs: untilMs,
      weeklyDrop: 100, h5Drop: 200, thirdPartyDrop: 0, ratio5hToWeekly: 2,
      geminiTurns: 100, thirdPartyTurns: 0, totalTokens: 10_000_000,
      inputTokens: 10_000_000, outputTokens: 0, cacheReadTokens: 0, cacheWriteTokens: 0, cacheHitPct: 0,
      geminiCostUsd: 98, thirdPartyCostUsd: 0, estWeeklyUsd: 98, est5hUsd: 49,
      projWeeklyFrom5hUsd: null, bestWeeklyUsd: 98, best5hUsd: 49, mixIsObserved: true, confidence: 'high',
      modelCapacities: [{
        modelId: 'gemini-4-hydrogen', displayName: 'Gemini 4 Hydrogen', blendedUsdPerMillion: 1,
        weeklyTokens: 98_000_000, h5Tokens: 49_000_000,
        estimatedRemainingWeeklyTokens: null, estimatedRemainingH5Tokens: null,
      }],
      byModel: [
        { modelId: 'gemini-4-hydrogen', displayName: 'Gemini 4 Hydrogen', turns: 30, totalTokens: 2_000_000, costUsd: 14 },
        { modelId: 'gemini-4-carbon', displayName: 'Gemini 4 Carbon', turns: 70, totalTokens: 8_000_000, costUsd: 84 },
      ], perAccount: [],
    },
  };
}

test('quota forecasts cannot combine a short window and a weekly window from different accounts', () => {
  const now = local(7, 12);
  const accounts = [account('a', now, 0, 100, local(8), local(8)), account('b', now, 100, 0, local(8), local(8))];
  const forecast = buildAntigravityQuotaForecast(history(now, accounts), accounts, now);
  assert.equal(forecast.dailyDemand, 1_000_000, 'Carbon cost is excluded from the shared pool');
  const [today, tomorrow] = forecast.days;
  assert.equal(today.expected, 500_000);
  assert.equal(today.covered, 0);
  assert.equal(today.status, 'gap');
  assert.equal(today.resets.length, 0, 'midnight resets belong to tomorrow');
  assert.equal(tomorrow.resets.length, 4);
  assert.equal(tomorrow.covered, 1_000_000);
});

test('a short reset does not restore an exhausted weekly window or imply repeated refills', () => {
  const now = local(7, 12);
  const accounts = [account('a', now, 0, 25, local(9), local(7, 13))];
  const forecast = buildAntigravityQuotaForecast(history(now, accounts), accounts, now);
  const [today, tomorrow, afterWeeklyReset] = forecast.days;
  assert.equal(today.status, 'gap', 'there is a confirmed shortfall before the first reported reset');
  assert.equal(today.covered, 0);
  assert.deepEqual(today.resets.map(({ kind }) => kind), ['short']);
  assert.equal(tomorrow.status, 'unknown');
  assert.equal(tomorrow.covered, 0);
  assert.equal(afterWeeklyReset.covered, 1_000_000);
  assert.equal(forecast.days.flatMap(({ resets }) => resets).length, 2);
  assert.equal(forecast.days[13].status, 'unknown');
});

test('missing or stale readings and unattributed or mixed-tier history stay unknown', () => {
  const now = local(7, 12);
  const known = account('a', now, 0, 0, local(8), local(8));
  const stale = account('b', now, 100, 100, local(8), local(8));
  stale.quota!.quota_summary_stale = true;
  const accounts = [known, stale];
  assert.equal(buildAntigravityQuotaForecast(history(now, accounts), accounts, now).days[0].status, 'unknown');

  const unattributed = history(now, accounts);
  unattributed.attributionMode = 'local_pool';
  const noAttribution = buildAntigravityQuotaForecast(unattributed, accounts, now);
  assert.equal(noAttribution.dailyDemand, null);
  assert.equal(noAttribution.days[1].resets.length, 2, 'still show verified resets');

  stale.quota!.subscription_tier = 'gcp-ge-edu-pro-tier';
  const wrongTier = buildAntigravityQuotaForecast(history(now, accounts), accounts, now);
  assert.equal(wrongTier.dailyDemand, null);
  assert.equal(wrongTier.confirmedAccounts, 1);

  const noSharedSample = history(now, [known]);
  noSharedSample.customWindow!.byModel[0].totalTokens = 499_999;
  assert.equal(buildAntigravityQuotaForecast(noSharedSample, [known], now).dailyDemand, null);
});

test('the forecast refreshes at the next displayed local time slot', () => {
  const now = local(7, 12);
  const accounts = [account('a', now, 100, 100, local(8), local(7, 16))];
  const data = history(now, accounts);
  const before = buildAntigravityQuotaForecast(data, accounts, now);

  assert.equal(before.nextRefreshAt, local(7, 15));
  assert.equal(before.days[0].expected, 500_000);

  const after = buildAntigravityQuotaForecast(data, accounts, before.nextRefreshAt);
  assert.equal(after.days[0].slots[0].from, local(7, 15));
  assert.equal(after.days[0].slots[0].to, local(7, 20));
  assert.equal(after.days[0].expected, 375_000);
});

test('the forecast refreshes as soon as a quota observation becomes stale', () => {
  const now = local(7, 12);
  const known = account('a', now, 100, 100, local(8), local(7, 16));
  known.quota!.quota_summary_updated_at = local(7, 8) / 1000;
  known.quota!.models[1].reset_time = '';
  const accounts = [known];
  const data = history(now, accounts);
  const cutoff = local(7, 13);
  const before = buildAntigravityQuotaForecast(data, accounts, now);
  assert.equal(before.nextRefreshAt, cutoff + 1);
  assert.equal(before.days[0].covered, 500_000);
  assert.equal(buildAntigravityQuotaForecast(data, accounts, cutoff).confirmedAccounts, 1);

  const after = buildAntigravityQuotaForecast(data, accounts, before.nextRefreshAt);
  assert.equal(after.confirmedAccounts, 0);
  assert.equal(after.days[0].covered, null);
  assert.equal(after.nextRefreshAt, local(7, 15));
});

function withTimeZone(t: TestContext, zone: string) {
  const previous = process.env.TZ;
  process.env.TZ = zone;
  t.after(() => {
    if (previous === undefined) delete process.env.TZ;
    else process.env.TZ = previous;
  });
}

test('the 14-day forecast uses local calendar days and prorates the partial short DST day', (t) => {
  withTimeZone(t, 'America/Santiago');
  const now = Date.parse('2026-09-06T15:00:00Z');
  const midnight = Date.parse('2026-09-07T03:00:00Z');
  assert.equal(nextForecastMidnight(now), midnight);
  assert.equal(quotaForecastHistoryRange(now).untilMs, Date.parse('2026-09-06T04:00:00Z') - 1);
  const accounts = [account('a', now, 100, 100, midnight, midnight)];
  const forecast = buildAntigravityQuotaForecast(history(now, accounts), accounts, now);
  assert.equal(forecast.days.length, 14);
  assert.equal(forecast.days[0].to - forecast.days[0].from, 23 * 3_600_000);
  assert.ok(Math.abs(forecast.days[0].expected! - 1_000_000 * 12 / 23) < 0.0001);
  assert.equal(forecast.days[0].slots[0].from, now);
  assert.equal(forecast.days[1].from, midnight);
  assert.equal(forecast.days[1].resets.length, 2);
});
