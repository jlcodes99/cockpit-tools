import assert from 'node:assert/strict';
import { test } from 'node:test';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { PACKAGE_CODE, type WorkbuddyAccount } from '../types/workbuddy';
import { workbuddyNeedsReauthorization } from '../utils/workbuddyAuth';
import { getWorkbuddyCredits } from '../utils/workbuddyCredits';

test('WorkBuddy refresh reports a credit query error, keeps the last balance, and clears the error on recovery', async (t) => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: {} });
  Object.defineProperty(globalThis, 'localStorage', {
    configurable: true,
    value: { getItem: () => null, setItem: () => {} },
  });
  t.after(() => {
    clearMocks();
    Reflect.deleteProperty(globalThis, 'window');
    Reflect.deleteProperty(globalThis, 'localStorage');
  });

  const { useWorkbuddyAccountStore } = await import('./useWorkbuddyAccountStore');
  const { refreshToken, fetchAccounts } = useWorkbuddyAccountStore.getState();
  const accountId = 'workbuddy-fixture';
  const quotaError = 'BUDDY_RESOURCE_HTTP: get-user-resource 503';
  const reauthError = 'WORKBUDDY_REAUTH_REQUIRED';
  const quotaSnapshot = (remaining: number) => ({
    userResource: { data: { resources: [{ commodity_code: PACKAGE_CODE.freeMon, total: 500, remaining }] } },
  });
  let account: WorkbuddyAccount = {
    id: accountId,
    email: 'workbuddy@example.test',
    access_token: 'fixture',
    created_at: 1,
    last_used: 1,
    usage_updated_at: 1,
    quota_raw: quotaSnapshot(500),
  };
  let refreshOutcome: 'quota-error' | 'reauth-required' | 'success' = 'quota-error';
  mockIPC((command, args) => {
    switch (command) {
      case 'refresh_workbuddy_token':
        assert.deepEqual(args, { accountId });
        if (refreshOutcome === 'reauth-required') {
          account = { ...account, quota_query_last_error: reauthError };
          return Promise.reject(reauthError);
        }
        account = refreshOutcome === 'success'
          ? { ...account, quota_raw: quotaSnapshot(0), quota_query_last_error: null, usage_updated_at: 2 }
          : { ...account, quota_query_last_error: quotaError };
        return account;
      case 'list_workbuddy_accounts':
        return [account];
      case 'get_provider_current_account_id':
        return accountId;
      default:
        assert.fail(`Unexpected command: ${command}`);
    }
  });

  await fetchAccounts();
  await assert.rejects(refreshToken(accountId), { message: quotaError });
  const [cachedAccount] = useWorkbuddyAccountStore.getState().accounts;
  assert.equal(cachedAccount.quota_query_last_error, quotaError);
  assert.equal(cachedAccount.usage_updated_at, 1);
  assert.equal(workbuddyNeedsReauthorization(cachedAccount), false);
  assert.equal(getWorkbuddyCredits(cachedAccount).left, 500);

  refreshOutcome = 'reauth-required';
  await assert.rejects(refreshToken(accountId), (error) => error === reauthError);
  const [expiredAccount] = useWorkbuddyAccountStore.getState().accounts;
  assert.equal(expiredAccount.quota_query_last_error, reauthError);
  assert.equal(workbuddyNeedsReauthorization(expiredAccount), true);
  assert.equal(getWorkbuddyCredits(expiredAccount).left, 500);

  refreshOutcome = 'success';
  await refreshToken(accountId);
  const [refreshedAccount] = useWorkbuddyAccountStore.getState().accounts;
  assert.equal(refreshedAccount.quota_query_last_error, null);
  assert.equal(refreshedAccount.usage_updated_at, 2);
  assert.equal(workbuddyNeedsReauthorization(refreshedAccount), false);
  assert.equal(getWorkbuddyCredits(refreshedAccount).left, 0);
});
