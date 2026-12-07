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
