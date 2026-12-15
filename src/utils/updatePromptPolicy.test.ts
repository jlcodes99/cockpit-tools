import assert from 'node:assert/strict';
import test from 'node:test';
import { UpdatePromptPolicy } from './updatePromptPolicy';

test('the restart prompt honors the latest preference and an open manual dialog', () => {
  const policy = new UpdatePromptPolicy();
  policy.applyPreference(true);
  policy.openManual();
  assert.equal(policy.openAutomatic('1.2.3', 'popup'), false);
  policy.close();
  policy.applyPreference(false);
  assert.equal(policy.openAutomatic('1.2.3', 'popup'), false);
  policy.applyPreference(true);
  assert.equal(policy.openAutomatic('1.2.3', 'normal'), false);
  assert.equal(policy.openAutomatic('1.2.3', 'popup'), true);
  policy.close();
  assert.equal(policy.openAutomatic('1.2.3', 'popup'), false);
});
