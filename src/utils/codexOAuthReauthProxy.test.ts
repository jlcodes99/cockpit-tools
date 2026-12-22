import assert from 'node:assert/strict';
import test from 'node:test';
import type { CodexAccount } from '../types/codex';
import { oauthProxyUseAfterStart, oauthStartProxyArgs, shouldDefaultReauthProxy } from './codexOAuthReauthProxy';

test('only an existing OAuth account on a supported embedded browser defaults to its effective exit', () => {
  const account = { id: 'account' } as CodexAccount;
  const base = { active: true, account, browserProxySupported: true };
  assert.equal(shouldDefaultReauthProxy(base), true);
  assert.equal(shouldDefaultReauthProxy({ ...base, active: false }), false);
  assert.equal(shouldDefaultReauthProxy({ ...base, account: null }), false);
  for (const browserProxySupported of [false, null]) {
    assert.equal(shouldDefaultReauthProxy({ ...base, browserProxySupported }), false);
  }
  for (const extra of [{ auth_mode: 'apikey' }, { authorization_status: 'pending' }, { api_provider_id: 'other' }]) {
    assert.equal(shouldDefaultReauthProxy({ ...base, account: { ...account, ...extra } as CodexAccount }), false);
  }
});

test('OAuth proxy selection distinguishes account, explicit, disabled and no configured exit', () => {
  const selection = { enabled: true, input: '', usesAccountExit: true, reauthAccountId: 'account' };
  assert.deepEqual(oauthStartProxyArgs(selection), { proxyUrl: null, reauthAccountId: 'account' });
  const explicit = 'socks5://127.0.0.1:18281';
  assert.deepEqual(oauthStartProxyArgs({ ...selection, input: explicit }),
    { proxyUrl: explicit, reauthAccountId: null });
  assert.deepEqual(oauthStartProxyArgs({ ...selection, enabled: false, input: explicit }),
    { proxyUrl: null, reauthAccountId: null });
  assert.deepEqual(oauthProxyUseAfterStart({ ...selection, proxy: null }),
    { enabled: false, usesAccountExit: false, input: null, label: null });
});
