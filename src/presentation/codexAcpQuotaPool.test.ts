import test from 'node:test';
import assert from 'node:assert/strict';
import type { Account } from '../types/account';
import type { WorkbuddyAccount } from '../types/workbuddy';
import type { CodexAccount } from '../types/codex';
import { acpQuotaPools, serviceQuotaPools } from './codexAcpQuotaPool';
import type { WorkbuddyCliCredits, WorkbuddyCliMember } from '../types/codexLocalAccess';
import { workbuddyCliMembers } from '../utils/workbuddyCliQuota';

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
      const reading = props.compact ? '</strong> Gemini (5h) Total 184%</span>'
        : props.open ? '<span>Gemini (5h)</span><bdi>Total 184%</bdi>'
        : '<b>Gemini (5h)</b><strong>Total 184%</strong>';
      assert.ok(html.includes(reading), html);
      assert.doesNotMatch(html, /Average 92%/);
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

const wbId = (id: string) => 'workbuddy-oauth:' + id;
function cliMember(id: string, funds: number | null, update?: Partial<WorkbuddyCliCredits>): WorkbuddyCliMember {
  return { memberId: wbId(id), inPool: true, setupError: null, credits: {
    remaining: funds, expiring24h: null, nextExpiryAt: null, updatedAt: 1000, stale: false, refreshing: false,
    queued: false, revision: 1, error: null, ...update,
  } };
}
const asCli = (...members: WorkbuddyCliMember[]) => workbuddyCliMembers({
  inPool: true, setupError: null, memberId: null, version: 'test', members,
}, (_, seed) => seed ?? undefined);

test('standalone WorkBuddy counts each source once, not a union, even when desktop OAuth has expired', () => {
  const cli = asCli(
    cliMember('a', 5000.25), cliMember('b', 0), cliMember('c', 300),
    cliMember('a', 5000.25), cliMember('paused', 1), cliMember('outside', 500),
    { ...cliMember('not-in-pool', 200), inPool: false },
  );
  const desktop = [wb('a', 1500), wb('a', 1500), { ...wb('b', 2300), status: 'expired' },
    { ...wb('c', 210), quota_query_last_error: 'WORKBUDDY_REAUTH_REQUIRED' }, wb('unbound', 2),
    wb('paused', 100), wb('outside', 700)];
  const collection = {
    accountIds: ['a', 'a', 'b', 'c', 'paused', 'not-in-pool', 'unbound'].map(wbId),
    pausedAccountIds: [wbId('paused')],
  };
  const [active] = serviceQuotaPools(collection, { sourceAccounts: [], grants: [] }, [], desktop, cli).platforms;
  assert.deepEqual([active.count, active.reported, active.credits], [5, 3, 5300.25]);
  assert.deepEqual(active.desktop, { reported: 2, credits: 1502 });
  const [withoutCli] = acpQuotaPools({ accountIds: [wbId('a')] }, [], desktop);
  assert.equal(withoutCli.desktop, undefined);
  assert.equal(withoutCli.credits, 1500);
  const [unbound] = acpQuotaPools({ accountIds: [wbId('unbound')] }, [], desktop, asCli());
  assert.equal(unbound.credits, null);
  assert.equal(unbound.reported, 0);
  assert.equal(unbound.desktop?.credits, 2);
  const [past] = acpQuotaPools({ accountIds: [wbId('a')] }, [],
    [{ ...wb('a', 100), expires_at: 100 }], asCli(cliMember('a', 300)));
  assert.deepEqual([past.credits, past.desktop?.credits, past.desktop?.reported], [300, null, 0]);
});

test('only a fresh observation counts, including a zero balance or a local queue timeout', () => {
  const active = (row: WorkbuddyCliMember) => acpQuotaPools({ accountIds: [row.memberId] }, [],
    [wb('a', 400)], asCli(row))[0];
  for (const unavailable of [
    cliMember('a', null), cliMember('a', 100, { stale: true }),
    cliMember('a', 100, { updatedAt: null }), cliMember('a', 100, { error: 'quota_denied' }),
    cliMember('a', 100, { error: 'queue_timeout', stale: true }),
    { ...cliMember('a', 100), setupError: 'identity_mismatch' },
    cliMember('a', NaN), cliMember('a', -1),
  ]) {
    const pool = active(unavailable);
    assert.deepEqual([pool.credits, pool.reported, pool.desktop?.credits], [null, 0, 400]);
  }
  for (const valid of [cliMember('a', 0), cliMember('a', 0, { error: 'queue_timeout' }),
    cliMember('a', 0, { refreshing: true, queued: true })]) {
    const pool = active(valid);
    assert.deepEqual([pool.credits, pool.reported, pool.desktop?.credits], [0, 1, 400]);
  }
});

test('overview, service, pool panel and full details render separately labelled amounts and coverage', async () => {
  const { renderToStaticMarkup } = await import('react-dom/server');
  const { loadHookModule } = await import('../../tests/helpers/reactHookHarness');
  const { exports: { CodexAcpPoolQuota } } = loadHookModule(
    new URL('../components/codex/CodexAcpPoolQuota.tsx', import.meta.url), {
      '../../utils/platformMeta': { renderPlatformIcon: () => null, getPlatformLabel: () => 'WorkBuddy' },
      'react-i18next': { useTranslation: () => ({
        i18n: { language: 'en' },
        t: (key: string, params?: { reported: number; total: number }) => {
          if (key.endsWith('creditCoverage')) return params?.reported + ' of ' + params?.total + ' reported';
          if (key.endsWith('desktopCredits')) return 'Desktop credits';
          if (key.endsWith('desktop')) return 'Desktop';
          if (key.endsWith('creditTitle')) return 'CLI credits';
          return key;
        },
      }) },
    });
  const [pool] = acpQuotaPools({ accountIds: ['a', 'b', 'c'].map(wbId) }, [],
    [wb('a', 540.5)], asCli(cliMember('a', 100), cliMember('b', 15.3), cliMember('c', 0)));
  for (const props of [{ compact: 'service' }, { compact: 'panel' }, { open() {} }, {}]) {
    const html = renderToStaticMarkup(CodexAcpPoolQuota({ pool, ...props }));
    const assertRows = (markup: string, cli: string, covered: number, desktop: string) => {
      const rows = markup.split('<bdi class="codex-wb-quota-source"');
      assert.equal(rows.length, 3, 'expected exactly two visible credit readings');
      const cliLabel = props.compact ? 'CLI' : 'CLI credits';
      const desktopLabel = props.compact ? 'Desktop' : 'Desktop credits';
      assert.ok(rows[1].includes(`<b>${cliLabel}</b><strong>${cli}</strong><small dir="ltr">(${covered}/3)</small></bdi>`), rows[1]);
      assert.ok(rows[2].includes(`<b>${desktopLabel}</b><strong>${desktop}</strong><small dir="ltr">(1/3)</small></bdi>`), rows[2]);
    };
    assertRows(html, '115.3', 3, '540.5');
    assert.match(html, /3 of 3 reported/);
    assert.match(html, /1 of 3 reported/);
    assert.doesNotMatch(html, /655\.8|workbuddy-oauth:/);
    const pending = renderToStaticMarkup(CodexAcpPoolQuota({
      pool: { ...pool, credits: null, reported: 0, desktop: { credits: 0, reported: 1 } }, ...props,
    }));
    assertRows(pending, '—', 0, '0');
  }
});
