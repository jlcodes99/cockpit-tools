import test from 'node:test';
import assert from 'node:assert/strict';
import type { CodexAccount } from '../types/codex';
import { getRecommendedCodexAccount } from './floatingCardSelectors';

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
