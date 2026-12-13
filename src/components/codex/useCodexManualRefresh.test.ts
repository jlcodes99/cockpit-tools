import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';

function fixture() {
  const backups = [deferred<{ path: string }>(), deferred<{ path: string }>()];
  let saved = 0;
  const account = { id: 'fixture' };
  const h = loadHookModule(new URL('./useCodexManualRefresh.ts', import.meta.url), {
    '../../types/codex': { isStandardCodexOAuthAccount: () => true },
    '../../services/codexService': { forceRefreshCodexTokens: async () => account },
    '../../stores/useCodexAccountStore': {
      useCodexAccountStore: { getState: () => ({ applyAccountSnapshot: () => { saved++; } }) },
    },
    '../../services/scheduledBackupService': {
      backUpRefreshedCodexAccount: () => backups[saved - 1].promise,
    },
  }, { console: { warn() {} } });
  h.render(() => h.exports.useCodexManualRefresh(account, () => {}, () => {}));
  return { h, backups, saved: () => saved };
}

test('successful token refresh releases the preview before backup and a late backup cannot reopen it', async () => {
  const { h, backups, saved } = fixture();
  void h.flush().handleForceRefresh();
  await settlePromises();
  assert.equal(saved(), 1);
  assert.equal(h.flush().forceRefreshing, false);
  assert.equal(h.flush().manualRefreshResult.status, 'backing-up');
  h.flush().closeManualRefreshResult();
  assert.equal(h.flush().manualRefreshResult, null);
  backups[0].resolve({ path: 'done' });
  await settlePromises();
  assert.equal(h.flush().manualRefreshResult, null);
  h.unmount();
});

test('late backup results never replace a newer refresh or turn a saved token into a failure', async () => {
  const { h, backups } = fixture();
  void h.flush().handleForceRefresh();
  await settlePromises();
  h.flush().closeManualRefreshResult();
  void h.flush().handleForceRefresh();
  await settlePromises();
  backups[0].resolve({ path: 'previous' });
  await settlePromises();
  assert.equal(h.flush().manualRefreshResult.status, 'backing-up');
  backups[1].reject(new Error('read-only'));
  await settlePromises();
  assert.equal(h.flush().manualRefreshResult.status, 'success');
  assert.equal(h.flush().manualRefreshResult.backupError, 'read-only');
  h.unmount();
});
