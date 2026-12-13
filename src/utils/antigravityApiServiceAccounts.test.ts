import assert from 'node:assert/strict';
import test from 'node:test';
import type { Account } from '../types/account';
import { getCodexPlanBadgePresentation, getCodexPlanFilterKey, type CodexAccount } from '../types/codex';
import { buildAntigravityAccountPresentation, buildCodexAccountPresentation } from '../presentation/platformAccountPresentation';
import { buildCodexServiceMemberView, filterCodexServiceMemberView } from './codexServiceMemberView';
import { buildCodexPlanFilterOptions } from './codexAccountOverview';
import { antigravityApiServiceAccounts } from './antigravityApiServiceAccounts.ts';
import { workbuddyApiServiceAccounts } from './workbuddyApiServiceAccounts.ts';
import { filterCodexLocalAccessAccountIds } from './codexLocalAccessAccounts.ts';

const account = (id: string): Account => ({
  id,
  email: `${id}@example.invalid`,
  token: { access_token: 'fixture-secret', refresh_token: 'fixture-secret', expires_in: 30, expiry_timestamp: 30, token_type: 'Bearer' },
  created_at: 1,
  last_used: 1,
});

test('API account labels, ACP snapshots and plan filters agree with the Antigravity overview', () => {
  const plans = ['G1-ULTRA-LITE-TIER', 'g1_ultra_lite_tier', 'g1-ultra-tier', 'G1-PRO-TIER', 'free-tier', 'future-tier', 'UNKNOWN'];
  const accounts = plans.map((subscription_tier, index) => ({
    ...account(String(index)), quota: { models: [], last_updated: 1, subscription_tier },
  }));
  const rows = antigravityApiServiceAccounts(accounts, null);
  const t = ((key: string) => key) as Parameters<typeof buildCodexAccountPresentation>[1];
  rows.forEach((row, index) => {
    const overview = buildAntigravityAccountPresentation(accounts[index], [], t);
    assert.equal(row.plan_type, plans[index] === 'UNKNOWN' ? undefined : plans[index]);
    const snapshot = { ...row, api_credential_kind: 'antigravity_acp', service_source_plan_badge: undefined };
    for (const account of [row, snapshot]) {
      const actual = buildCodexAccountPresentation(account, t);
      assert.equal(actual.planLabel, overview.planLabel);
      assert.equal(actual.planClass.split(' ')[0], overview.planClass);
      assert.equal(getCodexPlanBadgePresentation(account, { preserveRawNonProLabel: true }).label, overview.planLabel);
      assert.equal(getCodexPlanFilterKey(account), overview.planLabel.toUpperCase());
    }
  });
  const view = buildCodexServiceMemberView({ accounts: rows, sourceAccounts: rows, memberIds: [], groups: [] });
  const filters = buildCodexPlanFilterOptions(view.counts);
  assert.ok(filters.some(item => item.label === 'ULTRA 5X (2)'));
  assert.ok(filters.some(item => item.label === 'ULTRA 20X (1)'));
  assert.ok(filters.some(item => item.label === 'FREE (1)'));
  const selected = filterCodexServiceMemberView(view, {
    filterTypes: ['ULTRA 5X'], searchQuery: '', tagFilter: [], groupFilter: [],
    resolveDisplayName: account => account.email, compareAccounts: () => 0,
  });
  assert.deepEqual(selected.map(row => row.id), rows.slice(0, 2).map(row => row.id));
  const [first] = rows;
  assert.equal(getCodexPlanBadgePresentation({ ...first, api_credential_kind: 'workbuddy_acp',
    service_source_plan_badge: undefined }).label, plans[0]);
});

test('Antigravity account selection respects gateway mode and retains existing inactive members', () => {
  const accounts = [
    account('ready'),
    { ...account('pending'), pending_oauth: true },
    { ...account('included'), disabled: true },
  ];
  const collection = {
    accountIds: ['antigravity-oauth:included'],
    antigravityAccountModels: { 'antigravity-oauth:included': [{ id: 'gemini' }] },
  };
  const rows = antigravityApiServiceAccounts(accounts, { ...collection, gatewayMode: 'native' });
  assert.deepEqual(rows.map(({ id }) => id), ['antigravity-oauth:ready', 'antigravity-oauth:included']);
  assert.deepEqual(rows[1].api_model_catalog, ['antigravity/gemini']);
  assert.equal(JSON.stringify(rows).includes('fixture-secret'), false);
  assert.deepEqual(
    antigravityApiServiceAccounts([], { ...collection, gatewayMode: 'native' }).map(({ id }) => id),
    ['antigravity-oauth:included'],
  );
  assert.deepEqual(
    antigravityApiServiceAccounts(accounts, { ...collection, gatewayMode: 'sidecar' }).map(({ id }) => id),
    ['antigravity-oauth:included'],
  );
});

test('the member filter distinguishes each account platform without guessing from a provider label', async () => {
  const { getCodexServiceMemberPlatform } = await import('./codexServiceMemberView.ts');
  const { selectCodexLocalAccessMemberRows } = await import('../components/codex/codexGrokMemberRows.tsx');
  const account = (id: string, fields: Partial<CodexAccount> = {}): CodexAccount => ({
    id, email: `${id}@example.invalid`, auth_mode: 'apikey',
    tokens: { access_token: '', id_token: '' }, created_at: 1, last_used: 1,
    ...fields,
  });
  const codex = account('codex', { api_provider_name: 'Grok' });
  const antigravity = account('antigravity', { api_credential_kind: 'antigravity_oauth' });
  const grok = account('grok:other', { upstream_grok_account_id: 'other' });
  const workbuddy = account('workbuddy', { api_credential_kind: 'workbuddy_acp' });
  const zcode = account('zcode', { api_credential_kind: 'zcode_oauth' });
  const rows = [codex, antigravity, grok, workbuddy, zcode];
  assert.deepEqual(rows.map(getCodexServiceMemberPlatform), ['codex', 'antigravity', 'grok', 'workbuddy', 'zcode']);

  const input = {
    codexAccounts: [codex, antigravity, workbuddy, zcode], grokRows: [grok], grokAccounts: [],
    manageGrok: true,
  };
  assert.deepEqual(selectCodexLocalAccessMemberRows({ ...input, selectedPlatforms: ['codex'] }), [codex]);
  assert.deepEqual(selectCodexLocalAccessMemberRows({ ...input, selectedPlatforms: ['antigravity', 'grok'] }), [antigravity, grok]);
  assert.equal(selectCodexLocalAccessMemberRows({ ...input, selectedPlatforms: [] }).length, rows.length);
});

test('Free accounts from every platform are visible and manually selectable', async () => {
  const { selectCodexLocalAccessMemberRows } = await import('../components/codex/codexGrokMemberRows.tsx');
  const codexFree: CodexAccount = {
    id: 'codex-free', email: 'free@example.invalid', auth_mode: 'oauth', plan_type: 'FREE',
    tokens: { access_token: 'fixture', id_token: '' }, created_at: 1, last_used: 1,
  };
  const codexPro = { ...codexFree, id: 'codex-pro', plan_type: 'PRO' };
  const providerFree = { ...codexFree, id: 'third-party-api', auth_mode: 'apikey' as const };
  const [workbuddy] = workbuddyApiServiceAccounts([{
    id: 'workbuddy', email: 'workbuddy@example.invalid', plan_type: 'FREE',
    access_token: 'fixture', created_at: 1, last_used: 1,
  }], null);
  assert.equal(workbuddy.plan_type, 'FREE');
  const antigravity = { ...providerFree, id: 'antigravity-oauth:free', api_credential_kind: 'antigravity_oauth' as const };
  const zcode = { ...providerFree, id: 'zcode:free', api_credential_kind: 'zcode_oauth' as const };
  const grok = { ...providerFree, id: 'grok:free', upstream_grok_account_id: 'free' };
  const input = {
    codexAccounts: [codexFree, codexPro, providerFree, workbuddy, antigravity, zcode],
    grokRows: [grok], grokAccounts: [], manageGrok: true, selectedPlatforms: [],
  };

  const visible = selectCodexLocalAccessMemberRows(input);
  assert.deepEqual(visible, [...input.codexAccounts, grok]);
  const selected = [codexFree.id, workbuddy.id];
  assert.deepEqual(filterCodexLocalAccessAccountIds(selected, visible), selected);
});
