import assert from 'node:assert/strict';
import test from 'node:test';
import { renderToStaticMarkup } from 'react-dom/server';
import { deferred, loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';

const totals = (totalTokens: number) => ({ summary: { kpi: { exact: { totalTokens } } } });
const translate = (key: string, fallback?: string) => fallback ?? key;

test('changing the usage range during a refresh clears stale totals and releases the refresh button', async (context) => {
  const oldRefresh = deferred<ReturnType<typeof totals>>();
  const nextQuery = deferred<ReturnType<typeof totals>>();
  const syncs: string[] = [];
  let range = '30d';
  const hook = loadHookModule(new URL('./AntigravityTokenUsageSummary.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: translate, i18n: { language: 'en' } }) },
    '../SingleSelectFilterDropdown': { SingleSelectFilterDropdown: () => null },
    '../../services/antigravityTokenUsageService': {
      useAntigravityUsageRange: () => [range, (next: string) => { range = next; }],
      peekCachedAntigravitySummaryByPreset: () => null,
      readCachedAntigravityUsageOverview: async () => null,
      hasRecentAntigravityTokenSync: () => false,
      queryAntigravityTokenUsage: ({ preset }: { preset: string }) =>
        preset === '30d' ? Promise.resolve(totals(321)) : nextQuery.promise,
      syncAntigravityTokenUsage: (_rebuild: boolean, { preset }: { preset: string }) => {
        syncs.push(preset);
        return oldRefresh.promise;
      },
    },
  });
  context.after(hook.unmount);
  hook.render(() => hook.exports.AntigravityTokenUsageSummary({ onOpenDetail() {} }));
  await settlePromises();
  const refreshing = renderToStaticMarkup(hook.flush());
  assert.match(refreshing, />321</);
  assert.match(refreshing, /disabled=""/);

  range = 'today';
  const pending = renderToStaticMarkup(hook.flush());
  assert.doesNotMatch(pending, />321<|disabled=""/);
  assert.match(pending, /Scanning/);
  nextQuery.resolve(totals(17));
  await settlePromises();
  oldRefresh.resolve(totals(999));
  await settlePromises();
  const current = renderToStaticMarkup(hook.flush());
  assert.match(current, />17</);
  assert.doesNotMatch(current, />999<|disabled=""|Scanning|Updating/);
  assert.deepEqual(syncs, ['30d']);
});

test('a superseded startup query cannot trigger a refresh for its old range', async (context) => {
  const initialQuery = deferred<ReturnType<typeof totals>>();
  const nextQuery = deferred<ReturnType<typeof totals>>();
  const syncs: string[] = [];
  let range = '30d';
  const hook = loadHookModule(new URL('./AntigravityTokenUsageSummary.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: translate, i18n: { language: 'en' } }) },
    '../SingleSelectFilterDropdown': { SingleSelectFilterDropdown: () => null },
    '../../services/antigravityTokenUsageService': {
      useAntigravityUsageRange: () => [range],
      peekCachedAntigravitySummaryByPreset: () => null,
      readCachedAntigravityUsageOverview: async () => null,
      hasRecentAntigravityTokenSync: () => false,
      queryAntigravityTokenUsage: ({ preset }: { preset: string }) =>
        preset === '30d' ? initialQuery.promise : nextQuery.promise,
      syncAntigravityTokenUsage: async (_rebuild: boolean, { preset }: { preset: string }) => {
        syncs.push(preset);
        return totals(25);
      },
    },
  });
  context.after(hook.unmount);
  hook.render(() => hook.exports.AntigravityTokenUsageSummary({ onOpenDetail() {} }));
  range = 'today';
  hook.flush();

  initialQuery.resolve(totals(321));
  await settlePromises();
  assert.deepEqual(syncs, []);
  assert.match(renderToStaticMarkup(hook.flush()), /Scanning/);

  nextQuery.resolve(totals(17));
  await settlePromises();
  assert.deepEqual(syncs, ['today']);
  assert.match(renderToStaticMarkup(hook.flush()), />25</);
});

test('the cold account card paints its saved KPI before the background scan completes', async context => {
  const refresh = deferred<ReturnType<typeof totals>>();
  let syncs = 0;
  const hook = loadHookModule(new URL('./AntigravityTokenUsageSummary.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: translate, i18n: { language: 'en' } }) },
    '../SingleSelectFilterDropdown': { SingleSelectFilterDropdown: () => null },
    '../../services/antigravityTokenUsageService': {
      useAntigravityUsageRange: () => ['30d'],
      peekCachedAntigravitySummaryByPreset: () => null,
      readCachedAntigravityUsageOverview: async () => totals(77).summary.kpi,
      hasRecentAntigravityTokenSync: () => false,
      queryAntigravityTokenUsage: async () => { throw new Error('Expected the direct background sync'); },
      syncAntigravityTokenUsage: () => { syncs++; return refresh.promise; },
    },
  });
  context.after(hook.unmount);
  hook.render(() => hook.exports.AntigravityTokenUsageSummary({ onOpenDetail() {} }));
  await settlePromises();
  assert.equal(syncs, 1);
  assert.match(renderToStaticMarkup(hook.flush()), />77</);
  assert.match(renderToStaticMarkup(hook.flush()), /Updating/);
  refresh.resolve(totals(88));
  await settlePromises();
  assert.equal(syncs, 1);
  assert.match(renderToStaticMarkup(hook.flush()), />88</);
});

test('a failed cold refresh leaves the saved figures visible and reports the failure', async context => {
  const hook = loadHookModule(new URL('./AntigravityTokenUsageSummary.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({
      t: (key: string, vars?: { error: string }) => vars?.error ? String(vars.error) : key,
      i18n: { language: 'en' },
    }) },
    '../SingleSelectFilterDropdown': { SingleSelectFilterDropdown: () => null },
    '../../services/antigravityTokenUsageService': {
      useAntigravityUsageRange: () => ['today'],
      peekCachedAntigravitySummaryByPreset: () => null,
      readCachedAntigravityUsageOverview: async () => totals(73).summary.kpi,
      hasRecentAntigravityTokenSync: () => false,
      syncAntigravityTokenUsage: async () => { throw new Error('Fixture scan unavailable'); },
    },
  });
  context.after(hook.unmount);
  hook.render(() => hook.exports.AntigravityTokenUsageSummary({ onOpenDetail() {} }));
  await settlePromises();

  const current = renderToStaticMarkup(hook.flush());
  assert.match(current, />73</);
  assert.match(current, /role="alert"/);
  assert.match(current, /Fixture scan unavailable/);
  assert.doesNotMatch(current, /disabled=""/);
});
