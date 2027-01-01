import assert from 'node:assert/strict';
import test from 'node:test';
import { isRecentCodexSwitch } from './codexDesktopLogin';

test('desktop login warnings ignore restored sessions, late events and newer selections', () => {
  const account = { id: 'local', last_switched_at: 1000 };
  assert.equal(isRecentCodexSwitch(account, 'local', 1_004_000), true);
  assert.equal(isRecentCodexSwitch(account, 'local', 1_120_001), false);
  assert.equal(isRecentCodexSwitch(account, 'other', 1_004_000), false);
  assert.equal(isRecentCodexSwitch(account, 'local', 999_000), false);
  assert.equal(isRecentCodexSwitch({ id: 'local' }, 'local', 1_004_000), false);
  assert.equal(isRecentCodexSwitch(null, 'local', 1_004_000), false);
});
