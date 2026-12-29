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
  assert.equal(pools[0].windows[0].percentage, 80);
  assert.equal(pools[0].windows[0].aggregate, 'total');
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

test('cards, panels and details show the 5h sum even when credits are available', async () => {
  const { renderToStaticMarkup } = await import('react-dom/server');
  const { loadHookModule } = await import('../../tests/helpers/reactHookHarness');
  const { exports: { CodexAcpPoolQuota } } = loadHookModule(
    new URL('../components/codex/CodexAcpPoolQuota.tsx', import.meta.url), {
      '../../utils/platformMeta': { renderPlatformIcon: () => null, getPlatformLabel: () => 'Antigravity' },
      'react-i18next': { useTranslation: () => ({
        i18n: { language: 'en' },
        t: (key: string, params?: { value: string }) =>
          key.endsWith('total') ? 'Total' : key.endsWith('average') ? 'Average ' + params?.value + '%' : params?.value + ' credits',
      }) },
    });
  for (const credits of [0, 20]) {
    const [pool] = acpQuotaPools({ accountIds: ['antigravity-oauth:a','antigravity-oauth:b'] },
      [ag('a', credits, 89), ag('b', credits, 95)], []);
    for (const props of [{ compact: 'service' }, { compact: 'panel' }, { open() {} }, {}]) {
      const html = renderToStaticMarkup(CodexAcpPoolQuota({ pool, ...props }));
      const text = html.replace(/<[^>]*>/g, '');
      assert.match(text, /Gemini \(5h\).*Total 184%/);
      assert.doesNotMatch(text, /Average 92%/);
    }
  }
});

test('5h totals are per model, exclude stale or paused accounts and leave weekly averages separate', () => {
  const accounts = ['a', 'b', 'c', 'paused', 'stale'].map(id => ag(id, 0, 100));
  for (const account of accounts) {
    account.quota!.models.push({ ...account.quota!.models[0], name: 'gemini-weekly', percentage: 40 });
  }
  accounts[0].quota!.models.push({ ...accounts[0].quota!.models[0], name: '3p-5h', percentage: 60 });
  accounts[4].quota!.quota_data_stale = true;
  const [pool] = acpQuotaPools({
    accountIds: accounts.map(a => 'antigravity-oauth:' + a.id),
    pausedAccountIds: ['antigravity-oauth:paused'],
  }, accounts, []);
  assert.deepEqual(pool.windows.map(w => [w.key, w.percentage, w.count]), [
    ['gemini:5h', 300, 3], ['gemini:weekly', 40, 3], ['claude:5h', 60, 1],
  ]);
});
