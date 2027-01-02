import assert from 'node:assert/strict';
import test from 'node:test';
import type { CodexAccount } from '../types/codex';
import { buildCodexAccountWindowStatsScope, retainCodexAccountWindowStats } from './codexAccountWindowStats';
import { buildCodexAccountWindowStatQueries, estimateCodexWindowFullCostUsd } from './codexWindowStats';

const now = 1_800_000_000;
const account = {
  id: 'account', usage_updated_at: now - 1, quota: {
    hourly_percentage: 75, weekly_percentage: 90,
    hourly_sampled_at_ms: (now - 30) * 1000, weekly_sampled_at_ms: (now - 120) * 1000,
    hourly_reset_time: now + 100, weekly_reset_time: now + 3600,
  },
} as CodexAccount;

test('cost queries keep partial window samples separate and discard expired cutoffs', () => {
  const [{ windows }] = buildCodexAccountWindowStatsScope([account], ['account'], now)!.accounts;
  const read = (seconds: number) => buildCodexAccountWindowStatQueries(account.id, windows, seconds * 1000);
  assert.deepEqual(read(now).map(q => q.sampleAt), [(now - 30) * 1000, (now - 120) * 1000]);
  assert.deepEqual(read(now + 101).map(q => q.sampleAt), [null, (now - 120) * 1000]);
  assert.equal(read(now - 31)[0].sampleAt, null);
});

test('retain live totals without mixing them into a new quota denominator', () => {
  const scope = buildCodexAccountWindowStatsScope([account], ['account'], now)!;
  const stats = { requestCount: 3, inputTokens: 1, cachedInputTokens: 0, outputTokens: 1,
    totalTokens: 2, estimatedCostUsd: 15, sampleCostUsd: 10, sampleAt: (now - 30) * 1000 };
  const next = buildCodexAccountWindowStatsScope([{ ...account,
    quota: { ...account.quota!, hourly_percentage: 60, hourly_sampled_at_ms: now * 1000 },
  }], ['account'], now);
  const result = retainCodexAccountWindowStats({
    ready: true, scope: scope.key, sourceScope: scope, byAccountId: { account: { primary: stats, secondary: stats } },
  }, next);
  assert.equal(result.byAccountId.account.primary?.estimatedCostUsd, 15);
  assert.equal(estimateCodexWindowFullCostUsd(result.byAccountId.account.primary, 60), null);
  assert.equal(estimateCodexWindowFullCostUsd(result.byAccountId.account.secondary, 90), 100);
});
