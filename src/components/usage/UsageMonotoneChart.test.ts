import assert from 'node:assert/strict';
import test from 'node:test';
import { renderToStaticMarkup } from 'react-dom/server';
import { loadHookModule } from '../../../tests/helpers/reactHookHarness';
import * as usageMonotoneMath from './usageMonotoneMath';
import type { UsageMonotoneChartProps } from './UsageMonotoneChart';

function chartMarkup(labels: string[], values: number[]): string {
  const chart = loadHookModule(new URL('./UsageMonotoneChart.tsx', import.meta.url), {
    './usageMonotoneMath': usageMonotoneMath,
  });
  const props: UsageMonotoneChartProps = {
    title: 'Usage',
    labels,
    series: [{ id: 'codex', label: 'Codex', color: 'red', values }],
    formatValue: String,
    emptyLabel: 'No usage',
  };
  return renderToStaticMarkup(chart.render(() => chart.exports.UsageMonotoneChart(props)));
}

test('renders a visible usage marker for a single bucket before hover', () => {
  const markup = chartMarkup(['10:00'], [100]);
  const marker = markup.match(/<circle\b[^>]*>/)?.[0];
  const tick = markup.match(/<text\b[^>]*x="([\d.]+)"[^>]*>10:00<\/text>/);
  assert.ok(marker);
  assert.ok(tick);
  assert.match(marker, new RegExp(`cx="${tick[1]}"`));
  assert.match(marker, /fill="red"/);
  assert.doesNotMatch(markup, /usage-editorial-chart__tooltip/);
});

test('renders multiple buckets as a curve and keeps the empty state for zero usage', () => {
  const markup = chartMarkup(['10:00', '11:00'], [50, 100]);
  assert.match(markup, /<path\b[^>]*d="M [^"]+ C /);
  assert.doesNotMatch(markup, /<circle\b/);
  assert.match(chartMarkup(['10:00'], [0]), /No usage/);
});
