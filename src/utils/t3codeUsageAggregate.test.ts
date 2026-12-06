import assert from 'node:assert/strict';
import test from 'node:test';
import type { T3CodeUsageBucket, T3CodeUsageSummary } from '../types/t3codeUsage';
import { aggregateT3CodeUsage } from './t3codeUsageAggregate';

function bucket(day: string, hourStart: string | undefined, tokens: number, provider = 'codex'): T3CodeUsageBucket {
  return {
    day, hourStart, provider, model: 'fixture',
    totals: {
      uncachedInputTokens: tokens, cachedInputTokens: 0, cacheCreationTokens: 0,
      outputTokens: 0, reasoningTokens: 0,
    },
    costUsd: tokens / 100, cacheSavingsUsd: 0, records: 1, unpricedRecords: 0, sessions: 1,
  };
}

function aggregate(buckets: T3CodeUsageBucket[], hourly = true) {
  const summary: T3CodeUsageSummary = {
    contractVersion: 4, readAt: '2026-12-05T06:37:15.125Z', timeZone: 'UTC',
    sinceDay: '2026-12-04', untilDay: '2026-12-05', buckets, sources: [],
  };
  return aggregateT3CodeUsage(summary, { providerFilter: 'all', sourceScope: 'all', hourly });
}

test('the 24-hour chart fills missing hours between reported buckets on the original time grid', () => {
  const first = '2026-12-04T23:37:15.125Z';
  const last = '2026-12-05T03:37:15.125Z';
  const buckets = [
    bucket('2026-12-05', last, 50),
    bucket('2026-12-04', first, 25),
    bucket('2026-12-05', '2026-12-05T00:37:15.125Z', 25, 'claude'),
  ];
  const result = aggregate(buckets);

  assert.deepEqual(result.periodKeys, [
    first, '2026-12-05T00:37:15.125Z', '2026-12-05T01:37:15.125Z',
    '2026-12-05T02:37:15.125Z', last,
  ]);
  assert.deepEqual(result.seriesByProvider.codex, {
    tokens: [25, 0, 0, 0, 50], cost: [0.25, 0, 0, 0, 0.5],
  });
  assert.deepEqual(result.seriesByProvider.claude, {
    tokens: [0, 25, 0, 0, 0], cost: [0, 0.25, 0, 0, 0],
  });
  assert.equal(result.totals.totalTokens, 100);
  assert.equal(result.totalCostUsd, 1);
  assert.equal(result.totalRecords, 3);
  assert.deepEqual(result.byDay.map(row => [row.periodKey, row.totalTokens]), [
    [last, 50], ['2026-12-05T00:37:15.125Z', 25], [first, 25],
  ]);
  assert.deepEqual(aggregate(buckets, false).seriesByProvider.codex.tokens, [25, 50]);
});

test('hourly buckets use elapsed time across a fall-back offset change', () => {
  const first = '2026-11-01T01:37:15.125-04:00';
  const last = '2026-11-01T02:37:15.125-05:00';
  const result = aggregate([bucket('2026-11-01', last, 25), bucket('2026-11-01', first, 50)]);
  assert.deepEqual(result.periodKeys, [first, '2026-11-01T06:37:15.125Z', last]);
  assert.deepEqual(result.seriesByProvider.codex.tokens, [50, 0, 25]);
});

test('hourly chart preserves empty, single, and legacy reports without inventing hourly buckets', () => {
  assert.deepEqual(aggregate([]).periodKeys, []);
  const first = '2026-12-04T23:37:15.125Z';
  const report = [bucket('2026-12-04', first, 25)];
  assert.deepEqual(aggregate(report).periodKeys, [first]);

  const legacy = aggregate([...report, bucket('2026-12-05', undefined, 50)]);
  assert.deepEqual(legacy.periodKeys, [first, '2026-12-05']);
  assert.deepEqual(legacy.seriesByProvider.codex.tokens, [25, 50]);

  for (const unusual of [
    '2026-12-05T03:38:15.125Z',
    '2026-12-05T03:37:15.125',
    '2026-12-05T99:37:15.125Z',
    '2026-12-06T00:37:15.125Z',
  ]) {
    const result = aggregate([...report, bucket('2026-12-05', unusual, 50)]);
    assert.deepEqual(result.periodKeys, [first, unusual], unusual);
    assert.deepEqual(result.seriesByProvider.codex.tokens, [25, 50], unusual);
  }
});
