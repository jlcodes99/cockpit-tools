import test from 'node:test';
import assert from 'node:assert/strict';
import type { Account } from '../types/account';
import type { WorkbuddyAccount } from '../types/workbuddy';
import type { CodexAccount } from '../types/codex';
import { acpQuotaPools, serviceQuotaPools } from './codexAcpQuotaPool';

function ag(id: string, left: number, percentage: number): Account {
  return { id, quota: {
    subscription_tier: 'PRO', credits: [{ credit_amount: String(left) }],
    models: [{ name: 'gemini-5h', percentage, reset_time: new Date(Date.now() + 60000).toISOString() }],
  } } as Account;
}
function wb(id: string, left: number): WorkbuddyAccount {
  return { id, quota_raw: { userResource: { data: { resourceSummary: {
    Packages: [{ CycleRemainCapacity: left }],
  } } } } } as unknown as WorkbuddyAccount;
}
test('ACP quota counts pool members only and keeps platform units separate', () => {
  const ids = ['antigravity-oauth:a', 'antigravity-oauth:b', 'workbuddy-oauth:a', 'workbuddy-oauth:b', 'workbuddy-oauth:c'];
  const pools = acpQuotaPools({ accountIds: [...ids, ids[0]], pausedAccountIds: [ids[4]] },
    [ag('a', 0, 0), ag('b', 11.5, 80), ag('unrelated', 200, 50)], [wb('a', 0), wb('b', 150), wb('c', 900)]);
  assert.deepEqual(pools.map(p => [p.platform, p.count, p.reported, p.credits]),
    [['antigravity', 2, 2, 11.5], ['workbuddy', 2, 2, 150]]);
  assert.equal(pools[0].windows[0].average, 40);
});
test('missing accounts and quota refresh errors are not treated as zero', () => {
  const pools = acpQuotaPools({ accountIds: ['workbuddy-oauth:a','workbuddy-oauth:b','antigravity-oauth:a'] },
    [], [{ ...wb('a', 90), quota_query_last_error: 'offline' }, wb('b', 0)]);
  assert.equal(pools[0].credits, null);
  assert.equal(pools[1].credits, 0);
  assert.equal(pools[1].reported, 1);
  assert.equal(pools[1].count, 2);
  assert.deepEqual(acpQuotaPools(null, [], []), []);
});

test('service summary excludes platform placeholders from both generic plans and API provider balances', () => {
  const accountIds = ['team', 'workbuddy-oauth:a', 'workbuddy-oauth:b',
    'antigravity-oauth:a', 'antigravity-oauth:b', 'antigravity-oauth:c'];
  const sourceAccounts = [
    { id: 'team', plan_type: 'TEAM' },
    { id: 'other', plan_type: 'FREE' },
    ...accountIds.slice(1).map(id => ({ id, auth_mode: 'apikey', plan_type: 'UNKNOWN' })),
  ] as CodexAccount[];
  const summary = serviceQuotaPools({ accountIds }, { sourceAccounts, grants: [] },
    [ag('a', 1, 90), ag('b', 2, 70), ag('c', 3, 20)], [wb('a', 5), wb('b', 6)]);
  assert.deepEqual(summary.visiblePlans.map(row => [row.label, row.count]), [['TEAM', 1]]);
  assert.deepEqual(summary.codexMembers.map(row => row.id), ['team']);
  assert.deepEqual(summary.platforms.map(row => [row.platform, row.count, row.credits]),
    [['antigravity', 3, 6], ['workbuddy', 2, 11]]);
});

test('zero AI credits do not hide Antigravity model limits in service and panel summaries', async () => {
  const { renderToStaticMarkup } = await import('react-dom/server');
  const { loadHookModule } = await import('../../tests/helpers/reactHookHarness');
  const { exports: { CodexAcpPoolQuota } } = loadHookModule(
    new URL('../components/codex/CodexAcpPoolQuota.tsx', import.meta.url), {
      '../../utils/platformMeta': { renderPlatformIcon: () => null, getPlatformLabel: () => 'Antigravity' },
      'react-i18next': { useTranslation: () => ({
        i18n: { language: 'en' },
        t: (key: string, params?: { value: string }) =>
          key.endsWith('average') ? 'Average ' + params?.value + '%' : params?.value + ' credits',
      }) },
    });
  const [pool] = acpQuotaPools({ accountIds: ['antigravity-oauth:a','antigravity-oauth:b'] },
    [ag('a', 0, 89), ag('b', 0, 95)], []);
  for (const compact of ['service', 'panel'] as const) {
    const html = renderToStaticMarkup(CodexAcpPoolQuota({ pool, compact }));
    const text = html.replace(/<[^>]*>/g, '');
    assert.match(text, /Average 92%/);
    assert.doesNotMatch(text, /0 credits/);
  }
});
