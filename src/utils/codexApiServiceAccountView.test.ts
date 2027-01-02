import assert from 'node:assert/strict';
import test from 'node:test';
import { accountPoolDetails, consumeAccountRecoveryResult, summarizeAccountPoolHealth } from '../components/codex/codexLocalAccessModalModel';
import type { Account } from '../types/account';
import type { CodexLocalAccessAccountHealth, CodexLocalAccessCollection } from '../types/codexLocalAccess';
import type { WorkbuddyCliMember } from '../types/codexLocalAccess';
import { deferred, loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';
import { buildCodexApiServiceAccountView } from './codexApiServiceAccountView';

const memberIds = ['antigravity-oauth:present', 'workbuddy-oauth:present', 'workbuddy-oauth:removed'];
const collection = { accountIds: memberIds, gatewayMode: 'native' } as CodexLocalAccessCollection;
function profiles(...entries: [string, string | null, number?][]) {
  return new Map<string, WorkbuddyCliMember>(entries.map(([memberId, setupError, remaining]) => [
    memberId, { memberId, setupError, inPool: true, credits: remaining == null ? undefined : {
      remaining, updatedAt: 1000, nextExpiryAt: null, expiring24h: null, stale: false, refreshing: false, error: null,
    } },
  ]));
}
const sources = {
  workbuddyCli: profiles([memberIds[1], null]),
  antigravityAccounts: [{ id: 'present', email: 'antigravity@example.invalid' } as Account],
  workbuddyAccounts: [{
    id: 'present', email: 'workbuddy@example.invalid', access_token: '', created_at: 1, last_used: 1,
  }],
  antigravityChecked: true,
  workbuddyChecked: true,
};

function health(accountId: string, cooling = false): CodexLocalAccessAccountHealth {
  return {
    accountId, email: '', available: !cooling, consecutiveFailures: 0,
    lastSuccessAt: null, lastFailureAt: null, lastFailureStatus: null,
    lastFailureCategory: null, lastFailureMessage: null,
    imageGenerationStatus: 'unknown', imageGenerationCheckedAt: null,
    schedulerAvailable: null, schedulerReason: null, schedulerNextRetryAt: null,
    cooldowns: cooling ? [{ modelId: 'gemini', nextRetryAt: 100, remainingMs: 100, reason: 'quota' }] : [],
  };
}

test('health resolves ACP members by platform account and keeps genuine missing members removable', () => {
  const view = buildCodexApiServiceAccountView([], collection, sources);
  assert.deepEqual(view.memberAccounts.map(({ id }) => id), memberIds);
  assert.deepEqual(view.healthAccounts.map(({ id }) => id), memberIds.slice(0, 2));
  const summary = summarizeAccountPoolHealth(view.healthAccounts, memberIds, null, view.unconfirmedAccountIds);
  assert.equal(summary.available, 2);
  assert.equal(summary.missing, 1);
});

test('unconfirmed platform results cannot report missing, and real gateway failures stay visible', () => {
  const view = buildCodexApiServiceAccountView([], collection, { ...sources, workbuddyChecked: false });
  const state = { accountHealth: [health(memberIds[0], true)], accountPoolHealth: [] };
  const summary = summarizeAccountPoolHealth(view.healthAccounts, memberIds, state, view.unconfirmedAccountIds);
  assert.deepEqual([...view.unconfirmedAccountIds], [memberIds[2]]);
  assert.equal(summary.missing, 0);
  assert.equal(summary.unconfirmed, 1);
  assert.equal(summary.available, 1);
  assert.equal(summary.cooldown, 1);
});

test('platform health honors disabled and expired grants without marking failed reads as deleted', () => {
  const view = buildCodexApiServiceAccountView([], collection, {
    ...sources,
    antigravityAccounts: [{ ...sources.antigravityAccounts[0], disabled: true }],
    workbuddyCli: profiles([memberIds[1], 'auth_required'], [memberIds[2], 'identity_unverified']),
    workbuddyAccounts: [
      { ...sources.workbuddyAccounts[0], status: 'reauth_required' },
      { ...sources.workbuddyAccounts[0], id: 'removed', quota_query_last_error: 'timeout' },
    ],
  });
  const summary = summarizeAccountPoolHealth(view.healthAccounts, memberIds, null, view.unconfirmedAccountIds);
  assert.equal(summary.available, 0);
  assert.equal(summary.authError, 1);
  assert.equal(summary.abnormal, 2);
  assert.equal(summary.unconfirmed, 1);
  assert.equal(summary.missing, 0);
  assert.ok(view.memberAccounts.every(row => !row.service_source_issue));
});

test('named and direct key scopes keep unknown ACP members distinct from missing and disabled sources', () => {
  const scoped: CodexLocalAccessCollection = {
    ...collection,
    accountIds: [],
    accountPools: [{ id: 'p', label: 'p', accountIds: [memberIds[0]] }],
    apiKeys: [{
      id: 'k', label: 'test', key: 'fixture', inheritAccountPool: false, accountIds: [memberIds[1]],
      allowedModels: [], excludedModels: [], tokenUsed: 0, enabled: true, createdAt: 1, updatedAt: 1,
    }],
  };
  const state = { accountHealth: [health(memberIds[0]), health(memberIds[1])], accountPoolHealth: [] };
  const pending = {
    antigravityAccounts: [], workbuddyAccounts: [], antigravityChecked: false, workbuddyChecked: false,
  };
  const summarize = (data: Parameters<typeof buildCodexApiServiceAccountView>[2]) => {
    const view = buildCodexApiServiceAccountView([], scoped, data);
    return summarizeAccountPoolHealth(view.healthAccounts, scoped.accountIds, state, view.unconfirmedAccountIds);
  };
  assert.equal(summarize(pending).unconfirmed, 2);
  assert.equal(summarize(pending).missing, 0);
  assert.equal(summarize({ ...pending, workbuddyChecked: true }).missing, 1);
  const disabled = {
    ...sources,
    antigravityAccounts: [{ ...sources.antigravityAccounts[0], disabled: true }],
    workbuddyCli: profiles([memberIds[1], 'auth_required']),
  };
  assert.equal(summarize(disabled).missing, 0);
  assert.equal(summarize(disabled).authError, 1);
  assert.equal(summarize(disabled).abnormal, 2);
  const view = buildCodexApiServiceAccountView([], scoped, disabled);
  assert.ok(!view.memberAccounts.some((account) => account.id === memberIds[0]));
  assert.deepEqual(scoped.accountIds, []);
  const depleted = { ...sources, workbuddyCli: profiles([memberIds[1], null, 0]) };
  assert.equal(summarize(depleted).quotaLimited, 1);
  assert.equal(summarize(sources).available, 2);
  state.accountHealth[1] = health(memberIds[1], true);
  assert.equal(summarize(sources).cooldown, 1);
  assert.equal(summarize(sources).available, 1);
});

test('overview fetches independent sources and a failed read stays unconfirmed', async () => {
  const ready = deferred<void>();
  let reads = 0;
  const source = (error: string | null) => {
    const state = { accounts: [], loading: false, error, fetchAccounts: () => {
      reads++;
      return ready.promise;
    } };
    return Object.assign((select: (s: typeof state) => unknown) => select(state), { getState: () => state });
  };
  const cliState = { accounts: [], loaded: true, readError: 'timeout', load: source(null).getState().fetchAccounts };
  const h = loadHookModule(new URL('../hooks/useCodexApiServiceAccounts.ts', import.meta.url), {
    '../stores/useAccountStore': { useAccountStore: source(null) },
    '../stores/useWorkbuddyAccountStore': { useWorkbuddyAccountStore: source(null) },
    '../stores/useCodebuddyCliLoginStore': { useCodebuddyCliLoginStore: (select: any) => select(cliState) },
    '../presentation/codexAcpQuotaPool': { serviceQuotaPools: () => null },
    './useWorkbuddyCliCredits': { useWorkbuddyCliCredits: () => ({ lookup: () => undefined }) },
    './useChatGptPlanOverview': { useChatGptPlanOverview: () => ({}) },
  });
  const scoped = {
    ...collection,
    accountIds: [],
    apiKeys: [
      { inheritAccountPool: true, accountIds: ['antigravity-oauth:inherited'] },
      { providerGateway: {}, accountIds: ['antigravity-oauth:internal'] },
      { workbuddyDelegate: {}, accountIds: ['workbuddy-oauth:delegate'] },
      { accountIds: [memberIds[1]] },
    ],
    accountPools: [{ accountIds: [memberIds[0]] }],
  };
  const loading = h.render(() => h.exports.useCodexApiServiceAccounts([], scoped, false));
  assert.equal(reads, 2);
  assert.deepEqual([...loading.unconfirmedAccountIds], memberIds.slice(0, 2));
  ready.resolve();
  await settlePromises();
  assert.deepEqual([...h.flush().unconfirmedAccountIds], [memberIds[1]]);
  assert.equal(reads, 2);
  h.unmount();
});

test('recovery reports only failed IDs from the submitted batch and clears handled IDs', () => {
  const waiting = new Map([['a', 'A***'], ['b', 'B***'], ['c', 'C***']]);
  const result = { accountIds: ['a', 'b', 'd'], errors: { a: 'CODEX_ACCOUNT_NOT_FOUND', d: 'unrelated' } };
  assert.deepEqual(consumeAccountRecoveryResult(waiting, result), [{ name: 'A***', error: 'CODEX_ACCOUNT_NOT_FOUND' }]);
  assert.deepEqual([...waiting.keys()], ['c']);
  assert.deepEqual(consumeAccountRecoveryResult(waiting, result), []);
  assert.deepEqual(consumeAccountRecoveryResult(waiting, { accountIds: ['c'], errors: {} }), []);
  assert.equal(waiting.size, 0);
});


test('API bar filters and counts refer to the same identities, including shared transports and pending sources', () => {
  const view = buildCodexApiServiceAccountView([], collection, { ...sources, workbuddyChecked: false });
  const [ag, wb, pending] = memberIds;
  const copy = { ...view.healthAccounts[0], id: 'official-alias' };
  const result = accountPoolDetails([...view.healthAccounts, copy], [...memberIds, copy.id], {
    accountHealth: [health(ag, true), health(copy.id), health(wb)],
    accountPoolHealth: [],
    collection: { pausedAccountIds: [wb] },
    serviceMembers: [
      { sourceAccountId: ag, accountId: copy.id, mode: 'official', paused: false },
      { sourceAccountId: ag, accountId: ag, mode: 'codex', paused: false },
    ],
  }, view.unconfirmedAccountIds);
  assert.deepEqual(result.members.map(item => [item.sourceId, item.state]), [
    [ag, 'available'], [wb, 'paused'], [pending, 'unconfirmed'],
  ]);
  assert.equal(result.summary.total, 3);
  assert.equal(result.summary.available, 1);
  assert.equal(result.summary.cooldown, 0);
  assert.equal(result.summary.unconfirmed, 1);
  assert.equal(result.summary.abnormal, 0);
});

test('CLI account health follows CLI setup, not desktop failures or billing-only errors', () => {
  const ids = ['ok', 'denied', 'zero', 'login', 'unbound', 'paused', 'cooling'].map(id => 'workbuddy-oauth:' + id);
  const source = {
    ...sources, antigravityAccounts: [],
    workbuddyAccounts: ids.map(id => ({
      ...sources.workbuddyAccounts[0], id: id.split(':')[1], status: 'reauth_required',
      quota_query_last_error: 'WORKBUDDY_REAUTH_REQUIRED',
    })),
    workbuddyCli: new Map(ids.filter(id => !id.endsWith('unbound')).map(id => [id, {
      memberId: id, inPool: !id.endsWith('paused'),
      setupError: id.endsWith('login') ? 'auth_required' : id.endsWith('cooling') ? 'cooldown' : null,
      credits: {
        remaining: id.endsWith('zero') ? 0 : 80, updatedAt: 1000, nextExpiryAt: null, expiring24h: null,
        stale: false, refreshing: false, error: id.endsWith('denied') ? 'quota_denied' : null,
      },
    }])),
  };
  const scoped = { ...collection, accountIds: ids, pausedAccountIds: [ids[5]] };
  const view = buildCodexApiServiceAccountView([], scoped, source);
  const healthById = new Map(view.healthAccounts.map(row => [row.id, row.service_source_issue]));
  assert.equal(healthById.get(ids[0]), undefined);
  assert.equal(healthById.get(ids[1]), undefined);
  assert.equal(healthById.get(ids[2]), 'quota');
  assert.equal(healthById.get(ids[3]), 'auth');
  assert.equal(healthById.get(ids[4]), 'unavailable');
  assert.equal(view.healthAccounts.find(row => row.id === ids[4])?.service_source_cli_bound, false);
  assert.equal(view.healthAccounts.find(row => row.id === ids[3])?.service_source_cli_bound, true);
  assert.ok(view.memberAccounts.every(row => !row.service_source_issue));
  const report = accountPoolDetails(view.healthAccounts, ids, {
    collection: scoped, accountHealth: [health(ids[0], true)], accountPoolHealth: [],
  }, view.unconfirmedAccountIds);
  assert.equal(report.summary.cooldown, 2);
  assert.equal(report.summary.authError, 1);
  assert.equal(report.summary.quotaLimited, 1);
  assert.equal(report.members.find(m => m.sourceId === ids[5])?.state, 'paused');
});

test('API service and overview derive primary balances from updated CLI observations, not menu snapshots', async () => {
  const store = { accounts: [], loaded: true, loading: false, error: null, load: async () => {}, fetchAccounts: async () => {} };
  const provider = Object.assign((select: (s: typeof store) => unknown) => select(store), { getState: () => store });
  let latest = 321;
  const cli = {
    memberId: null, setupError: null, version: '2.192.0', inPool: true, members: [{
      memberId: memberIds[1], inPool: true, setupError: null,
      credits: { remaining: 20, updatedAt: 1, expiring24h: null, nextExpiryAt: null, refreshing: false, stale: false, error: null },
    }],
  };
  const page = loadHookModule(new URL('../hooks/useCodexApiServiceAccounts.ts', import.meta.url), {
    '../stores/useAccountStore': { useAccountStore: provider },
    '../stores/useWorkbuddyAccountStore': { useWorkbuddyAccountStore: provider },
    '../stores/useCodebuddyCliLoginStore': { useCodebuddyCliLoginStore: provider },
    './useChatGptPlanOverview': { useChatGptPlanOverview: () => ({ accounts: [], displaySourceIds: new Map() }) },
    './useWorkbuddyCliCredits': { useWorkbuddyCliCredits: () => ({
      lookup: () => ({ ...cli.members[0].credits, remaining: latest }),
      refresh: async (memberId: string) => ({
        ...cli.members[0].credits, remaining: latest, error: memberId !== memberIds[1] || latest === 0 ? 'queue_timeout' : null,
      }),
    }) },
  });
  const render = () => page.render(() => page.exports.useCodexApiServiceAccounts([], collection, false, cli));
  assert.equal(render().quotaPoolSummary.platforms.find((p: {platform: string}) => p.platform === 'workbuddy').credits, 321);
  assert.equal(await render().refreshWorkbuddyCli('present'), true);
  assert.equal(await render().refreshWorkbuddyCli('unbound'), false);
  latest = 0;
  assert.equal(render().quotaPoolSummary.platforms.find((p: {platform: string}) => p.platform === 'workbuddy').credits, 0);
  assert.equal(await render().refreshWorkbuddyCli('present'), false);
  page.unmount();
});

test('only the independent login is offered to a new pool even when desktop accounts are loaded', () => {
  const view = buildCodexApiServiceAccountView([], { ...collection, accountIds: [] }, {
    ...sources, antigravityAccounts: [], workbuddyCli: profiles(['workbuddy-oauth:independent', null]),
    cliLogins: [{ id: 'independent', name: 'CLI user', planType: 'PRO', needsLogin: false, credits: {
      remaining: 0, updatedAt: 1000, nextExpiryAt: null, expiring24h: null, stale: false, refreshing: false, error: null,
    } }],
  });
  assert.deepEqual(view.memberAccounts.map(row => [row.id, row.account_name, row.api_provider_name]),
    [['workbuddy-oauth:independent', 'CLI user', 'CodeBuddy CLI']]);
});
