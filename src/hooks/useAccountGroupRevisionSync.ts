import { useEffect } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { createAccountGroupRevisionSync } from '../utils/accountGroupRevisionSync';
import { isMainWindowContentVisible, subscribeMainWindowContentVisibility } from '../utils/mainWindowContentVisibility';

/** External group writers can change the database while the page remains mounted. */
export function useAccountGroupRevisionSync(platform: string, reload: () => Promise<void>) {
  useEffect(() => {
    const sync = createAccountGroupRevisionSync(
      async () => (await invoke<{ revision: number }>('load_account_group_snapshot', { platform })).revision,
      reload,
      error => console.warn(`[AccountGroups] Failed to synchronize ${platform} groups:`, error),
      isMainWindowContentVisible,
    );
    let timer: number | undefined;
    const check = () => {
      if (isMainWindowContentVisible()) void sync.check();
    };
    const stopTimer = () => {
      if (timer === undefined) return;
      window.clearInterval(timer);
      timer = undefined;
    };
    const syncVisibility = () => {
      if (!isMainWindowContentVisible()) {
        stopTimer();
      } else if (timer === undefined) {
        timer = window.setInterval(check, 5_000);
        check();
      }
    };
    const stopVisibility = subscribeMainWindowContentVisibility(syncVisibility);
    syncVisibility();
    window.addEventListener('focus', check);
    return () => {
      sync.dispose();
      stopTimer();
      stopVisibility();
      window.removeEventListener('focus', check);
    };
  }, [platform, reload]);
}
