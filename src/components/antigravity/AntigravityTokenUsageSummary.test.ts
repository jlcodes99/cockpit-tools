import assert from 'node:assert/strict';
import test from 'node:test';
import { renderToStaticMarkup } from 'react-dom/server';
import { deferred, loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';

test('changing the usage range during a refresh clears stale totals and releases the refresh button', async () => {
  const totals = (totalTokens: number) => ({ summary: { kpi: { exact: { totalTokens } } } });
  const oldRefresh = deferred<ReturnType<typeof totals>>();
  const nextQuery = deferred<ReturnType<typeof totals>>();
  const syncs: string[] = [];
  let range = '30d';
  const t = (key: string, fallback?: string) => fallback ?? key;
  const hook = loadHookModule(new URL('./AntigravityTokenUsageSummary.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t, i18n: { language: 'en' } }) },
    '../../services/antigravityTokenUsageService': {
      useAntigravityUsageRange: () => [range, (next: string) => { range = next; }],
      getSavedAntigravityUsageRange: () => range,
      peekCachedAntigravitySummaryByPreset: () => null,
      hasRecentAntigravityTokenSync: () => false,
      queryAntigravityTokenUsage: ({ preset }: { preset: string }) =>
        preset === '30d' ? Promise.resolve(totals(321)) : nextQuery.promise,
      syncAntigravityTokenUsage: (_rebuild: boolean, { preset }: { preset: string }) => {
        syncs.push(preset);
        return oldRefresh.promise;
      },
    },
  });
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
