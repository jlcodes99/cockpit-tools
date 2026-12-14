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

function renderHeatmap(
  now: Date,
  points: ReturnType<typeof point>[],
  viewport?: { scrollLeft: number; scrollWidth: number },
  selectedDate: string | null = null,
  inspect?: (grid: { props: { onKeyDown: (event: unknown) => void } }) => void,
) {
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
  return renderToStaticMarkup(h.render(() => {
    const heatmap = h.exports.AntigravityActivityHeatmap({
      points, selectedDate, onSelectDate() {}, lang: 'en',
    });
    const wrap = heatmap.props.children.find((child: { props: { className: string } }) =>
      child.props.className === 'ag-heatmap-grid-wrap');
    if (viewport) wrap.props.ref.current = viewport;
    inspect?.(wrap.props.children);
    return heatmap;
  }));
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

test('starts at the current week when the heatmap has a horizontal scroll viewport', () => {
  const viewport = { scrollLeft: 0, scrollWidth: 897 };
  renderHeatmap(new Date(2026, 11, 4, 12), [], viewport);
  assert.equal(viewport.scrollLeft, viewport.scrollWidth);
});

test('the heatmap has one tab stop on the selected day or today and labels each month once', () => {
  const now = new Date(2026, 11, 4, 12);
  for (const selected of [null, '2026-02-07', '2025-12-04']) {
    const markup = renderHeatmap(now, [], undefined, selected);
    const stops = markup.match(/<button[^>]*tabindex="0"[^>]*>/gi) ?? [];
    assert.equal(stops.length, 1);
    assert.equal(selectableDates(stops[0])[0], selected === '2026-02-07' ? selected : '2026-12-04');
    assert.equal((markup.match(/class="ag-heatmap-month"/g) ?? []).length, 12);
    assert.match(markup, />Jan<.*>Dec</);
  }
});

test('arrows move by day or week without wrapping past the year or intercepting activation', () => {
  let position = 364;
  const days = Array.from({ length: 365 }, (_, index) => ({ focus() { position = index; } }));
  renderHeatmap(new Date(2026, 11, 4, 12), [], undefined, null, ({ props }) => {
    function press(key: string, expected: number, handled = true) {
      let prevented = false;
      props.onKeyDown({
        key, target: days[position], currentTarget: { querySelectorAll: () => days },
        preventDefault() { prevented = true; },
      });
      assert.equal(prevented, handled, key);
      assert.equal(position, expected, key);
    }
    press('ArrowRight', 364);
    press('ArrowLeft', 357);
    press('ArrowUp', 356);
    press('ArrowDown', 357);
    press('Home', 0);
    press('ArrowUp', 0);
    press('ArrowRight', 7);
    press('End', 364);
    for (const key of ['Enter', ' ', 'Tab']) press(key, 364, false);
  });
});
