import assert from 'node:assert/strict';
import test, { type TestContext } from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';
import type { CodexAccount } from '../types/codex';
import type { CodexLocalAccessAccountWindowQuery, CodexLocalAccessAccountWindowStats } from '../types/codexLocalAccess';
import * as accountWindowStats from '../utils/codexAccountWindowStats';

const usageCommitted = 'codex-local-access-usage-committed';

function renderOverview(
  t: TestContext,
  nativeVisible: boolean,
  read: (queries: CodexLocalAccessAccountWindowQuery[]) => Promise<CodexLocalAccessAccountWindowStats[]> = async () => [],
) {
  t.mock.timers.enable({ apis: ['Date', 'setTimeout', 'setInterval'], now: Date.UTC(2026, 11, 11) });
  const document = Object.assign(new EventTarget(), { visibilityState: 'visible' });
  const nativeWindow = new EventTarget();
  const listeners = new Map<string, () => void>();
  const intervals = new Set<ReturnType<typeof setInterval>>();
  const queries: CodexLocalAccessAccountWindowQuery[][] = [];
  const accounts = ['first', 'second'].map((id): CodexAccount => ({
    id, email: '', created_at: 0, last_used: 0,
    tokens: { id_token: '', access_token: '' },
    quota: {
      hourly_percentage: 50, weekly_percentage: 0,
      hourly_window_present: true, weekly_window_present: false,
    },
  }));
  const window = Object.assign(new EventTarget(), {
    setInterval(callback: () => void, duration: number) {
      const timer = setInterval(callback, duration);
      intervals.add(timer);
      return timer;
    },
    clearInterval(timer: ReturnType<typeof setInterval>) {
      intervals.delete(timer);
      clearInterval(timer);
    },
  });
  const harness = loadHookModule(new URL('./useCodexAccountWindowStats.ts', import.meta.url), {
    '../utils/accountSyncEvents': { CURRENT_ACCOUNT_CHANGED_EVENT: 'current-account-changed' },
    '../utils/tauriEventListener': {
      subscribeTauriEvent: (name: string, listener: () => void) => {
        listeners.set(name, listener);
        return () => { listeners.delete(name); };
      },
    },
    '../services/codexLocalAccessService': {
      queryCodexLocalAccessAccountWindowStats: (batch: CodexLocalAccessAccountWindowQuery[]) => {
        queries.push(batch);
        return read(batch);
      },
    },
    '../utils/codexAccountWindowStats': accountWindowStats,
    '../utils/mainWindowContentVisibility': {
      isMainWindowContentVisible: () => nativeVisible && document.visibilityState === 'visible',
      subscribeMainWindowContentVisibility: (listener: () => void) => {
        nativeWindow.addEventListener('visibilitychange', listener);
        return () => nativeWindow.removeEventListener('visibilitychange', listener);
      },
    },
  }, { Date, document, window });

  let active = true;
  let memberIds = ['first'];
  const render = () => harness.exports.useCodexAccountWindowStats(active, accounts, memberIds);
  harness.render(render);
  t.after(harness.unmount);

  return {
    queries, intervals,
    changeNativeVisibility(visible: boolean) {
      if (nativeVisible === visible) return;
      nativeVisible = visible;
      nativeWindow.dispatchEvent(new Event('visibilitychange'));
    },
    changeAccount(id: string) {
      memberIds = [id];
      return harness.flush();
    },
    focus() { window.dispatchEvent(new Event('focus')); },
    commitUsage() { listeners.get(usageCommitted)?.(); },
    deactivate() { active = false; harness.flush(); },
    async advance(ms: number) {
      t.mock.timers.tick(ms);
      await settlePromises();
      return harness.flush();
    },
  };
}

test('account window statistics start and stop with native window visibility', async (t) => {
  const overview = renderOverview(t, false);
  overview.focus();
  overview.commitUsage();
  await overview.advance(250);
  await overview.advance(30_000);
  assert.equal(overview.queries.length, 0);
  assert.equal(overview.intervals.size, 0);

  overview.changeNativeVisibility(true);
  overview.focus();
  overview.commitUsage();
  await overview.advance(250);
  assert.equal(overview.queries.length, 1);
  assert.equal(overview.intervals.size, 1);

  await overview.advance(30_000);
  await overview.advance(250);
  assert.equal(overview.queries.length, 2);

  overview.changeNativeVisibility(false);
  overview.commitUsage();
  await overview.advance(30_000);
  assert.equal(overview.queries.length, 2);
  assert.equal(overview.intervals.size, 0);

  overview.deactivate();
  overview.changeNativeVisibility(true);
  await overview.advance(30_000);
  assert.equal(overview.queries.length, 2);
  assert.equal(overview.intervals.size, 0);
});

test('hiding prevents a queued read and restoring refreshes only the latest account', async (t) => {
  const overview = renderOverview(t, true);
  overview.changeNativeVisibility(false);
  overview.changeAccount('second');
  overview.commitUsage();
  await overview.advance(5_000);
  assert.equal(overview.queries.length, 0);

  overview.changeNativeVisibility(true);
  overview.commitUsage();
  overview.focus();
  await overview.advance(250);
  assert.deepEqual(overview.queries.flat().map(({ accountId }) => accountId), ['second']);
});

test('restoring keeps an in-flight read serialized and discards obsolete account statistics', async (t) => {
  const previous = deferred<CodexLocalAccessAccountWindowStats[]>();
  const overview = renderOverview(t, true, async ([{ accountId, windowKey }]) => {
    if (accountId === 'first') return previous.promise;
    return [{
      accountId, windowKey, requestCount: 2, inputTokens: 1, cachedTokens: 0,
      outputTokens: 1, totalTokens: 2, estimatedCostUsd: 0,
    }];
  });
  await overview.advance(250);
  assert.equal(overview.queries.length, 1);

  overview.changeNativeVisibility(false);
  overview.changeAccount('second');
  overview.changeNativeVisibility(true);
  overview.changeNativeVisibility(false);
  overview.changeNativeVisibility(true);
  overview.focus();
  overview.commitUsage();
  await overview.advance(5_000);
  assert.equal(overview.queries.length, 1);
  previous.resolve([{
    accountId: 'first', windowKey: 'primary', requestCount: 17, inputTokens: 0,
    cachedTokens: 0, outputTokens: 0, totalTokens: 0, estimatedCostUsd: 0,
  }]);
  const pending = await overview.advance(0);
  assert.equal(pending.ready, false);
  const latest = await overview.advance(250);
  assert.equal(latest.byAccountId.second.primary.requestCount, 2);
  assert.equal(latest.byAccountId.first, undefined);
  assert.deepEqual(overview.queries.flat().map(({ accountId }) => accountId), ['first', 'second']);
});

test('Kimi cards query only active member windows and keep monthly counters distinct', async (t) => {
  const now = Date.UTC(2028, 2, 15, 12);
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const accounts = [{ id: 'kimi' }, { id: 'excluded' }] as CodexAccount[];
  const details = [
    ['interval', now + 3600000], ['weekly', now], ['monthly', Date.UTC(2028, 2, 31)],
    ['codeMonthly', Date.UTC(2028, 3, 1)],
  ].map(([key, end]) => ({ key: key + 'ExpiresAt', label: '', value: String(Number(end) / 1000) }));
  const state = { loading: false, summary: {
    mode: 'token_plan', planName: 'Kimi Code', details, modelStatsCount: 0, latencyMs: 0,
  } };
  const scope = accountWindowStats.buildCodexAccountWindowStatsScope(
    accounts, ['kimi'], now / 1000, { kimi: state, excluded: state });
  let snapshot = accountWindowStats.EMPTY_CODEX_ACCOUNT_WINDOW_STATS;
  const queries: CodexLocalAccessAccountWindowQuery[] = [];
  const reader = accountWindowStats.createCodexAccountWindowStatsReader({
    now: () => now, onChange: (value) => { snapshot = value; },
    read: async (batch) => {
      queries.push(...batch);
      return batch.map(({ accountId, windowKey }, index) => ({
        accountId, windowKey, requestCount: index + 1, totalTokens: 100, estimatedCostUsd: 6.92,
        inputTokens: 80, cachedTokens: 0, outputTokens: 20,
      }));
    },
  });
  t.after(reader.dispose);
  reader.setScope(scope);
  t.mock.timers.tick(250);
  await settlePromises();
  assert.deepEqual(queries.map(q => [q.accountId, q.windowKey, q.startAt]), [
    ['kimi', 'interval', now - 4 * 3600000],
    ['kimi', 'monthly', Date.UTC(2028, 1, 29)],
    ['kimi', 'codeMonthly', Date.UTC(2028, 2, 1)],
  ]);
  assert.equal(snapshot.byAccountId.kimi.interval?.estimatedCostUsd, 6.92);
  assert.equal(snapshot.byAccountId.kimi.monthly?.requestCount, 2);
  assert.equal(snapshot.byAccountId.kimi.codeMonthly?.requestCount, 3);
});

test('Kimi keeps the quota observation and the local valuation at the same cutoff', async (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const now = Date.UTC(2028, 2, 15, 12);
  const accounts = [{ id: 'kimi' }] as CodexAccount[];
  const observed = now - 60_000;
  const scope = (at: number | undefined, percent: string, error?: string) =>
    accountWindowStats.buildCodexAccountWindowStatsScope(accounts, ['kimi'], now / 1000, {
      kimi: { loading: false, error, updatedAt: at, summary: {
        mode: 'token_plan', planName: 'Kimi Code', modelStatsCount: 0, latencyMs: 0,
        details: [
          { key: 'intervalExpiresAt', label: '', value: String(now / 1000 + 3600) },
          { key: 'intervalRemainingPercent', label: '', value: percent },
          { key: 'monthlyRemainingPercent', label: '', value: '50' },
        ],
      } },
    });
  const queries: CodexLocalAccessAccountWindowQuery[] = [];
  let snap = accountWindowStats.EMPTY_CODEX_ACCOUNT_WINDOW_STATS;
  const reader = accountWindowStats.createCodexAccountWindowStatsReader({
    now: () => now, onChange: (value) => { snap = value; },
    read: async (batch) => {
      queries.push(...batch);
      return batch.map(({ accountId, windowKey }) => ({
        accountId, windowKey, requestCount: 2, totalTokens: 20,
        inputTokens: 10, cachedTokens: 0, outputTokens: 10,
        estimatedCostUsd: 15, sampleCostUsd: 10,
      }));
    },
  });
  t.after(reader.dispose);
  reader.setScope(scope(observed, '75'));
  t.mock.timers.tick(250);
  await settlePromises();
  assert.equal(queries.length, 1);
  assert.equal(queries[0].sampleAt, observed);
  const stats = snap.byAccountId.kimi.interval!;
  const { estimateCodexWindowFullCostUsd } = await import('../utils/codexWindowStats');
  assert.equal(stats.estimatedCostUsd, 15);
  assert.equal(estimateCodexWindowFullCostUsd(stats, 75), 40);
  for (const next of [scope(now, '50'), scope(undefined, '75'), scope(now, '75', 'offline')]) {
    const retained = accountWindowStats.retainCodexAccountWindowStats(snap, next);
    const current = retained.byAccountId.kimi.interval!;
    assert.equal(current.estimatedCostUsd, 15);
    assert.equal(estimateCodexWindowFullCostUsd(current, 50), null);
  }
});

// Adapted from JaJum’s regression in #4286 for the per-window millisecond snapshots.
test('official windows keep the quota observation and the local valuation at the same cutoff', async (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const now = Date.UTC(2028, 2, 15, 12);
  const observedSeconds = now / 1000 - 60;
  const account = (usageUpdatedAt: number | null, hourly: number): CodexAccount => ({
    id: 'official', email: '', created_at: 0, last_used: 0,
    tokens: { id_token: '', access_token: '' },
    quota: {
      hourly_sampled_at_ms: usageUpdatedAt == null ? null : usageUpdatedAt * 1000,
      weekly_sampled_at_ms: usageUpdatedAt == null ? null : usageUpdatedAt * 1000,
      hourly_percentage: hourly, weekly_percentage: 90,
      hourly_window_present: true, weekly_window_present: true,
      hourly_reset_time: now / 1000 + 3600, hourly_window_minutes: 300,
      weekly_reset_time: now / 1000 + 86400, weekly_window_minutes: 10080,
    },
  });
  const scope = (value: CodexAccount) =>
    accountWindowStats.buildCodexAccountWindowStatsScope([value], ['official'], now / 1000);
  const queries: CodexLocalAccessAccountWindowQuery[] = [];
  let snap = accountWindowStats.EMPTY_CODEX_ACCOUNT_WINDOW_STATS;
  const reader = accountWindowStats.createCodexAccountWindowStatsReader({
    now: () => now, onChange: (value) => { snap = value; },
    read: async (batch) => {
      queries.push(...batch);
      return batch.map(({ accountId, windowKey }) => ({
        accountId, windowKey, requestCount: 2, totalTokens: 20,
        inputTokens: 10, cachedTokens: 0, outputTokens: 10,
        estimatedCostUsd: 15, sampleCostUsd: 10,
      }));
    },
  });
  t.after(reader.dispose);
  reader.setScope(scope(account(observedSeconds, 75)));
  t.mock.timers.tick(250);
  await settlePromises();
  assert.equal(queries.length, 2);
  assert.deepEqual(queries.map((q) => q.sampleAt), [observedSeconds * 1000, observedSeconds * 1000]);
  const stats = snap.byAccountId.official.primary!;
  const { estimateCodexWindowFullCostUsd } = await import('../utils/codexWindowStats');
  assert.equal(stats.estimatedCostUsd, 15);
  assert.equal(estimateCodexWindowFullCostUsd(stats, 75), 40);
  // API key accounts display quota from another source: no sample cutoff.
  const apiKeyScope = scope({ ...account(observedSeconds, 75), auth_mode: 'apikey' });
  assert.deepEqual(apiKeyScope?.accounts[0].windows.map((w) => w.sampleAt), [null, null]);
  const planScope = scope({ ...account(observedSeconds, 75), api_provider_id: 'cockpit_chatgpt_plan' });
  assert.deepEqual(planScope?.accounts[0].windows.map((w) => w.sampleAt), [null, null]);
  const legacy = { ...account(null, 75), usage_updated_at: observedSeconds };
  assert.deepEqual(scope(legacy)?.accounts[0].windows.map((w) => w.sampleAt),
    [observedSeconds * 1000, observedSeconds * 1000]);
  assert.deepEqual(scope({ ...legacy, auth_mode: 'apikey' })?.accounts[0].windows.map((w) => w.sampleAt), [null, null]);
  // Windows observed at different times keep their own cutoffs.
  const split = account(observedSeconds, 75);
  split.quota!.weekly_sampled_at_ms = (observedSeconds - 3600) * 1000;
  assert.deepEqual(scope(split)?.accounts[0].windows.map((w) => w.sampleAt),
    [observedSeconds * 1000, (observedSeconds - 3600) * 1000]);
  for (const next of [scope(account(now / 1000, 50)), scope(account(null, 75))]) {
    const retained = accountWindowStats.retainCodexAccountWindowStats(snap, next);
    const current = retained.byAccountId.official.primary!;
    assert.equal(current.estimatedCostUsd, 15);
    assert.equal(estimateCodexWindowFullCostUsd(current, 50), null);
  }
});
