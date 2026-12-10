import assert from 'node:assert/strict';
import test from 'node:test';
import type { T3CodeUsageBucket, T3CodeUsageSource, T3CodeUsageSummary } from '../types/t3codeUsage';
import { aggregateT3CodeUsage, isSourcePathWithinT3StateDir } from './t3codeUsageAggregate';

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

function usageSummary(buckets: T3CodeUsageBucket[], sources: T3CodeUsageSource[] = []): T3CodeUsageSummary {
  return {
    contractVersion: 4, readAt: '2026-12-05T06:37:15.125Z', timeZone: 'UTC',
    sinceDay: '2026-12-04', untilDay: '2026-12-05', buckets, sources,
  };
}

function aggregate(buckets: T3CodeUsageBucket[], hourly = true) {
  return aggregateT3CodeUsage(usageSummary(buckets), { providerFilter: 'all', sourceScope: 'all', hourly });
}

test('T3 directory scope counts usage and sessions from the exact POSIX directory tree', () => {
  const fixtures = [
    { sourcePath: '/data/T3/codex', tokens: 100, sessions: 1 },
    { sourcePath: '/data/t3/codex', tokens: 200, sessions: 2 },
    { sourcePath: '/data/T3-backup/codex', tokens: 400, sessions: 4 },
  ];
  const buckets = fixtures.map(({ sourcePath, tokens }) => ({
    ...bucket('2026-12-05', undefined, tokens), sourcePath,
  }));
  const sources: T3CodeUsageSource[] = fixtures.map(({ sourcePath, sessions }) => ({
    fingerprint: { hostId: 'fixture', provider: 'codex', resolvedHomePath: sourcePath, volumeId: 'fixture' },
    status: 'ok', scannedFiles: sessions, skippedFiles: 0, malformedRecords: sessions,
    distinctSessions: sessions, message: null,
  }));
  const report = usageSummary(buckets, sources);
  const options = { providerFilter: 'all', stateDir: '/data/T3/', hourly: false };

  const scoped = aggregateT3CodeUsage(report, { ...options, sourceScope: 't3_only' });
  assert.equal(scoped.totals.totalTokens, 100);
  assert.equal(scoped.totalCostUsd, 1);
  assert.equal(scoped.totalRecords, 1);
  assert.equal(scoped.totalSessions, 1);
  assert.equal(scoped.malformedRecords, 1);

  const all = aggregateT3CodeUsage(report, { ...options, sourceScope: 'all' });
  assert.equal(all.totals.totalTokens, 700);
  assert.equal(all.totalCostUsd, 7);
  assert.equal(all.totalRecords, 3);
  assert.equal(all.totalSessions, 7);
  assert.equal(all.malformedRecords, 7);
});

test('scanned sources without buckets still count as available providers within their scope', () => {
  const source = (provider: string, resolvedHomePath: string): T3CodeUsageSource => ({
    fingerprint: { hostId: 'fixture', provider, resolvedHomePath, volumeId: 'fixture' },
    status: 'ok', scannedFiles: 1, skippedFiles: 0, malformedRecords: 0,
    distinctSessions: 0, message: null,
  });
  const report = usageSummary([], [
    source('codex', '/external/codex'),
    source('claude', '/data/t3/claude'),
  ]);
  const scoped = aggregateT3CodeUsage(report, {
    providerFilter: 'claude', stateDir: '/data/t3', sourceScope: 't3_only', hourly: false,
  });
  assert.deepEqual(scoped.availableProviders, ['claude']);
  assert.equal(scoped.activeProviderFilter, 'claude');
  assert.equal(scoped.totals.totalTokens, 0);
});

test('directory scope recognizes POSIX roots and preserves literal backslashes and spaces', () => {
  assert.equal(isSourcePathWithinT3StateDir('/data/T3', '/data/T3/'), true);
  assert.equal(isSourcePathWithinT3StateDir('/data/T3/codex', '/'), true);
  assert.equal(isSourcePathWithinT3StateDir('/data/T3\\codex', '/data/T3'), false);
  assert.equal(isSourcePathWithinT3StateDir('/data/T3 /codex', '/data/T3 '), true);
  assert.equal(isSourcePathWithinT3StateDir('/data/T3/codex', '/data/T3 '), false);
  assert.equal(isSourcePathWithinT3StateDir(undefined, '/data/T3'), false);
});

test('directory scope accepts equivalent drive and UNC paths from Windows', () => {
  assert.equal(isSourcePathWithinT3StateDir('c:/DATA/T3/codex', 'C:\\Data\\t3\\'), true);
  assert.equal(isSourcePathWithinT3StateDir('c:/DATA/T3-backup/codex', 'C:\\Data\\t3\\'), false);
  assert.equal(isSourcePathWithinT3StateDir('C:\\Data\\T3\\codex', 'c:/'), true);
  assert.equal(isSourcePathWithinT3StateDir('D:\\Data\\T3\\codex', 'c:/'), false);
  assert.equal(isSourcePathWithinT3StateDir('//nas/Share/T3/codex', '\\\\NAS\\SHARE\\t3\\'), true);
  assert.equal(isSourcePathWithinT3StateDir('//nas/share/T3/codex', '//nas/share-other/T3'), false);
  assert.equal(isSourcePathWithinT3StateDir('\\\\?\\C:\\DATA\\T3\\codex', 'C:\\Data\\t3'), true);
  assert.equal(isSourcePathWithinT3StateDir('\\\\?\\UNC\\NAS\\Share\\T3\\codex', '//nas/share/t3'), true);
});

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
