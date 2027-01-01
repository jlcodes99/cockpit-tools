import assert from 'node:assert/strict';
import test from 'node:test';
import { renderToStaticMarkup } from 'react-dom/server';
import type { TFunction } from 'i18next';
import type { CodexAccount } from '../types/codex';
import { isKimiCodeUrl } from '../utils/codexDeepSeekAccess';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';

const { renderCodexApiKeyUsagePanel } = loadHookModule(new URL('./codexApiKeyUsagePanel.tsx', import.meta.url), {
  '../components/codex/CodexRemoteServicePanel': {},
  '../components/codex/OpenAIOfficialUsagePanel': {},
  '../components/model-provider/ModelProviderUsagePanel': {},
}).exports as typeof import('./codexApiKeyUsagePanel');

test('Kimi coding URLs stay on the same supported origins as the usage request', () => {
  for (const host of ['api.kimi.ai', 'api.kimi.com']) {
    for (const path of ['/coding', '/coding/v1/']) {
      assert.equal(isKimiCodeUrl('https://' + host + path), true);
    }
  }
  for (const url of ['http://api.kimi.ai/coding', 'https://api.kimi.ai/v1',
    'https://api.kimi.com:444/coding', 'https://api.kimi.ai.example.com/coding',
    'https://user@api.kimi.com/coding']) assert.equal(isKimiCodeUrl(url), false);
});

test('Kimi membership and Code months use their own remaining percentages for projections', () => {
  const details = [
    { key: 'intervalRemainingPercent', label: '', value: '99.999' },
    { key: 'weeklyRemainingPercent', label: '', value: '0.004' },
    { key: 'monthlyRemainingPercent', label: '', value: '75' },
    { key: 'codeMonthlyRemainingPercent', label: '', value: '50' },
  ];
  const account = { id: 'member', api_base_url: 'https://api.kimi.ai/coding/v1' } as CodexAccount;
  const node = renderCodexApiKeyUsagePanel({
    account, provider: null,
    usageState: { loading: false, summary: { mode: 'token_plan', planName: 'Kimi Code',
      details, modelStatsCount: 0, latencyMs: 0, unit: '%' } },
    t: ((key: string) => key) as TFunction,
    formatApiKeyUsagePercent: () => null, formatApiKeyUsageMoney: (value) => String(value) + '%',
    formatApiKeyUsageQuotaValue: () => '', formatApiKeyUsageDetailLabel: () => '',
    formatApiKeyUsageDetailValue: () => '', formatApiKeyUsageDetailByKey: () => '',
    findApiKeyUsageDetail: (_, key) => details.find((row) => row.key === key),
    applyWindowStats: (_, items) => items.map((item) => ({ ...item, windowStats: {
      sampleAt: 1700000000000, sampleCostUsd: 10, estimatedCostUsd: 15,
      inputTokens: 100, outputTokens: 50, cachedInputTokens: 0, totalTokens: 150, requestCount: 3,
    } })),
  });
  const html = renderToStaticMarkup(node);
  assert.match(html, /≈\$40\b/);
  assert.match(html, /≈\$20\b/);
  assert.match(html, /&lt;100%/);
  assert.match(html, /&lt;0[.,]01%/);
  assert.match(html, /Code workspaceUi\.leftMonth/);
});
