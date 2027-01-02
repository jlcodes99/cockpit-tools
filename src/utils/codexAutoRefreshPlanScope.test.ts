import assert from 'node:assert/strict';
import test from 'node:test';
import type { CodexAccount } from '../types/codex';
import { createCodexAutomaticQuotaRefreshPredicate, supportsCodexQuotaRefresh } from './codexAutoRefreshPlanScope';

test('pending Codex accounts skip all quota refreshes until login, then honor automatic plan selection', () => {
  const plus = createCodexAutomaticQuotaRefreshPredicate(['plus']);
  const free = createCodexAutomaticQuotaRefreshPredicate(['free']);
  const draft = { authorization_status: 'pending', plan_type: 'plus' } as CodexAccount;
  assert.equal(plus(draft), false);
  assert.equal(supportsCodexQuotaRefresh(draft), false);
  const saved = { plan_type: 'plus', tokens: { access_token: 'access', refresh_token: 'refresh' } } as CodexAccount;
  assert.equal(supportsCodexQuotaRefresh(saved), true);
  assert.equal(plus(saved), true);
  assert.equal(free(saved), false);
});

test('frozen Codex accounts skip automatic quota refresh while remaining supported for manual refresh', () => {
  const plus = createCodexAutomaticQuotaRefreshPredicate(['plus']);
  const frozen = {
    plan_type: 'plus',
    frozen: true,
    tokens: { access_token: 'access', refresh_token: 'refresh' },
  } as CodexAccount;
  assert.equal(supportsCodexQuotaRefresh(frozen), true);
  assert.equal(plus(frozen), false);
  assert.equal(plus({ ...frozen, frozen: false }), true);
});
