import assert from 'node:assert/strict';
import test from 'node:test';
import type { CodexAccount } from '../types/codex';
import {
  canAutoRefreshCodexApiKeyUsage,
  selectAutoPollRemoteCodexApiKeyAccounts,
  shouldAutoBackfillDashboardCodexApiUsage,
} from './codexApiKeyAutoUsage';
import { isCodexApiKeyUsageQueryEligible } from './codexDeepSeekAccess';

function makeApiKeyAccount(id: string, overrides: Partial<CodexAccount> = {}): CodexAccount {
  return {
    id,
    email: `${id}@example.invalid`,
    auth_mode: 'apikey',
    openai_api_key: 'fixture-key',
    api_base_url: 'https://api.deepseek.com',
    api_wire_api: 'chat_completions',
    tokens: { id_token: '', access_token: '' },
    created_at: 1,
    last_used: 1,
    ...overrides,
  } as CodexAccount;
}

test('empty-cache auto backfill skips frozen API key accounts while manual eligibility stays open', () => {
  const frozen = makeApiKeyAccount('frozen-deepseek', { frozen: true });
  const active = makeApiKeyAccount('active-deepseek', { frozen: false });

  assert.equal(canAutoRefreshCodexApiKeyUsage(frozen), false);
  assert.equal(canAutoRefreshCodexApiKeyUsage(active), true);

  // Shared manual query eligibility must not block frozen accounts.
  assert.equal(isCodexApiKeyUsageQueryEligible(frozen, null, undefined), true);
  assert.equal(isCodexApiKeyUsageQueryEligible(active, null, undefined), true);

  // Unfreezing restores automatic eligibility.
  assert.equal(canAutoRefreshCodexApiKeyUsage({ ...frozen, frozen: false }), true);
});

test('visible 30s remote poll skips cached frozen accounts and queries active ones', () => {
  const frozenRemote = makeApiKeyAccount('frozen-remote', { frozen: true });
  const activeRemote = makeApiKeyAccount('active-remote', { frozen: false });
  const activeLocal = makeApiKeyAccount('active-local', { frozen: false });
  const cache = {
    'frozen-remote': { summary: { cockpit: { version: 1 } } },
    'active-remote': { summary: { cockpit: { version: 1 } } },
  };

  assert.deepEqual(
    selectAutoPollRemoteCodexApiKeyAccounts([frozenRemote, activeRemote, activeLocal], cache).map(
      (account) => account.id,
    ),
    ['active-remote'],
  );

  // Manual refresh remains eligible for cached frozen remote accounts.
  assert.equal(
    isCodexApiKeyUsageQueryEligible(frozenRemote, null, cache['frozen-remote'].summary as never),
    true,
  );

  // Unfreezing restores remote polling on the next tick.
  assert.deepEqual(
    selectAutoPollRemoteCodexApiKeyAccounts([{ ...frozenRemote, frozen: false }, activeRemote], cache).map(
      (account) => account.id,
    ),
    ['frozen-remote', 'active-remote'],
  );
});

test('dashboard current-account auto backfill skips frozen, cached, and non-provider accounts', () => {
  const frozen = makeApiKeyAccount('frozen-dashboard', { frozen: true });
  const active = makeApiKeyAccount('active-dashboard', { frozen: false });
  const newApi = makeApiKeyAccount('new-api', {
    api_provider_id: 'new_api',
    api_base_url: 'https://provider.example.invalid/v1',
    frozen: false,
  });

  assert.equal(shouldAutoBackfillDashboardCodexApiUsage(frozen, undefined), false);
  assert.equal(shouldAutoBackfillDashboardCodexApiUsage(active, undefined), true);
  assert.equal(shouldAutoBackfillDashboardCodexApiUsage(active, { updatedAt: 1 }), false);
  assert.equal(shouldAutoBackfillDashboardCodexApiUsage(newApi, undefined), false);

  // Manual dashboard refresh still targets visible frozen API key accounts; unfreezing restores backfill.
  assert.equal(isCodexApiKeyUsageQueryEligible(frozen, null, undefined), true);
  assert.equal(shouldAutoBackfillDashboardCodexApiUsage({ ...frozen, frozen: false }, undefined), true);
});
