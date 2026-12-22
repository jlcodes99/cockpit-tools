import test from 'node:test';
import assert from 'node:assert/strict';
import type { ClaudeAccount } from '../types/claude';
import type { CodexAccount } from '../types/codex';
import { getRecommendedClaudeAccount, getRecommendedCodexAccount } from './floatingCardSelectors';

test('desktop recommendations ignore quota-only and API-only identities but allow a renewable login', () => {
  const row = (id: string, percent: number, data = {}) => ({
    id, quota: { hourly_percentage: percent, weekly_percentage: percent },
    tokens: { access_token: 'old', refresh_token: 'renew' }, ...data,
  } as CodexAccount);
  const current = row('current', 15);
  const login = row('login', 50);
  const unsupported = [
    row('web', 98, { token_source_mode: 'chatgpt_web_session' }),
    row('agent', 99, { agent_identity: { agent_runtime_id: 'api' } }),
  ];
  assert.equal(getRecommendedCodexAccount([current, ...unsupported, login], current.id), login);
  assert.equal(getRecommendedCodexAccount([current, ...unsupported], current.id), null);
});

test('a Claude account whose login was rejected is not recommended for its saved quota', () => {
  const row = (id: string, used: number, code?: string) => ({
    id, quota: { five_hour_percentage: used, seven_day_percentage: used },
    quota_error: code ? { code, message: 'failed', timestamp: 0 } : null,
  } as ClaudeAccount);
  const current = row('current', 90);
  const rejected = row('rejected', 0, 'desktop_session_invalid');
  const offline = row('offline', 40, 'desktop_usage_refresh_failed');
  assert.equal(getRecommendedClaudeAccount([current, rejected, offline], current.id), offline);
  assert.equal(getRecommendedClaudeAccount([current, rejected], current.id), null);
});
