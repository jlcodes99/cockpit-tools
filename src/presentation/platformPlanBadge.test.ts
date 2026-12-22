import assert from 'node:assert/strict';
import test from 'node:test';
import { ALL_PLATFORM_IDS, isAccountPlatform } from '../types/platform';
import { getPlatformPlanBadge, getSnapshotPlanBadge, isPlanPlatform } from './platformPlanBadge';
import { buildGrokMemberRowAccounts } from '../components/codex/codexGrokMemberRows';
import { buildCodexAccountPresentation } from './platformAccountPresentation';

const t = (key: string) => key;
const base = { id: 'a', email: 'a@example.invalid', created_at: 1, last_used: 1 };
const codex = { ...base, tokens: { access_token: '', id_token: '' }, plan_type: 'PRO' };

test('every account platform has a plan resolver, including regional variants', () => {
  for (const id of ALL_PLATFORM_IDS) assert.equal(isPlanPlatform(id), isAccountPlatform(id), id);
  assert.equal(isPlanPlatform('constructor'), false);
});

test('the account platform owns the meaning of PRO, including Codex bindings without source details', () => {
  const id = 'b'.repeat(32);
  const sources = [
    ['antigravity', 'PRO', 'pro'],
    ['workbuddy', 'PRO', 'pro'],
    ['codex', 'PRO 200', 'pro codex-pro-max'],
  ] as const;
  for (const [platform, label, className] of sources) {
    const binding = platform === 'codex' ? 'normal' : 'codex_' + platform + '_' + id;
    const live = getPlatformPlanBadge('codex', {
      ...codex, id: binding, api_credential_kind: platform === 'codex' ? undefined : platform + '_acp',
    }, t);
    const snapshot = getSnapshotPlanBadge('codex', binding, 'PRO', t);
    for (const badge of [live, snapshot]) {
      assert.equal(badge.label, label);
      assert.equal(badge.className, className);
    }
  }
  const mapped = getSnapshotPlanBadge('codex', 'codex_antigravity_' + id, 'G1_ULTRA_TIER', t);
  assert.equal(mapped.label, 'ULTRA 20X');
  assert.equal(mapped.title, 'G1_ULTRA_TIER');
  assert.equal(getSnapshotPlanBadge('codex', 'other', null, t).label, '—');
  assert.equal(getSnapshotPlanBadge('claudeAgent', undefined, 'claude-max-20x', t).label, 'Max 20x');
  assert.equal(getSnapshotPlanBadge('gemini_desktop', undefined, 'TIER2', t).className, 'raw-value gemini-desktop-tier gemini-desktop-tier-tier2');
});

test('a Grok member row in Codex uses the Grok tier and leaves provider credentials untouched', () => {
  const account = { ...base, access_token: '' as const, plan_type: 'SuperGrok Heavy' };
  const [row] = buildGrokMemberRowAccounts({
    t, accounts: [account], searchQuery: '', tagFilterActive: false, groupFilterActive: false,
    requireValidAccounts: false, selectedTypes: new Set(),
  });
  const overview = getPlatformPlanBadge('grok', account, t);
  const member = buildCodexAccountPresentation(row, t);
  assert.equal(member.planLabel, overview.label);
  assert.equal(member.planClass, overview.className);
  assert.equal(row.upstream_grok_account_id, account.id);
  assert.equal(row.auth_mode, 'apikey');
});

test('Gemini Teams Standard is a Team plan even with the generic Standard suffix', () => {
  for (const [name, label] of [['Gemini Teams Standard', 'TEAM'], ['Gemini Team Standard', 'TEAM'], ['Gemini Enterprise Standard', 'ENTERPRISE'], ['standard-tier', 'FREE']]) {
    assert.equal(getSnapshotPlanBadge('antigravity', undefined, name, t).label, label);
  }
});
