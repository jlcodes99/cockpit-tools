import assert from 'node:assert/strict';
import test from 'node:test';
import { PACKAGE_CODE } from '../types/codebuddy-suite';
import { workbuddyApiServiceAccounts } from '../utils/workbuddyApiServiceAccounts';
import { getCodebuddySuitePlanBadge, getCodebuddySuiteSnapshotPlanBadge } from './codebuddyPlanBadge';

const paid = {
  plan_type: 'FREE',
  quota_raw: { userResource: { data: { resources: [{ PackageCode: PACKAGE_CODE.advanced, Status: 0 }] } } },
};

test('CodeBuddy and domestic WorkBuddy use the active plan for cards, snapshots and API members', () => {
  const pro = { label: 'PRO', className: 'pro' };
  for (const platform of ['codebuddy', 'codebuddy_cn', 'workbuddy'] as const) {
    assert.deepEqual(getCodebuddySuitePlanBadge(platform, paid), pro);
    assert.deepEqual(getCodebuddySuiteSnapshotPlanBadge(platform, ' pro '), pro);
    assert.deepEqual(getCodebuddySuitePlanBadge(platform, { ...paid, profile_raw: { type: 'exclusive' } }),
      { label: 'ENTERPRISE', className: 'enterprise' });
    assert.deepEqual(getCodebuddySuiteSnapshotPlanBadge(platform, null), { label: 'UNKNOWN', className: 'unknown' });
  }
  const account = { ...paid, id: 'wb', email: 'wb@example.test', access_token: '', created_at: 1, last_used: 1 };
  const [member] = workbuddyApiServiceAccounts([account], null);
  assert.deepEqual(member.service_source_plan_badge, pro);
  assert.equal(account.plan_type, 'FREE');
});

test('WorkBuddy AI preserves international edition names and badge styles in snapshots', () => {
  const cases = [
    [paid, 'Advanced', 'pro'],
    [{ profile_raw: { type: 'ultimate' } }, 'Team', 'enterprise'],
    [{ profile_raw: { type: 'exclusive' } }, 'Enterprise Plan', 'enterprise'],
    [{ plan_type: 'pro_trial' }, 'Pro-Trial', 'trial'],
    [{ plan_type: 'flagship' }, 'Ultimate', 'pro'],
    [{ plan_type: 'private-edition' }, 'private-edition', 'unknown'],
  ] as const;
  for (const [account, label, className] of cases) {
    assert.deepEqual(getCodebuddySuitePlanBadge('workbuddy_ai', account), { label, className });
    assert.deepEqual(getCodebuddySuiteSnapshotPlanBadge('workbuddy_ai', label), { label, className });
  }
});

test('CodeBuddy paid packages take priority over gifts only while active', () => {
  const gift = { PackageCode: PACKAGE_CODE.gift, Status: 0 };
  for (const key of ['proMon', 'proYear', 'proMonPlus', 'youth', 'advanced', 'flagship'] as const) {
    for (const [Status, expected] of [[3, 'PRO'], [2, 'TRIAL']] as const) {
      const Accounts = [gift, { PackageCode: PACKAGE_CODE[key], Status }];
      const usage_raw = { data: { Response: { Data: { Accounts } } } };
      assert.equal(getCodebuddySuitePlanBadge('codebuddy_cn', { usage_raw }).label, expected, key);
    }
  }
});
