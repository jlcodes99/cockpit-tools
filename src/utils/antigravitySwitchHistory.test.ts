import assert from 'node:assert/strict';
import test from 'node:test';
import { formatAntigravityAutoSwitchQuotaReason } from './antigravitySwitchHistory';
import type { AntigravityAutoSwitchReason } from '../services/accountService';

const reason = (hitGroups: AntigravityAutoSwitchReason['hitGroups']): AntigravityAutoSwitchReason => ({
  rule: 'group_below_threshold', threshold: 80, scopeMode: 'any_group', selectedGroupIds: [],
  selectedGroupNames: [], hitGroups, candidateCount: 1, selectedPolicy: '',
});

test('switch history shows the effective quota thresholds recorded for each family or window', () => {
  assert.deepEqual(formatAntigravityAutoSwitchQuotaReason(reason([
    { groupId: 'claude', groupName: 'Claude', percentage: 25, threshold: 40 },
    { groupId: 'gemini', groupName: 'Gemini', percentage: 5, threshold: 10 },
  ])), { quotaThreshold: '40% / 10', hitGroups: 'Claude=25% (≤40%)、Gemini=5% (≤10%)' });
  assert.deepEqual(formatAntigravityAutoSwitchQuotaReason(reason([
    { groupId: 'claude', groupName: 'Claude', percentage: 5, threshold: 10 },
    { groupId: 'gemini', groupName: 'Gemini', percentage: 8, threshold: 10 },
  ])), { quotaThreshold: '10', hitGroups: 'Claude=5% (≤10%)、Gemini=8% (≤10%)' });
});

test('old switch history rows keep their legacy threshold and hit text', () => {
  assert.deepEqual(formatAntigravityAutoSwitchQuotaReason(reason([
    { groupId: 'claude', groupName: 'Claude', percentage: 5 },
  ])), { quotaThreshold: '80', hitGroups: 'Claude=5%' });
  assert.deepEqual(formatAntigravityAutoSwitchQuotaReason(reason([])), { quotaThreshold: 80, hitGroups: '' });
});
