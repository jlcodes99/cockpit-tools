import assert from 'node:assert/strict';
import test from 'node:test';
import { TRAE_PRODUCT_TYPE } from '../types/trae';
import {
  getClaudePlanPresentation,
  getCursorPlanPresentation,
  getGitHubCopilotPlanPresentation,
  getKiroPlanPresentation,
  getTraePlanPresentation,
  getWindsurfPlanPresentation,
} from './editorPlanBadge';
import {
  buildClaudeAccountPresentation,
  buildCursorAccountPresentation,
  buildGitHubCopilotAccountPresentation,
  buildKiroAccountPresentation,
  buildTraeAccountPresentation,
  buildWindsurfAccountPresentation,
} from './platformAccountPresentation';

const t = (key: string) => key;
const account = { id: 'a', email: 'a@example.test', access_token: '', created_at: 0, last_used: 0 };
const editor = { ...account, github_login: 'a', github_id: 1, github_access_token: '', copilot_token: '' };
const badge = ({ planLabel, planClass }: { planLabel: string; planClass: string }) =>
  ({ label: planLabel, className: planClass });

test('Claude refines Max using account metadata and keeps Desktop subscriptions separate', () => {
  const cli = { ...account, plan_type: 'max', claude_config_raw: { oauthAccount: { rateLimitTier: 'default_claude_max_20x' } } };
  const expected = { label: 'Max 20x', className: 'ultra' };
  assert.deepEqual(getClaudePlanPresentation({ plan_type: 'claude-max-20x' }, t), expected);
  assert.deepEqual(getClaudePlanPresentation(cli, t), expected);
  assert.deepEqual(badge(buildClaudeAccountPresentation(cli, t)), expected);
  const desktop = { ...cli, auth_mode: 'desktop_oauth' as const, plan_type: 'Stripe Subscription' };
  assert.deepEqual(getClaudePlanPresentation(desktop, t), { label: 'claude.desktopOAuth.planUnknown', className: 'unknown' });
  assert.equal(getClaudePlanPresentation({ ...desktop, plan_type: 'My Plan' }, t).label, 'My Plan');
});

test('Copilot uses premium entitlement for individual plans and keeps a business SKU authoritative', () => {
  const individual = { ...editor, copilot_plan: 'individual', copilot_quota_snapshots: { premium_models: { entitlement: 1500 } } };
  const expected = { label: 'PRO+', className: 'pro-plus' };
  assert.deepEqual(getGitHubCopilotPlanPresentation({ plan_type: 'PRO_PLUS' }), expected);
  assert.deepEqual(getGitHubCopilotPlanPresentation(individual), expected);
  assert.deepEqual(badge(buildGitHubCopilotAccountPresentation(individual, t)), expected);
  assert.deepEqual(getGitHubCopilotPlanPresentation({ ...individual, copilot_token: 'sku=business' }),
    { label: 'BUSINESS', className: 'business' });
});

test('Windsurf and Kiro use the same plan with or without the overview credits summary', () => {
  const windsurf = { ...editor, plan_type: 'Free', windsurf_plan_status: { planInfo: { planName: 'TEAMS_ULTIMATE' } } };
  const teams = { label: 'Teams Ultimate', className: 'teams-ultimate' };
  assert.deepEqual(getWindsurfPlanPresentation(windsurf), teams);
  assert.deepEqual(badge(buildWindsurfAccountPresentation(windsurf, t)), teams);
  const kiro = { ...account, plan_type: 'FREE', kiro_usage_raw: { subscriptionInfo: { subscriptionName: 'Kiro Pro+' } } };
  const pro = { label: 'Kiro Pro+', className: 'pro' };
  assert.deepEqual(getKiroPlanPresentation(kiro), pro);
  assert.deepEqual(badge(buildKiroAccountPresentation(kiro, t)), pro);
});

test('Cursor uses membership over plan and separates enterprise and team styles', () => {
  const ultra = { ...account, membership_type: 'unified_ultra', plan_type: 'free' };
  assert.deepEqual(getCursorPlanPresentation(ultra), { label: 'X Ultra', className: 'ultra' });
  assert.deepEqual(badge(buildCursorAccountPresentation(ultra, t)), getCursorPlanPresentation(ultra));
  for (const isEnterprise of [true, false]) {
    const member = { ...account, membership_type: 'enterprise', cursor_auth_raw: { isEnterprise } };
    assert.equal(getCursorPlanPresentation(member).className, isEnterprise ? 'enterprise' : 'team');
  }
});

test('Trae and Solo keep the region-specific subscription returned by the selected pack', () => {
  for (const platformId of ['trae', 'trae_cn', 'trae_solo', 'trae_solo_cn']) {
    const pack = { entitlement_base_info: { product_type: TRAE_PRODUCT_TYPE.PRO_PLUS }, display_desc: 'CN Pro+' };
    const source = { ...account, trae_auth_raw: { platformId }, trae_usage_raw: { user_entitlement_pack_list: [pack] } };
    const expected = { label: platformId.endsWith('_cn') ? 'CN Pro+' : 'Pro+', className: 'pro' };
    assert.deepEqual(getTraePlanPresentation(source), expected);
    assert.deepEqual(badge(buildTraeAccountPresentation(source, t)), expected);
  }
});

test('Windsurf credit rows show compact amounts and distinguish zero from unavailable credits', () => {
  const row = (status: Record<string, number>, key: string) =>
    buildWindsurfAccountPresentation({ ...editor, windsurf_plan_status: status }, t)
      .quotaItems.find(item => item.key === key);
  const prompt = row({ availablePromptCredits: 20, usedPromptCredits: 5 }, 'prompt');
  assert.equal(prompt?.valueText, '15 / 20');
  assert.equal(prompt?.progressPercent, 25);
  assert.equal(row({ availablePromptCredits: 20, usedPromptCredits: 20 }, 'prompt')?.valueText, '0 / 20');
  assert.equal(row({ availableFlexCredits: 0 }, 'addon')?.valueText, '0');
  assert.equal(row({ availableFlexCredits: 10, usedFlexCredits: 3 }, 'addon')?.valueText, '7');
  assert.equal(row({}, 'credits_left')?.valueText, 'windsurf.credits.leftUnknown');
  assert.equal(row({ availableFlexCredits: 0 }, 'credits_left')?.valueText, 'windsurf.credits.left');
  for (const key of ['prompt', 'addon']) {
    const unknown = row({}, key);
    assert.equal(unknown?.valueText, 'common.none');
    assert.equal(unknown?.left, undefined);
    assert.equal(unknown?.showProgress, false);
  }
});
