import assert from 'node:assert/strict';
import test from 'node:test';
import { renderToStaticMarkup } from 'react-dom/server';
import { loadHookModule } from '../../../tests/helpers/reactHookHarness';
import type { QuotaHistory } from './codexQuotaHistoryChart';

test('changes-only quota history retains lost and restored readings without a numeric delta', () => {
  const details = loadHookModule(new URL('./CodexQuotaHistoryDetails.tsx', import.meta.url), {
    'react-i18next': {
      useTranslation: () => ({ t: (key: string) => key, i18n: { language: 'en' } }),
    },
    '../PaginationControls': { PaginationControls: () => null },
  });
  const readings = [
    [50, null], [50, null], [null, null], [null, 80], [null, 80], [50, 80],
    [0, 80], [0, null], [0, null], [0, 0], [0, 0], [0, 10],
  ] as const;
  const history: QuotaHistory = {
    points: readings.map(([shortRemaining, weeklyRemaining], index) => {
      const time = Date.UTC(2026, 0, 1, 0, index * 5);
      return { observedAt: time, bucketStart: time, shortRemaining, weeklyRemaining };
    }),
    shortConsumed: 50,
    weeklyConsumed: null,
    intervalMinutes: 5,
  };
  const render = (onlyChanges: boolean) =>
    renderToStaticMarkup(details.render(() => details.exports.CodexQuotaHistoryDetails({
      history, onlyChanges, onOnlyChangesChange: () => {},
    })));
  const getTimes = (markup: string) =>
    [...markup.matchAll(/<time dateTime="([^"]+)"/g)].map((match) => match[1]);

  const changed = render(true);
  assert.deepEqual(getTimes(changed), [11, 9, 7, 6, 5, 3, 2, 0].map((index) =>
    new Date(history.points[index].observedAt).toISOString()));
  assert.deepEqual([...changed.matchAll(/data-direction="(up|down)"[^>]*>([^<]+)</g)]
    .map((match) => match.slice(1)), [['up', '+10%'], ['down', '-50%']]);
  assert.equal(getTimes(render(false)).length, readings.length);
});
