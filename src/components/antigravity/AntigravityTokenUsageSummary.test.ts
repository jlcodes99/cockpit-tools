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
