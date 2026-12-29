import assert from 'node:assert/strict';
import test from 'node:test';
import type { UnifiedQuotaMetric } from '../../presentation/platformAccountPresentation';
import { accountRows, type WorkspaceAccount } from './workspaceAccountModel';
import { quotaResetMs, platformStripLimit, workspaceGaugePercent, workspaceOverview, workspaceResets } from './workspaceOverviewModel';

const metric = (extra: Partial<UnifiedQuotaMetric> = {}): UnifiedQuotaMetric => ({
  key: 'primary', label: '5h', valueText: '45%', percentage: 45, quotaClass: 'medium', ...extra,
});

function source(platform: WorkspaceAccount['platformId'], metrics: UnifiedQuotaMetric[], current = true) {
  return accountRows(platform, [{ id: 'u' }], () => null, {
    current: current ? 'u' : null,
    present: () => ({ displayName: 'Name', id: 'u', planLabel: 'Plan', planClass: 'plan', quotaItems: metrics }),
  })[0];
}

test('focus follows pinned providers with a confirmed identity, including a deliberate choice with no active identity', () => {
  const list = [source('codex', []), source('antigravity', []), source('claude_manager', [], false)];
  const result = workspaceOverview(list, ['codex_api_service', 'claude_manager', 'antigravity'], '');
  assert.deepEqual(result.ids, ['claude_manager', 'antigravity', 'codex']);
  assert.equal(result.active?.current, list[1]);
  assert.equal(result.active?.candidates.length, 0);
  assert.equal(result.current.length, 2);
  assert.equal(workspaceOverview(list, [], 'codex').active?.current, list[0]);
  const chosen = workspaceOverview(list, [], 'claude_manager').active;
  assert.equal(chosen?.current, undefined);
  assert.deepEqual(chosen?.candidates, [list[2]]);
  assert.equal(workspaceOverview([], [], 'codex').active, undefined);
});

test('a default service binding participates in platform focus without creating an account or quota events', () => {
  const cached = source('codex', [metric({ resetAt: Date.now() + 100_000 })]);
  const claude = source('claude_manager', []);
  const service = workspaceOverview([cached, claude], ['codex', 'claude_manager'], '', new Set(), true);
  assert.equal(service.active?.serviceCurrent, true);
  assert.equal(service.active?.current, undefined);
  assert.equal(service.active?.count, 1);
  assert.deepEqual(service.active?.candidates, [{ ...cached, current: false }]);
  assert.deepEqual(service.current, [claude]);
  assert.deepEqual(workspaceResets(service.current, Date.now()), []);
  assert.equal(workspaceOverview([claude], [], 'claude_manager', new Set(), true).active?.current, claude);
  assert.deepEqual(workspaceOverview([claude], [], 'codex', new Set(['codex']), true).ids, ['claude_manager']);
  assert.equal(workspaceOverview([cached], [], 'codex', new Set(), false).active?.current, cached);
});

test('home limits projections to candidates and retains a late recommendation, including unrelated pending rows', () => {
  const accounts = accountRows('codex', Array.from({ length: 20000 }, (_, i) => ({
    id: String(i), requires_reauth: i === 12 || i === 1,
  })), () => { throw new Error('Rendering a control should be deferred'); }, {
    current: '12', recommended: { id: '19999' },
    present: () => { throw new Error('Do not project quotas for grouping'); },
  });
  const { active, attention } = workspaceOverview(accounts, [], '');
  assert.equal(active?.count, 20000);
  assert.equal(attention, 2);
  assert.equal(active?.current, accounts[12]);
  assert.deepEqual(active?.candidates.map(item => item.id), ['19999', '0', '1', '2', '3']);
});

test('the timeline orders known future window resets and excludes expiry, balance and stale dates', () => {
  const now = Date.UTC(2026, 0, 1);
  const rows = [
    source('codex', [
      metric({ resetAt: now / 1000 + 4 }),
      metric({ key: 'new_api_quota', resetAt: now + 5 }),
      metric({ key: 'balance', resetAt: now + 5 }),
      metric({ key: 'secondary', resetAt: now }),
      metric({ key: 'other', resetAt: 'unknown' }),
      metric({ key: 'past', resetAt: now - 1 }),
      metric({ key: 'old', resetAt: '2000-12-31T00:00:00Z' }),
    ]),
    source('workbuddy', [metric({ resetAt: now + 3 })]),
    source('claude_manager', [metric({ resetAt: String(now / 1000 + 1) })]),
    source('antigravity', [metric({ resetAt: new Date(now + 2345).toISOString() })]),
    source('grok', [metric({ resetAt: now + 3 })]),
  ];
  const linked = source('codex', [metric({ key: 'addon', resetAt: now + 2 })]);
  rows.push({ ...linked, present: () => ({ ...linked.present(), planPlatform: 'workbuddy' }) });
  assert.deepEqual(workspaceResets(rows, now).map(({ id, time }) => [id, time - now]), [
    ['grok', 3], ['claude_manager', 1000], ['antigravity', 2345], ['codex', 4000],
  ]);
});

test('a dial requires a finite provider percentage and keeps the provider display and fill conventions', () => {
  for (const valueText of ['—', 'unlimited', '$15', '2 / 6', '€390', '']) {
    assert.equal(workspaceGaugePercent(metric({ valueText })), null);
  }
  assert.equal(workspaceGaugePercent(metric({ showProgress: false })), null);
  assert.equal(workspaceGaugePercent(metric({ percentage: Number.NaN })), null);
  assert.equal(workspaceGaugePercent(metric({ valueText: '45,1 %', progressPercent: 54.9 })), 54.9);
  assert.equal(workspaceGaugePercent(metric({ valueText: '0%', percentage: 0 })), 0);
  assert.equal(workspaceGaugePercent(metric({ valueText: '100%', percentage: 100 })), 100);
});


test('the selected account can be on a later platform and changing focus never invokes a switch', () => {
  const ids = ['codex', 'claude_manager', 'kiro', 'workbuddy', 'trae', 'cursor', 'antigravity'] as const;
  const rows = ids.map(id => source(id, []));
  const focus = workspaceOverview(rows, [...ids], 'antigravity', new Set(['kiro']));
  assert.deepEqual(focus.ids, ids.filter(id => id !== 'kiro'));
  assert.equal(focus.active?.current, rows[rows.length - 1]);
  const hidden = workspaceOverview(rows, [...ids], 'kiro', new Set(['kiro']));
  assert.equal(hidden.active?.current, rows[0]);
  assert.equal(focus.current.filter(row => row.platformId === 'antigravity').length, 1);
});

test('the platform strip only shows complete tabs and reserves the dropdown selection in place', () => {
  const widths = [80, 120, 65, 90];
  const visible = (active: number, available: number) => {
    const limit = platformStripLimit(widths, active, available, 12.5);
    return widths.map((_, i) => i).filter(i => i < limit || i === active);
  };
  assert.deepEqual(visible(0, 212.49), [0]);
  assert.deepEqual(visible(0, 212.5), [0, 1]);
  assert.deepEqual(visible(3, 290), [0, 3]);
  assert.deepEqual(visible(3, 315), [0, 1, 3]);
  assert.deepEqual(visible(3, 0), [3]);
  assert.deepEqual(visible(3, 392.5), [0, 1, 2, 3]);
  assert.deepEqual(visible(1, 290), [0, 1, 2]);
});

test('inline meters exclude balances, expirations and linked non-quota sources', () => {
  const time = 1800000000000;
  for (const resetAt of [time, time / 1000, String(time / 1000), new Date(time).toISOString()]) {
    const item = metric({ resetAt, percentage: 0 });
    assert.equal(quotaResetMs('codex', undefined, item), time);
    assert.equal(quotaResetMs('codex', 'antigravity', item), time);
    assert.equal(quotaResetMs('codex', 'workbuddy', item), null);
    assert.equal(quotaResetMs('workbuddy', undefined, item), null);
    assert.equal(quotaResetMs('claude_manager', undefined, item), time);
    for (const key of ['balance', 'new_api_quota']) {
      assert.equal(quotaResetMs('codex', undefined, { ...item, key }), null);
    }
  }
  for (const resetAt of [undefined, 'invalid', Infinity, 0, -1]) {
    assert.equal(quotaResetMs('codex', undefined, metric({ resetAt })), null);
  }
});
