import { useEffect, useState } from 'react';
import { getCodexServiceOverview } from '../../services/codexLocalAccessService';
import { subscribeCodexLocalAccessStateUpdates } from '../../utils/codexLocalAccessStateUpdates';
import { LOCAL_ENVIRONMENT_ID, useRemoteEnvironmentStore } from '../../stores/useRemoteEnvironmentStore';

/** The scoped API credential belongs to the local shared gateway, never an SSH host. */
export function useAntigravityApiServiceEntry() {
  const local = useRemoteEnvironmentStore((state) => state.activeEnvironmentId) === LOCAL_ENVIRONMENT_ID;
  const [lan, setLan] = useState<boolean | null>(null);
  useEffect(() => {
    if (!local) {
      setLan(null);
      return;
    }
    let active = true;
    let revision = 0;
    async function refresh() {
      const request = ++revision;
      try {
        const overview = await getCodexServiceOverview();
        if (active && request === revision) setLan(overview.accessScope === 'lan');
      } catch (error) {
        if (!active || request !== revision) return;
        console.warn('Could not read the local gateway scope', error);
        // Keep an already known LAN gateway hidden. On an initial read error
        // the local dialog can show the failure and offer a retry.
        setLan((previous) => previous ?? false);
      }
    }
    const unsubscribe = subscribeCodexLocalAccessStateUpdates(refresh);
    void refresh();
    return () => { active = false; unsubscribe(); };
  }, [local]);
  const available = local && lan === false;
  const [requested, setRequested] = useState(false);
  useEffect(() => {
    if (!available) setRequested(false);
  }, [available]);
  return {
    available,
    open: available && requested,
    show: () => { if (available) setRequested(true); },
    close: () => setRequested(false),
  };
}
