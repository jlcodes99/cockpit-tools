import assert from 'node:assert/strict';
import test from 'node:test';
import { refreshPlatformId } from './autoRefreshScheduler';

test('refresh tasks check the disabled platform ID without conflating other clients', () => {
  assert.equal(refreshPlatformId('claude'), 'claude_manager');
  assert.equal(refreshPlatformId('ghcp'), 'github-copilot');
  for (const key of ['cursor', 'claude_code', 'codebuddy', 'codebuddy_cn', 'workbuddy_ai']) {
    assert.equal(refreshPlatformId(key), key);
  }
});
