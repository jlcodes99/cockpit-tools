import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, settlePromises } from '../../tests/helpers/reactHookHarness';
import { refreshAccountBatch, refreshClaudeAccounts } from './accountRefreshBatch';
import type { ClaudeAccount } from '../types/claude';

test('a waiting or unavailable current account cannot skip the other card target', async () => {
  const pending = deferred<void>();
  const started: string[] = [];
  const result = refreshAccountBatch(['current', 'recommended'], async (id) => {
    started.push(id);
    if (id === 'current') await pending.promise;
  });
  await settlePromises();
  assert.deepEqual(started, ['current', 'recommended']);
  pending.reject(new Error('unavailable'));
  assert.deepEqual(await result, { failed: 1, succeeded: 1, firstError: 'unavailable' });
});

test('Claude refreshes the selected platform, retains all successes and reloads once', async () => {
  const accounts = Array.from({ length: 100 }, (_, index) => ({
    id: String(index + 1), auth_mode: index === 0 ? 'api_key' : 'oauth',
  } as ClaudeAccount));
  const seen = new Set<string>();
  let reloads = 0;
  let active = 0; let peak = 0;
  const result = await refreshClaudeAccounts(accounts, {
    usesProvider: account => account.id === '1',
    refreshProvider: async (account) => { seen.add(account.id); },
    refreshQuota: async (id) => {
      active++;
      peak = Math.max(peak, active);
      await Promise.resolve();
      active--;
      seen.add(id);
      if (id === '11') throw new Error('network');
      return { id, quota_error: id === '12' ? { message: 'expired' } : undefined } as ClaudeAccount;
    },
    reload: async () => { reloads++; },
  });
  assert.equal(seen.size, 100);
  assert.equal(result.failed, 2);
  assert.equal(result.succeeded, 98);
  assert.equal(reloads, 1);
  assert.ok(peak > 1 && peak <= 3);
});

test('a large account refresh keeps all results with at most three simultaneous requests', async () => {
  let active = 0;
  let peak = 0;
  const seen = new Set<number>();
  const result = await refreshAccountBatch(Array.from({length: 1000}, (_, id) => id), async id => {
    seen.add(id);
    peak = Math.max(++active, peak);
    await Promise.resolve();
    active--;
    if (id % 50 === 0) throw new Error('unavailable');
  });
  assert.equal(seen.size, 1000);
  assert.equal(peak, 3);
  assert.equal(result.succeeded, 980);
  assert.equal(result.failed, 20);
});
