import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createInstance } from 'i18next';
import { workspaceProviderQuota } from './workspaceProviderQuota';
import type { ModelProviderUsageSummary } from '../../services/modelProviderUsageService';
import { getCodexQuotaClass } from '../../types/codex';

const i18n = createInstance();
await i18n.init({ lng: 'en', resources: { en: { translation: {} } } });
const quota = (fields: Partial<ModelProviderUsageSummary>) =>
  workspaceProviderQuota({ modelStatsCount: 0, latencyMs: 5, ...fields }, i18n.t);

test('without usage data there is no balance, and a missing denomination stays unspecified', () => {
  assert.deepEqual(workspaceProviderQuota(undefined, i18n.t), []);
  assert.deepEqual(quota({ mode: 'custom' }), []);
  const items = quota({ mode: 'custom', quotaRemaining: 0, quotaUsed: 2, todayRequests: 0 });
  assert.deepEqual(items.map(item => item.valueText), ['0.00', '2.00', '0']);
  assert.ok(items.every(item => item.showProgress === false && item.quotaClass === 'neutral'));
  assert.equal(quota({ mode: 'custom', remaining: 3, unit: 'USD' })[0].valueText, '$3.00');
});

test('New API shows measured availability, the provider expiry, and no percentage without a limit', () => {
  const [amount] = quota({ mode: 'new_api', balance: 9 });
  assert.equal(amount.valueText, '9.00');
  assert.equal(amount.showProgress, false);
  assert.equal(amount.quotaClass, 'neutral');
  const [limit] = quota({ mode: 'new_api', quotaLimit: 20, quotaUsed: 19, unit: 'USD',
    details: [{ key: 'expiresAt', label: 'expiry', value: '1900000000' }] });
  assert.equal(limit.valueText, '$1.00 / $20.00');
  assert.equal(limit.percentage, 5);
  assert.equal(limit.quotaClass, getCodexQuotaClass(5));
  assert.ok(limit.showProgress);
  assert.ok(limit.resetText?.endsWith(new Date(1900000000000).toLocaleDateString()));
  const [zero] = quota({ mode: 'new_api', quotaLimit: 20, remaining: 0 });
  assert.equal(zero.percentage, 0);
  assert.equal(zero.quotaClass, 'critical');
  assert.equal(quota({ mode: 'new_api', quotaUnlimited: true })[0].valueText, 'codex.newApi.quota.unlimited');
});

test('Sub2API and DeepSeek keep explicit units and do not turn monetary values into percentages', () => {
  const api = quota({ mode: 'sub2api', remaining: 0, balance: 98, unit: 'CNY', todayTotalTokens: 62 });
  assert.deepEqual(api.map(item => item.valueText), ['¥0.00', '62']);
  const deep = quota({ mode: 'deepseek', balance: 3, unit: '', details: [
    { key: 'grantedBalance', label: 'credit', value: '2.00' },
    { key: 'unrelated', label: 'not a quota', value: 'ignore' },
  ] });
  assert.deepEqual(deep.map(item => item.valueText), ['3.00', '2.00']);
  assert.ok([...api, ...deep].every(item => !item.showProgress));
});
