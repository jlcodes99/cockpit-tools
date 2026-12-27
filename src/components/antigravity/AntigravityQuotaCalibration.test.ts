import assert from 'node:assert/strict';
import test from 'node:test';
import { createInstance } from 'i18next';
import { renderToStaticMarkup } from 'react-dom/server';
import { deferred, loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';
import zh from '../../locales/zh-CN.json';
import type { QuotaCalibrationRequest } from '../../types/antigravityTokenUsage';

function elements(node: any): any[] {
  if (Array.isArray(node)) return node.flatMap(elements);
  return node?.props ? [node, ...elements(node.props.children)] : [];
}

async function setup(context: { after: (fn: () => void) => void }, initiallyMasked = false) {
  const i18n = createInstance();
  await i18n.init({ lng: 'zh-CN', resources: { 'zh-CN': { translation: zh } } });
  let now = Date.now();
  const requests: QuotaCalibrationRequest[] = [];
  const results: ReturnType<typeof deferred<number | null>>[] = [];
  const hook = loadHookModule(new URL('./AntigravityQuotaCalibration.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ i18n, t: i18n.t.bind(i18n) }) },
    '../../services/antigravityTokenUsageService': {
      async analyzeAntigravityQuotaCapacity(req: QuotaCalibrationRequest) {
        requests.push(req);
        const result = deferred<number | null>();
        results.push(result);
        return {
          hasQuotaHistory: true,
          accountBreakdowns: [{
            accountId: 'pool-member', email: 'member@example.test', tier: 'ultra',
            subscriptionTier: 'g1-ultra-lite-tier', isSharedCarpool: true, remoteDropRatio: 0.1,
            h5Remaining: null, weeklyRemaining: null, last7dLocalTokens: 1000,
            currentWeeklyTotalUsedPct: null, currentH5TotalUsedPct: null,
            currentWeeklyLocalUsedPct: null, currentH5LocalUsedPct: null,
          }],
          tierEstimates: [{ tier: 'pro', accountCount: 1, modelCapacities: [], cacheHitPct: await result.promise }],
        };
      },
    },
  }, { Date: class extends Date { static now() { return now; } } });
  context.after(hook.unmount);
  hook.render(() => hook.exports.AntigravityQuotaCalibration({ initiallyMasked }));
  const markup = () => renderToStaticMarkup(hook.flush());
  return {
    requests,
    results,
    markup,
    advance() { now += 60_000; },
    click(label: string) {
      const button = elements(hook.flush()).find(el =>
        el.type === 'button' && [el.props.children].flat().includes(label));
      assert.ok(button, label);
      button.props.onClick();
      hook.flush();
    },
    async complete(index: number, pct: number | null) {
      results[index].resolve(pct);
      await settlePromises();
      return markup();
    },
  };
}

test('calibration labels follow the selected dates and refresh advances only rolling ranges', async context => {
  const page = await setup(context);
  const day = 86_400_000;
  assert.match(await page.complete(0, 90), /近 14 天 · 实测缓存命中率 90\.0%/);
  for (const days of [7, 30]) {
    page.click(`近 ${days} 天`);
    const i = page.requests.length - 1;
    const before = page.requests[i];
    assert.equal(before.untilMs! - before.sinceMs!, days * day);
    const text = await page.complete(i, 0);
    assert.ok(text.includes(`按近 ${days} 天的配额扣减`));
    assert.ok(text.includes(`近 ${days} 天 · 实测缓存命中率 0.0%`));
    page.advance();
    page.click('刷新');
    assert.equal(page.requests[i + 1].untilMs, before.untilMs! + 60_000);
    assert.equal(page.requests[i + 1].sinceMs, before.sinceMs! + 60_000);
    await page.complete(i + 1, 0);
  }
  page.click('自定义区间');
  const i = page.requests.length - 1;
  const text = await page.complete(i, null);
  assert.match(text, /按自定义区间的配额扣减/);
  assert.doesNotMatch(text, /实测缓存命中率|基于近 \d+ 天/);
  page.advance();
  page.click('刷新');
  assert.deepEqual(page.requests[i + 1], page.requests[i]);
  assert.match(await page.complete(i + 1, 64), /自定义区间 · 实测缓存命中率 64\.0%/);
});

test('a failed or superseded query cannot relabel the last successful estimates', async context => {
  const page = await setup(context);
  await page.complete(0, 80);
  page.click('近 7 天');
  page.click('近 30 天');
  page.results[2].reject('offline');
  await settlePromises();
  assert.match(page.markup(), /offline/);
  assert.match(await page.complete(1, 7), /近 14 天 · 实测缓存命中率 80\.0%/);
  page.click('刷新');
  const recovered = await page.complete(3, 30);
  assert.match(recovered, /近 30 天 · 实测缓存命中率 30\.0%/);
  assert.doesNotMatch(recovered, /offline/);
});

test('the shared-pool detail and account table start masked and preserve the exact source plan', async context => {
  const page = await setup(context, true);
  const html = await page.complete(0, 72);
  assert.doesNotMatch(html, /member@example.test/);
  assert.equal(html.match(/ULTRA 5X/g)?.length, 2);
  assert.equal(html.match(/antigravity-account-plan-badge/g)?.length, 2);
  page.click('显示邮箱');
  assert.match(page.markup(), /member@example.test/);
});
