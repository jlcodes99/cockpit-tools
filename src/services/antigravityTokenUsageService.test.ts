import assert from 'node:assert/strict';
import { test } from 'node:test';
import { deferred, loadHookModule } from '../../tests/helpers/reactHookHarness';
import { normalizeAntigravityUsageRange } from './antigravityTokenUsageService';
import type { DashboardQueryRequest } from '../types/antigravityTokenUsage';
import { isMainWindowNavigablePage } from '../types/navigation';
import { resolvePlatformIdFromPage } from '../utils/accountSyncEvents';

test('normalizeAntigravityUsageRange preserves valid presets and falls back to 30d', () => {
  assert.equal(normalizeAntigravityUsageRange('today'), 'today');
  assert.equal(normalizeAntigravityUsageRange('7d'), '7d');
  assert.equal(normalizeAntigravityUsageRange('30d'), '30d');
  assert.equal(normalizeAntigravityUsageRange('month'), 'month');
  assert.equal(normalizeAntigravityUsageRange('all'), 'all');
  assert.equal(normalizeAntigravityUsageRange('invalid'), '30d');
  assert.equal(normalizeAntigravityUsageRange(null), '30d');
  assert.equal(normalizeAntigravityUsageRange(undefined), '30d');
});

test('Antigravity reports are navigable without changing the floating card target', () => {
  for (const page of ['antigravity-usage', 'antigravity-forecast']) {
    assert.equal(isMainWindowNavigablePage(page), true);
    assert.equal(resolvePlatformIdFromPage(page), null);
  }
});

test('local usage queries let Rust choose the time zone and do not reuse fixed-offset results', async () => {
  const localResult = { source: 'local' };
  const fixedResult = { source: 'fixed' };
  const { exports: service } = loadHookModule(new URL('./antigravityTokenUsageService.ts', import.meta.url), {
    '@tauri-apps/api/core': {
      invoke: async (_command: string, { query }: { query: DashboardQueryRequest }) => {
        if ('tzOffsetMinutes' in query) {
          assert.equal(query.tzOffsetMinutes, 0);
          return fixedResult;
        }
        return localResult;
      },
    },
  });
  const local = { preset: 'today' };
  const fixed = { ...local, tzOffsetMinutes: 0 };
  assert.equal(await service.queryAntigravityTokenUsage(fixed), fixedResult);
  assert.equal(service.peekCachedAntigravitySummaryByPreset('today'), null);
  assert.equal(await service.queryAntigravityTokenUsage(local), localResult);
  assert.equal(service.peekCachedAntigravityTokenUsage(local), localResult);
  assert.equal(service.peekCachedAntigravityTokenUsage(fixed), fixedResult);
  assert.equal(service.peekCachedAntigravitySummaryByPreset('today'), localResult);
});

test('changing the local zone during a query refreshes the result and midnight expires both caches', async () => {
  let zone = 'America/New_York';
  let now = Date.parse('2026-12-07T12:00:00Z');
  class CalendarDate extends Date {
    constructor(value = now) { super(value); }
  }
  const before = deferred<{ zone: string }>();
  const after = { zone: 'America/Lima' };
  let calls = 0;
  const { exports: service } = loadHookModule(new URL('./antigravityTokenUsageService.ts', import.meta.url), {
    '@tauri-apps/api/core': { invoke: () => ++calls === 1 ? before.promise : Promise.resolve(after) },
  }, {
    Date: CalendarDate,
    Intl: { DateTimeFormat: () => ({ resolvedOptions: () => ({ timeZone: zone }) }) },
  });
  const query = { preset: 'today' };
  const loading = service.queryAntigravityTokenUsage(query);
  zone = after.zone;
  before.resolve({ zone: 'America/New_York' });
  assert.equal(await loading, after);
  assert.equal(calls, 2);
  assert.equal(service.peekCachedAntigravityTokenUsage(query), after);
  assert.equal(service.peekCachedAntigravitySummaryByPreset('today'), after);
  now += 86_400_000;
  assert.equal(service.peekCachedAntigravityTokenUsage(query), null);
  assert.equal(service.peekCachedAntigravitySummaryByPreset('today'), null);
});

test('reads started before a successful sync cannot repopulate either usage cache', async () => {
  for (const rebuild of [false, true]) {
    const previous = deferred<{ files: number }>();
    const current = { files: 42 };
    const { exports: service } = loadHookModule(new URL('./antigravityTokenUsageService.ts', import.meta.url), {
      '@tauri-apps/api/core': {
        invoke: (command: string) =>
          command === 'antigravity_sync_token_usage' ? Promise.resolve(current) : previous.promise,
      },
    });
    const query = { preset: '7d' };
    const other = { preset: 'today' };
    const reads = [service.queryAntigravityTokenUsage(query), service.queryAntigravityTokenUsage(other)];
    await service.syncAntigravityTokenUsage(rebuild, query);
    previous.resolve({ files: 30 });
    await Promise.all(reads);
    assert.equal(service.peekCachedAntigravityTokenUsage(query), current);
    assert.equal(service.peekCachedAntigravitySummaryByPreset(query.preset), current);
    assert.equal(service.peekCachedAntigravityTokenUsage(other), null);
    assert.equal(service.peekCachedAntigravitySummaryByPreset(other.preset), null);
  }
});

test('a late query from the previous data folder cannot repopulate the dashboard or preset cache', async () => {
  const previous = deferred<{ settings: { effectiveDataDir: string } }>();
  const current = { settings: { effectiveDataDir: 'new' } };
  const { exports: service } = loadHookModule(new URL('./antigravityTokenUsageService.ts', import.meta.url), {
    '@tauri-apps/api/core': {
      invoke: (command: string) =>
        command === 'antigravity_set_token_usage_data_dir' ? Promise.resolve(current) : previous.promise,
    },
  });
  const query = { preset: '7d' };
  const reading = service.queryAntigravityTokenUsage(query);
  await service.setAntigravityTokenUsageDataDir('new', query);
  previous.resolve({ settings: { effectiveDataDir: 'old' } });
  await reading;
  assert.equal(service.peekCachedAntigravityTokenUsage(query), current);
  assert.equal(service.peekCachedAntigravitySummaryByPreset(query.preset), current);
});

test('incremental sync after the folder switch starts a new scan and caches only the current folder', async () => {
  const previous = deferred<{ settings: { effectiveDataDir: string } }>();
  const current = { settings: { effectiveDataDir: 'new' } };
  let scans = 0;
  const { exports: service } = loadHookModule(new URL('./antigravityTokenUsageService.ts', import.meta.url), {
    '@tauri-apps/api/core': {
      invoke: (command: string) => {
        if (command === 'antigravity_set_token_usage_data_dir') return Promise.resolve(current);
        assert.equal(command, 'antigravity_sync_token_usage');
        return ++scans === 1 ? previous.promise : Promise.resolve(current);
      },
    },
  });
  const query = { preset: 'month' };
  const scanningPrevious = service.syncAntigravityTokenUsage(false, query);
  await service.setAntigravityTokenUsageDataDir(null, query);
  const scanningCurrent = service.syncAntigravityTokenUsage(false, query);
  assert.equal(scans, 2);
  assert.equal(await scanningCurrent, current);
  previous.resolve({ settings: { effectiveDataDir: 'old' } });
  await scanningPrevious;
  assert.equal(service.peekCachedAntigravityTokenUsage(query), current);
  assert.equal(service.peekCachedAntigravitySummaryByPreset(query.preset), current);
});

test('browsing usage history releases old pages while preserving the current summary', async () => {
  const { exports: service } = loadHookModule(new URL('./antigravityTokenUsageService.ts', import.meta.url), {
    '@tauri-apps/api/core': {
      invoke: async (_: string, { query }: { query: DashboardQueryRequest }) => ({
        summary: { kpi: { totalTokens: 101 } },
        conversations: { page: query.page },
        settings: {},
      }),
    },
  });
  const query = (page: number) => ({ preset: '30d', page });
  for (let page = 1; page <= 32; page++) await service.queryAntigravityTokenUsage(query(page));
  assert.equal(service.peekCachedAntigravityTokenUsage(query(1)), null);
  assert.equal(service.peekCachedAntigravityTokenUsage(query(32)).conversations.page, 32);
  assert.equal(service.peekCachedAntigravityTokenUsage(query(31)).conversations.page, 31);
  assert.equal(service.peekCachedAntigravitySummaryByPreset('30d').summary.kpi.totalTokens, 101);
});
