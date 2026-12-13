import assert from 'node:assert/strict';
import test from 'node:test';
import {
  getGrokPlanPresentation,
  getGrokPlanPresentationForLabel,
  getMinimaxCodePlanPresentation,
  getMinimaxCodePlanPresentationForLabel,
  getQoderPlanPresentation,
  getQoderPlanPresentationForLabel,
  getZcodePlanPresentation,
  getZcodePlanPresentationForLabel,
  getZedPlanPresentation,
} from './providerPlanBadge';

const account = { id: 'account', email: 'example@test.invalid', access_token: '', created_at: 0, last_used: 0 } as const;
const t = (key: string) => key;

test('Qoder and Qoder CN preserve the reported tier and use its color in label-only views', () => {
  for (const source of [
    { auth_user_plan_raw: { plan_tier_name: 'Pro Plus' } },
    { auth_user_info_raw: { userTag: 'Pro Plus' } },
  ]) {
    const plan = getQoderPlanPresentation({ ...account, plan_type: 'Free', ...source });
    assert.deepEqual(plan, { label: 'Pro Plus', className: 'pro' });
    assert.deepEqual(plan, getQoderPlanPresentationForLabel(' Pro Plus '));
  }
  assert.deepEqual(getQoderPlanPresentation(account), { label: 'UNKNOWN', className: 'unknown' });
});

test('Grok preserves provider labels and distinguishes API keys from a missing tier', () => {
  const paid = getGrokPlanPresentation({ ...account, quota: { subscriptionTier: 'SuperGrok Heavy', products: [] } }, t);
  assert.deepEqual(paid, { label: 'SuperGrok Heavy', className: 'pro' });
  assert.deepEqual(paid, getGrokPlanPresentationForLabel('SuperGrok Heavy', t));
  assert.deepEqual(getGrokPlanPresentation({ ...account, auth_mode: 'api_key' }, t), { label: 'API_KEY', className: 'pro' });
  assert.deepEqual(getGrokPlanPresentation(account, t), { label: 'common.none', className: 'free' });
  assert.deepEqual(getGrokPlanPresentationForLabel(null, t), getGrokPlanPresentation(account, t));
  assert.deepEqual(getGrokPlanPresentationForLabel('Free', t), { label: 'Free', className: 'free' });
});

test('ZCode uses the overview color for team, API key, provider and direct plan labels', () => {
  const base = { ...account, provider: 'zai_cn' };
  const team = { ...base, team_plan: { organization_id: 'org', project_id: 'project' }, plan_type: 'Pro' };
  assert.deepEqual(getZcodePlanPresentation(team), { label: 'Team · Pro', className: 'unknown' });
  assert.deepEqual(getZcodePlanPresentation({ ...team, auth_mode: 'api_key' }), { label: 'API Key', className: 'unknown' });
  assert.deepEqual(getZcodePlanPresentation(base), { label: 'Z.ai (CN)', className: 'unknown' });
  assert.deepEqual(getZcodePlanPresentation({ ...base, plan_type: 'Pro' }), { label: 'Pro', className: 'pro' });
  assert.deepEqual(getZcodePlanPresentationForLabel('Team · Pro'), getZcodePlanPresentation(team));
});

test('MiniMax Code uses membership tier before name and localizes the empty state', () => {
  const quota_raw = { membership: { token_plan_tier: 'Starter', plan_name: 'Legacy' } };
  const plan = getMinimaxCodePlanPresentation({ ...account, quota_raw }, t);
  assert.deepEqual(plan, { label: 'Starter', className: 'free' });
  assert.deepEqual(plan, getMinimaxCodePlanPresentationForLabel('Starter', t));
  assert.deepEqual(getMinimaxCodePlanPresentation(account, t), { label: 'common.unknown', className: 'free' });
});

test('Zed strips the provider prefix and applies provider-specific tones', () => {
  const base = { ...account, github_login: 'example', user_id: 'user' };
  assert.deepEqual(getZedPlanPresentation({ ...base, plan_raw: 'zed_team' }), { label: 'TEAM', className: 'enterprise' });
  assert.deepEqual(getZedPlanPresentation({ ...base, plan_raw: 'zed_pro_trial' }), { label: 'PRO_TRIAL', className: 'trial' });
  assert.deepEqual(getZedPlanPresentation(base), { label: 'UNKNOWN', className: 'unknown' });
});
