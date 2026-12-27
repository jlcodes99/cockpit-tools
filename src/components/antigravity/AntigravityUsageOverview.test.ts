import assert from 'node:assert/strict';
import test from 'node:test';
import { createInstance } from 'i18next';
import { renderToStaticMarkup } from 'react-dom/server';
import { loadHookModule } from '../../../tests/helpers/reactHookHarness';
import zh from '../../locales/zh-CN.json';

async function report(empty = false) {
  const i18n = createInstance();
  await i18n.init({ lng: 'zh-CN', resources: { 'zh-CN': { translation: zh } } });
  const Trend = () => null;
  const hook = loadHookModule(new URL('./AntigravityUsageOverview.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ i18n, t: i18n.t.bind(i18n) }) },
    './AntigravityUsageTrend': { AntigravityUsageTrend: Trend },
    './AntigravityActivityHeatmap': { formatUsdShort: (value: number) => '$' + value },
  });
  const exact = {
    inputTokens: empty ? 0 : 200, thinkingTokens: empty ? 0 : 100, outputTokens: empty ? 0 : 50,
    cacheReadTokens: empty ? 0 : 600, cacheWriteTokens: empty ? 0 : 50, totalTokens: empty ? 0 : 1000,
  };
  const summary = {
    kpi: { exact, totalConversations: 3, totalTurns: 7, exactCoveragePercent: empty ? 0 : 90,
      avgExactTokensPerActiveDay: exact.totalTokens, estimated: { totalTokens: 480, estimatedTurnCount: 1 } },
    timeSeries: [],
  };
  hook.render(() => hook.exports.AntigravityUsageOverview({ summary, hourly: false }));
  function elements(node: any): any[] {
    if (Array.isArray(node)) return node.flatMap(elements);
    return node?.props ? [node, ...elements(node.props.children)] : [];
  }
  const chart = () => elements(hook.flush()).find(node => node.type === Trend).props;
  const buttons = () => elements(hook.flush()).filter(node => node.type === 'button').map(node => node.props);
  return { chart, buttons, html: () => renderToStaticMarkup(hook.flush()), close: hook.unmount };
}

test('composition follows exact totals, combines cache reads and writes, and selects the same trend in both directions', async t => {
  const view = await report();
  t.after(view.close);
  const html = view.html();
  assert.match(html, /conic-gradient\(var\(--primary\) 0% 20%, var\(--warning\) 20% 30%, var\(--text-purple\) 30% 35%, var\(--accent\) 35% 100%\)/);
  assert.match(html, /缓存读取.*600.*缓存写入.*50/);
  assert.match(html, /70\.6%/, 'cache hit rate uses the prompt denominator');
  assert.match(html, /≈ 480/);
  assert.doesNotMatch(html, /1,480|NaN|Infinity/);
  assert.equal(view.chart().metric, 'totalTokens');
  const [ring, , , , cache] = view.buttons();
  cache.onClick();
  assert.equal(view.chart().metric, 'cacheTokens');
  view.chart().onMetricChange('thinkingTokens');
  assert.equal(view.buttons()[2]['aria-pressed'], true);
  ring.onClick();
  assert.equal(view.chart().metric, 'totalTokens');
});

test('estimated-only usage never produces a synthetic ring or percentage shares', async t => {
  const view = await report(true);
  t.after(view.close);
  assert.doesNotMatch(view.html(), /conic-gradient|ag-usage-overview__ring|NaN|Infinity/);
  assert.match(view.html(), /≈ 480/);
  assert.equal(view.buttons().length, 4);
  assert.ok(view.buttons().every(({ title }) => !title.includes('%')));
});
