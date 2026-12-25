import { useEffect, useState } from 'react';
import { LOCAL_ENVIRONMENT_ID, useRemoteEnvironmentStore } from '../../stores/useRemoteEnvironmentStore';

/** The scoped API credential belongs to the local shared gateway, never an SSH host. */
export function useAntigravityApiServiceEntry() {
  const available = useRemoteEnvironmentStore((state) => state.activeEnvironmentId) === LOCAL_ENVIRONMENT_ID;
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
