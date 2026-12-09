import { useEffect } from 'react';
import { useCodebuddyCnAccountStore } from '../stores/useCodebuddyCnAccountStore';
import { CURRENT_ACCOUNT_CHANGED_EVENT, type AccountSyncEventPayload } from '../utils/accountSyncEvents';
import { subscribeTauriEvent } from '../utils/tauriEventListener';

export function useCodebuddyCnAccountSync() {
  useEffect(() => subscribeTauriEvent<AccountSyncEventPayload>(CURRENT_ACCOUNT_CHANGED_EVENT, ({ payload }) => {
    if (payload?.platformId !== 'codebuddy_cn' || payload.reason !== 'automation-switch') return;

    const store = useCodebuddyCnAccountStore.getState();
    // Read the saved selection so a delayed event cannot restore an older account.
    if (store.accounts.some((account) => account.id === payload.accountId)) {
      void store.fetchCurrentAccountId();
    } else {
      void store.fetchAccounts();
    }
  }), []);
}
