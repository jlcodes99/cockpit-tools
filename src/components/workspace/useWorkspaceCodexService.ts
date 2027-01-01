import { useEffect, useRef, useState } from 'react';
import {
  getCodexServiceOverview, isCodexApiServiceCurrent, type CodexServiceOverview,
} from '../../services/codexLocalAccessService';
import { subscribeCodexLocalAccessStateUpdates } from '../../utils/codexLocalAccessStateUpdates';
import { CURRENT_ACCOUNT_CHANGED_EVENT, type AccountSyncEventPayload } from '../../utils/accountSyncEvents';
import { subscribeTauriEvent } from '../../utils/tauriEventListener';

interface ServiceState {
  // The default binding can be known even while the runtime is unavailable.
  current?: boolean;
  overview?: CodexServiceOverview;
  failed?: boolean;
}

export type WorkspaceCodexService = ServiceState & { retry: () => void };

export function useWorkspaceCodexService(enabled: boolean, onLeaveService: () => void): WorkspaceCodexService | undefined {
  const [state, setState] = useState<ServiceState>({});
  const retry = useRef<() => void>(undefined);
  useEffect(() => {
    if (!enabled) {
      setState({});
      return;
    }
    let active = true;
    let reading = false;
    let queued = false;
    let wasCurrent = false;
    // A switch can arrive during either read. Only publish the latest binding
    // and never attach a late service snapshot to the new current account.
    const refresh = async () => {
      if (reading) {
        queued = true;
        return;
      }
      reading = true;
      setState(previous => previous.failed ? { current: previous.current } : previous);
      do {
        queued = false;
        let current: boolean | undefined;
        try {
          current = await isCodexApiServiceCurrent();
          if (!active || queued) continue;
          if (!current) {
            if (wasCurrent) onLeaveService();
            wasCurrent = false;
            setState(previous => previous.current === false ? previous : { current: false });
            continue;
          }
          wasCurrent = true;
          setState(previous => previous.current && !previous.failed ? previous : { current: true });
          const overview = await getCodexServiceOverview();
          if (active && !queued) setState({ current: true, overview });
        } catch (error) {
          if (active && !queued) {
            console.warn('[Workspace] Failed to read Codex API service', error);
            setState({ current, failed: true });
          }
        }
      } while (active && queued);
      reading = false;
    };
    retry.current = refresh;
    const stopService = subscribeCodexLocalAccessStateUpdates(refresh);
    const stopAccount = subscribeTauriEvent<AccountSyncEventPayload>(CURRENT_ACCOUNT_CHANGED_EVENT, ({ payload }) => {
      if (payload?.platformId === 'codex') void refresh();
    });
    window.addEventListener('config-updated', refresh);
    window.addEventListener('focus', refresh);
    void refresh();
    return () => {
      active = false;
      retry.current = undefined;
      stopService();
      stopAccount();
      window.removeEventListener('config-updated', refresh);
      window.removeEventListener('focus', refresh);
    };
  }, [enabled, onLeaveService]);
  return enabled ? { ...state, retry: () => retry.current?.() } : undefined;
}
