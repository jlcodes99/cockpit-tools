import assert from 'node:assert/strict';
import test from 'node:test';
import { isValidElement, type ReactNode } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { loadHookModule } from '../../../tests/helpers/reactHookHarness';
import type { UsageTrendPoint } from './CodexUsageTrend';
import * as usageMonotoneMath from '../usage/usageMonotoneMath';
import * as usageFormat from '../../utils/codexSessionUsageFormat';

function findRequestToggle(node: ReactNode): (() => void) | undefined {
  if (Array.isArray(node)) return node.map(findRequestToggle).find(Boolean);
  if (!isValidElement<{ children?: ReactNode; onClick?: () => void }>(node)) return undefined;
  if (node.type === 'button' && node.props.children === 'Requests') return node.props.onClick;
  return findRequestToggle(node.props.children);
}

test('token curves use the measured intervals and a separate running total, including plateaus', (t) => {
  const chart = loadHookModule(new URL('./CodexUsageTrend.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key, i18n: { language: 'en' } }) },
    '../usage/usageMonotoneMath': usageMonotoneMath,
    '../../utils/codexSessionUsageFormat': usageFormat,
  });
  t.after(chart.unmount);
  const hours = [0, 1, 2, 4, 5];
  const points: UsageTrendPoint[] = [0, 40, 0, 0, 60].map((totalTokens, index) => ({
    bucketStart: Date.UTC(2026, 11, 1, hours[index]),
    usage: { totalTokens, requestCount: 1, estimatedCostUsd: 0 },
  }));
  const markup = renderToStaticMarkup(chart.render(() => chart.exports.CodexUsageTrend({
    statsWindow: { trend: points, trendHourly: true },
  })));
  assert.doesNotMatch(markup, /period-bar/);
  const period = markup.match(/class="codex-usage-trend__period-line" d="([^"]+)"/)?.[1];
  const cumulative = markup.match(/class="codex-usage-trend__cumulative-line" d="([^"]+)"/)?.[1];
  assert.ok(period && cumulative);
  for (const [path, values] of [[period, [0, 40, 0, 0, 60]], [cumulative, [0, 40, 40, 40, 100]]] as const) {
    const segments = path.split(' C ').map(part => part.match(/-?\d+(?:\.\d+)?/g)?.map(Number) ?? []);
    assert.equal(segments.length, points.length);
    const [left, bottom] = segments[0];
    const [, , , , right, top] = segments[segments.length - 1];
    assert.ok(bottom > top && right > left);
    for (let i = 1; i < segments.length; i++) {
      const [, firstY, , secondY, x, y] = segments[i];
      const previous = segments[i - 1];
      const previousY = previous[previous.length - 1];
      assert.ok(Math.abs(x - (left + (right - left) * hours[i] / 5)) < 0.01);
      assert.ok(Math.abs(y - (bottom - (bottom - top) * values[i] / values[4])) < 0.01);
      for (const control of [firstY, secondY]) {
        assert.ok(control >= Math.min(previousY, y) && control <= Math.max(previousY, y));
      }
    }
  }

  for (const point of [points[0], points[1]]) {
    const single = renderToStaticMarkup(chart.render(() => chart.exports.CodexUsageTrend({ points: [point] })));
    assert.doesNotMatch(single, /period-line|cumulative-line|period-bar/);
    assert.match(single, /codex-usage-trend__cumulative-point/);
    assert.match(single, /codex-usage-trend__point/);
  }
});

test('keeps the request trend flat between two equally quiet days after a spike', () => {
  const chart = loadHookModule(new URL('./CodexUsageTrend.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key, i18n: { language: 'en' } }) },
    '../usage/usageMonotoneMath': usageMonotoneMath,
    '../../utils/codexSessionUsageFormat': usageFormat,
  });
  const points: UsageTrendPoint[] = [1, 100, 1, 1].map((requestCount, index) => ({
    bucketStart: Date.UTC(2026, 11, index + 1),
    usage: { totalTokens: requestCount, requestCount, estimatedCostUsd: requestCount / 1000 },
  }));
  const render = () => chart.exports.CodexUsageTrend({ points, labels: { requestCount: 'Requests' } });
  const selectRequests = findRequestToggle(chart.render(render));
  assert.ok(selectRequests);
  selectRequests();

  const markup = renderToStaticMarkup(chart.flush());
  const path = markup.match(/class="codex-usage-trend__line" d="([^"]+)"/)?.[1];
  assert.ok(path);
  const [previousSegment, lastSegment] = path.split(' C ').slice(-2);
  const previous = previousSegment?.match(/-?\d+(?:\.\d+)?/g)?.map(Number);
  const last = lastSegment?.match(/-?\d+(?:\.\d+)?/g)?.map(Number);
  assert.ok(previous && last?.length === 6);
  const quietDayY = previous[previous.length - 1];
  assert.deepEqual([last[1], last[3], last[5]], [quietDayY, quietDayY, quietDayY]);
});

test('clamps every cubic control point within each unequal segment and skips degenerate single-point paths', () => {
  const chart = loadHookModule(new URL('./CodexUsageTrend.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key, i18n: { language: 'en' } }) },
    '../usage/usageMonotoneMath': usageMonotoneMath,
    '../../utils/codexSessionUsageFormat': usageFormat,
  });

  for (const sequence of [
    [2, 95, 8, 40, 3],
    [80, 5, 60, 4, 55],
  ]) {
    const points: UsageTrendPoint[] = sequence.map((requestCount, index) => ({
      bucketStart: Date.UTC(2026, 11, index + 1),
      usage: { totalTokens: requestCount, requestCount, estimatedCostUsd: requestCount / 100 },
    }));
    const selectRequests = findRequestToggle(
      chart.render(() => chart.exports.CodexUsageTrend({ points, labels: { requestCount: 'Requests' } })),
    );
    assert.ok(selectRequests);
    selectRequests();

    const markup = renderToStaticMarkup(chart.flush());
    const path = markup.match(/class="codex-usage-trend__line" d="([^"]+)"/)?.[1];
    assert.ok(path);
    const segments = path.split(' C ');
    const startCoords = segments[0]?.match(/-?\d+(?:\.\d+)?/g)?.map(Number);
    assert.ok(startCoords?.length === 2);
    let prevY = startCoords[1];
    for (const seg of segments.slice(1)) {
      const nums = seg.match(/-?\d+(?:\.\d+)?/g)?.map(Number);
      assert.ok(nums?.length === 6);
      const [, c1y, , c2y, , nextY] = nums;
      const low = Math.min(prevY, nextY);
      const high = Math.max(prevY, nextY);
      assert.ok(c1y >= low && c1y <= high, `c1y ${c1y} outside [${low}, ${high}]`);
      assert.ok(c2y >= low && c2y <= high, `c2y ${c2y} outside [${low}, ${high}]`);
      prevY = nextY;
    }
    chart.unmount();
  }

  const singleChart = loadHookModule(new URL('./CodexUsageTrend.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key, i18n: { language: 'en' } }) },
    '../usage/usageMonotoneMath': usageMonotoneMath,
    '../../utils/codexSessionUsageFormat': usageFormat,
  });
  const singlePoint: UsageTrendPoint[] = [{
    bucketStart: Date.UTC(2026, 11, 1),
    usage: { totalTokens: 12, requestCount: 12, estimatedCostUsd: 0.12 },
  }];
  const selectSingleRequests = findRequestToggle(
    singleChart.render(() => singleChart.exports.CodexUsageTrend({ points: singlePoint, labels: { requestCount: 'Requests' } })),
  );
  assert.ok(selectSingleRequests);
  selectSingleRequests();
  const singleMarkup = renderToStaticMarkup(singleChart.flush());
  assert.equal(singleMarkup.includes('codex-usage-trend__line'), false);
  assert.equal(singleMarkup.includes('codex-usage-trend__point'), true);
  singleChart.unmount();
});

test('sparse hours keep time and value together without crowding the last bucket on resize', (t) => {
  const wrap = { clientWidth: 960 };
  let resize: () => void = () => {};
  const chart = loadHookModule(new URL('./CodexUsageTrend.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key, i18n: { language: 'zh-CN' } }) },
    '../usage/usageMonotoneMath': usageMonotoneMath,
    '../../utils/codexSessionUsageFormat': usageFormat,
  }, {
    ResizeObserver: class {
      constructor(callback: () => void) { resize = callback; }
      observe() {}
      disconnect() {}
    },
  });
  t.after(chart.unmount);
  const hours = [0, 8, 9, 10, 11, 13, 14, 15, 16];
  const points = hours.map(hour => ({
    bucketStart: Date.UTC(2026, 11, 28, hour),
    usage: { totalTokens: 31957600 + hour * 100, requestCount: 1, estimatedCostUsd: 0 },
  }));
  function attachWrap(node: ReactNode) {
    if (Array.isArray(node)) return node.forEach(attachWrap);
    if (!isValidElement<{ className?: string; ref?: { current: unknown }; children?: ReactNode }>(node)) return;
    if (node.props.className === 'codex-usage-trend__chart-wrap' && node.props.ref) node.props.ref.current = wrap;
    else attachWrap(node.props.children);
  }
  for (const selectedMetric of ['totalTokens', undefined]) {
    chart.render(() => {
      const tree = chart.exports.CodexUsageTrend({ points, hourly: true, timeZone: 'UTC', selectedMetric });
      attachWrap(tree);
      return tree;
    });
    for (const width of [960, 540, 300]) {
      wrap.clientWidth = width;
      resize();
      const markup = renderToStaticMarkup(chart.flush());
      const ticks = Array.from(markup.matchAll(/class="codex-usage-trend__axis-(label|value)" x="([^"]+)"[^>]*>([^<]+)/g));
      const times = ticks.filter(m => m[1] === 'label');
      const values = ticks.filter(m => m[1] === 'value');
      assert.equal(times[0][3], '00:00');
      assert.equal(times[times.length - 1][3], '16:00');
      assert.equal(times.length, values.length);
      if (width === 960) assert.ok(times.length >= 4);
      for (const [i, time] of times.entries()) {
        const hour = Number(time[3].slice(0, 2));
        assert.equal(time[2], values[i][2]);
        assert.equal(values[i][3], (3195.76 + hour / 100).toFixed(2) + ' 万');
        if (i) assert.ok(Number(time[2]) - Number(times[i - 1][2]) >= 88, 'adjacent amounts overlap');
        assert.ok(Number(time[2]) >= 40 && Number(time[2]) <= width - 40, 'amount outside chart');
      }
      assert.equal((markup.match(/<circle /g) ?? []).length, hours.length);
    }
  }
});
