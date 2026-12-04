import assert from 'node:assert/strict';
import test from 'node:test';
import { ALL_PLATFORM_IDS } from '../types/platform';
import { platformCliSkill, type CliAccountTarget } from './platformCliSkill';

function examples(target: CliAccountTarget) {
  const skill = platformCliSkill(target, target);
  const blocks = [...skill.matchAll(/^```json\n([\s\S]*?)\n```$/gm)];
  assert.equal(blocks.length, 3);
  return blocks.map((block) => JSON.parse(block[1]));
}

test('every account target has parseable list, quota and switch examples for the same account', () => {
  const targets: CliAccountTarget[] = ALL_PLATFORM_IDS.filter(id =>
    id !== 'codex_api_service' && id !== 't3code' && id !== 'gemini_desktop');
  for (const target of [...targets, 'codebuddy_cn_cli' as const]) {
    const [list, quota, result] = examples(target);
    assert.ok(Array.isArray(list));
    assert.equal(list[0].id, quota.accountId);
    assert.equal(list[0].id, result.accountId);
    assert.equal(quota.platform, target === 'codebuddy_cn_cli' ? 'codebuddy_cn' : target);
    assert.equal(quota.quota.status, 'available');
    assert.ok(Object.keys(quota.quota.data).length > 0);
    assert.equal(result.platform, target);
    assert.ok(Array.isArray(result.warnings));
    assert.equal(result.effect === 'cli_launch_dispatched', target === 'codebuddy_cn_cli');
  }
});

test('CodeBuddy CN query examples match across both targets and show expiry and model restrictions', () => {
  const [list, quota, desktopSwitch] = examples('codebuddy_cn');
  const [cliList, cliQuota, launch] = examples('codebuddy_cn_cli');
  assert.deepEqual(cliList, list);
  assert.deepEqual(cliQuota, quota);
  assert.equal(list[0].quota.data.remainingCredits, quota.quota.data.remainingCredits);
  assert.ok(quota.quota.data.expiringCredits > 0);
  assert.equal(quota.rateLimit.entries[0].status, 'rate_limited');
  assert.ok(quota.rateLimit.entries[0].resetAtMs > quota.rateLimit.entries[0].observedAtMs);
  assert.equal(quota.rateLimit.entries[0].recoveredAtMs, null);
  assert.equal(desktopSwitch.effect, 'client_credentials_applied');
  assert.equal(launch.effect, 'cli_launch_dispatched');
});
