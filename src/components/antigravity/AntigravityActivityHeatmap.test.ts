import assert from 'node:assert/strict';
import test from 'node:test';
import { renderToStaticMarkup } from 'react-dom/server';
import { loadHookModule } from '../../../tests/helpers/reactHookHarness';
import * as usageFormat from '../../utils/codexSessionUsageFormat';

function point(date: string, totalTokens: number) {
  return {
    date,
    totalTokens,
    inputTokens: totalTokens,
    outputTokens: 0,
    thinkingTokens: 0,
    cacheTokens: 0,
    turnCount: 1,
    conversationCount: 1,
    estimatedCostUsd: 0,
    level: 1,
  };
}

function renderHeatmap(now: Date, points: ReturnType<typeof point>[]) {
  class FixedDate extends Date {
    constructor(value?: number | string | Date) {
      super(value instanceof Date ? value.getTime() : value ?? now.getTime());
    }
  }
  const h = loadHookModule(new URL('./AntigravityActivityHeatmap.tsx', import.meta.url), {
    'react-i18next': {
      useTranslation: () => ({
        t: (_key: string, options: string | { defaultValue: string; count?: number; date?: string }) =>
          typeof options === 'string'
            ? options
            : options.defaultValue.replace('{{count}}', String(options.count)).replace('{{date}}', options.date ?? ''),
      }),
    },
    '../../utils/codexSessionUsageFormat': usageFormat,
  }, { Date: FixedDate });
  return renderToStaticMarkup(h.render(() => h.exports.AntigravityActivityHeatmap({
    points, selectedDate: null, onSelectDate() {}, lang: 'en',
  })));
}

function selectableDates(markup: string) {
  return [...markup.matchAll(/aria-label="(\d{4}-\d{2}-\d{2})/g)].map((match) => match[1]);
}

test('shows a selectable peak from the rolling year and ignores out-of-range usage', () => {
  const markup = renderHeatmap(new Date(2026, 11, 4, 12), [
    point('2025-12-04', 999),
    point('2025-12-05', 50),
    point('2026-02-07', 80),
    point('2026-12-04', 20),
    point('2026-12-05', 999),
  ]);
  const dates = selectableDates(markup);
  assert.ok(dates.includes('2026-02-07'));
  assert.equal(dates[0], '2025-12-05');
  assert.equal(dates[dates.length - 1], '2026-12-04');
  assert.match(markup, /3 active days/);
  assert.match(markup, /Peak 2026-02-07/);
});

test('renders 365 unique selectable days and pads each complete Sunday–Saturday week', () => {
  for (let day = 1; day <= 7; day += 1) {
    const markup = renderHeatmap(new Date(2026, 10, day, 12), []);
    const dates = selectableDates(markup);
    assert.equal(new Set(dates).size, 365);
    assert.equal(dates.length, 365);
    assert.equal(dates[0], `2025-11-0${day + 1}`);
    assert.equal(dates[dates.length - 1], `2026-11-0${day}`);
    assert.equal([...markup.matchAll(/class="ag-heatmap-col"/g)].length, 53);
    assert.equal([...markup.matchAll(/class="ag-heatmap-cell is-padding"/g)].length, 6);
  }
});
