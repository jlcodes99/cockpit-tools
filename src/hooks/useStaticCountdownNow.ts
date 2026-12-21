import { useEffect, useState } from 'react';
import {
  DEFAULT_STATIC_COUNTDOWN_INTERVAL_MS,
  getEarliestUpcomingTargetMs,
  scheduleStaticCountdownTick,
} from '../utils/staticCountdownClock';

/**
 * Advances a local clock snapshot so persisted reset countdowns keep ticking
 * offline without external network polling. Uses a single timer per caller,
 * pauses while the document is hidden, and syncs immediately on focus/return.
 */
export function useStaticCountdownNow(
  targetsMs: ReadonlyArray<number | null | undefined>,
  maxIntervalMs = DEFAULT_STATIC_COUNTDOWN_INTERVAL_MS,
): number {
  const [nowMs, setNowMs] = useState(() => Date.now());
  const earliestUpcomingMs = getEarliestUpcomingTargetMs(targetsMs, nowMs);

  useEffect(() => {
    if (earliestUpcomingMs === null) {
      return undefined;
    }

    let cancelTimer: (() => void) | undefined;
    const clearTimer = () => {
      cancelTimer?.();
      cancelTimer = undefined;
    };
    const isHidden = () =>
      typeof document !== 'undefined' && document.hidden;
    const schedule = () => {
      clearTimer();
      if (isHidden()) {
        return;
      }
      cancelTimer = scheduleStaticCountdownTick(
        [earliestUpcomingMs],
        () => setNowMs(Date.now()),
        { nowMs, maxIntervalMs },
      );
    };

    const handleVisibilityChange = () => {
      if (isHidden()) {
        clearTimer();
      } else {
        clearTimer();
        setNowMs(Date.now());
      }
    };
    const handleFocus = () => {
      if (!isHidden()) {
        clearTimer();
        setNowMs(Date.now());
      }
    };

    schedule();

    if (typeof document !== 'undefined') {
      document.addEventListener('visibilitychange', handleVisibilityChange);
    }
    if (typeof window !== 'undefined') {
      window.addEventListener('focus', handleFocus);
    }

    return () => {
      clearTimer();
      if (typeof document !== 'undefined') {
        document.removeEventListener('visibilitychange', handleVisibilityChange);
      }
      if (typeof window !== 'undefined') {
        window.removeEventListener('focus', handleFocus);
      }
    };
  }, [earliestUpcomingMs, maxIntervalMs, nowMs]);

  return nowMs;
}
