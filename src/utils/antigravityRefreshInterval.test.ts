import assert from 'node:assert/strict';
import test from 'node:test';
import {
  isAntigravityRefreshOptionAllowed,
  normalizeAntigravityRefreshMinutes,
} from './antigravityRefreshInterval';

test('normalization leaves every interval unchanged without an active wakeup', () => {
  for (const value of [-1, 1, 2, 5, 15, 30]) {
    assert.equal(normalizeAntigravityRefreshMinutes(value, false), value);
  }
});

test('normalization preserves one and two minute intervals and caps larger values', () => {
  assert.equal(normalizeAntigravityRefreshMinutes(1, true), 1);
  assert.equal(normalizeAntigravityRefreshMinutes(2, true), 2);
  for (const value of [-1, 5, 10, 15, 30]) {
    assert.equal(normalizeAntigravityRefreshMinutes(value, true), 2);
  }
});

test('active wakeup permits only the existing one or two minute intervals', () => {
  for (const value of ['-1', '0', '-2', '1.5', 'custom', '5', '10', '15', '27']) {
    assert.equal(isAntigravityRefreshOptionAllowed(value, true), false);
    assert.equal(isAntigravityRefreshOptionAllowed(value, false), true);
  }
  assert.equal(isAntigravityRefreshOptionAllowed('1', true), true);
  assert.equal(isAntigravityRefreshOptionAllowed('2', true), true);
});
