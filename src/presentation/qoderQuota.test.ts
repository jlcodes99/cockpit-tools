import assert from 'node:assert/strict';
import test from 'node:test';
import { createInstance } from 'i18next';
import zh from '../locales/zh-CN.json';
import { qoderQuotaDisplay } from './qoderQuota';
import type { QoderAccount } from '../types/qoder';

const i18n = createInstance();
void i18n.init({ lng: 'zh-CN', initAsync: false, resources: { 'zh-CN': { translation: zh } } });
function display(fields: Partial<QoderAccount>) {
  return qoderQuotaDisplay({ id: 'one', email: 'user@example.test', created_at: 1, last_used: 1, ...fields }, i18n.t, 'zh-CN');
}

test('Qoder cards and lists only show known buckets, including real zeros but never stale personal enterprise data', () => {
  assert.deepEqual(display({}).items, []);
  assert.deepEqual(display({ auth_credit_usage_raw: { displayMode: 'enterprise' }, credits_used: 50, credits_total: 100 }).items, []);
  const { items } = display({ credits_used: 0, credits_total: 500, auth_credit_usage_raw: { orgResourcePackage: { used: 0 } } });
  assert.deepEqual(items.map(it => it.key), ['included', 'sharedCreditPackage']);
  assert.equal(items[0].normalizedPercent, 0);
  assert.equal(items[0].percentageText, '0%');
  assert.equal(items[0].showProgress, true);
  assert.equal(items[1].showProgress, false);
  assert.equal(items[1].valueText, '0');
});

test('partial balances keep unknown denominators, reset dates and known percentages separate', () => {
  const { items, resetText } = display({ credits_remaining: 51, auth_credit_usage_raw: {
    addOnQuota: { used: 9 }, userType: 'personal_standard', expiresAt: 1810000000,
  } });
  assert.equal(resetText, null);
  assert.equal(items[0].valueText, '剩余 51');
  assert.equal(items[1].valueText, '已用 9 / —');
  assert.ok(items.every(row => row.percentageText === null && !row.showProgress));
  const measured = display({ credits_total: 100, credits_used: 95, auth_user_plan_raw: { expiresAt: 1810000000 } });
  assert.equal(measured.items[0].quotaClass, 'critical');
  assert.match(measured.resetText!, /2027/);
});
