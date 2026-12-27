import { useRef, useState } from 'react';
import type { PlatformId } from '../types/platform';

type Action = 'switch' | 'refresh';
type AccountAction = (accountId: string) => Promise<unknown>;

export function useDashboardAccountActions(
  onStart: () => void,
  onError: (action: Action, platform: PlatformId, accountId: string, error: unknown) => void,
) {
  const pending = useRef(new Set<string>());
  const [busy, setBusy] = useState<ReadonlySet<string>>(new Set());

  // Imported accounts can have the same id across platforms. Only suppress
  // duplicate work for the same action and the same platform account.
  const run = async (key: string, action: Action, platform: PlatformId, id: string, task: AccountAction) => {
    if (pending.current.has(key)) return;
    pending.current.add(key);
    setBusy(new Set(pending.current));
    onStart();
    try {
      await task(id);
    } catch (error) {
      onError(action, platform, id, error);
    } finally {
      pending.current.delete(key);
      setBusy(new Set(pending.current));
    }
  };

  return (platform: PlatformId, id: string, switchAccount: AccountAction, refresh?: AccountAction) => {
    const switchKey = `switch:${platform}:${id}`;
    const refreshKey = `refresh:${platform}:${id}`;
    return {
      onSwitch: () => run(switchKey, 'switch', platform, id, switchAccount),
      onRefresh: refresh ? () => run(refreshKey, 'refresh', platform, id, refresh) : undefined,
      isSwitching: busy.has(switchKey),
      isRefreshing: busy.has(refreshKey),
    };
  };
}
