import assert from 'node:assert/strict';
import test from 'node:test';
import { accountPoolDetails, consumeAccountRecoveryResult, summarizeAccountPoolHealth } from '../components/codex/codexLocalAccessModalModel';
import type { Account } from '../types/account';
import type { CodexLocalAccessAccountHealth, CodexLocalAccessCollection } from '../types/codexLocalAccess';
import { PACKAGE_CODE } from '../types/workbuddy';
import { deferred, loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';
import { buildCodexApiServiceAccountView } from './codexApiServiceAccountView';

const memberIds = ['antigravity-oauth:present', 'workbuddy-oauth:present', 'workbuddy-oauth:removed'];
const collection = { accountIds: memberIds, gatewayMode: 'native' } as CodexLocalAccessCollection;
const sources = {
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
    workbuddyAccounts: [{ ...sources.workbuddyAccounts[0], status: 'reauth_required' }],
  };
  assert.equal(summarize(disabled).missing, 0);
  assert.equal(summarize(disabled).authError, 1);
  assert.equal(summarize(disabled).abnormal, 2);
  const view = buildCodexApiServiceAccountView([], scoped, disabled);
  assert.ok(!view.memberAccounts.some((account) => account.id === memberIds[0]));
  assert.deepEqual(scoped.accountIds, []);
  const depleted = { ...sources, workbuddyAccounts: [{
    ...sources.workbuddyAccounts[0],
    quota_raw: { userResource: { data: { resources: [{ commodity_code: PACKAGE_CODE.freeMon, total: 500, remaining: 0 }] } } },
  }] };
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
  const h = loadHookModule(new URL('../hooks/useCodexApiServiceAccounts.ts', import.meta.url), {
    '../stores/useAccountStore': { useAccountStore: source(null) },
    '../stores/useWorkbuddyAccountStore': { useWorkbuddyAccountStore: source('timeout') },
    '../presentation/codexAcpQuotaPool': { serviceQuotaPools: () => null },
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
