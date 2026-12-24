import assert from 'node:assert/strict';
import test from 'node:test';
import {
  defaultOrder,
  setCodexResetCreditPreference,
  updateCodexSwitchRules,
  type CodexSwitchOrder,
} from './CodexSwitchRules';

const base: CodexSwitchOrder = {
  rules: ['plan', 'remaining'],
  plans: ['plus', 'pro'],
};

test('adds reset credit with the default preference and preserves rule order', () => {
  assert.deepEqual(updateCodexSwitchRules(base, ['plan', 'reset_credit', 'remaining']), {
    rules: ['plan', 'reset_credit', 'remaining'],
    plans: ['plus', 'pro', 'team', 'business', 'enterprise', 'edu', 'go', 'free'],
    reset_credit_preference: 'with_credit_first',
  });
  const changed = setCodexResetCreditPreference(
    updateCodexSwitchRules(base, ['plan', 'reset_credit', 'remaining']),
    'without_credit_first',
  );
  assert.deepEqual(changed.rules, ['plan', 'reset_credit', 'remaining']);
  assert.equal(changed.reset_credit_preference, 'without_credit_first');
});

test('removing reset credit cleans its preference and default order stays minimal', () => {
  const value: CodexSwitchOrder = {
    rules: ['reset_credit', 'remaining'],
    plans: [],
    reset_credit_preference: 'without_credit_first',
  };
  assert.deepEqual(updateCodexSwitchRules(value, ['remaining']), {
    rules: ['remaining'],
    plans: [],
  });
  assert.deepEqual(defaultOrder, { rules: [], plans: [] });
});
