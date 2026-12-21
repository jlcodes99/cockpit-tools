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
    const sync = () => {
      clearTimer();
      if (isHidden()) return;
      const current = Date.now();
      // An empty list has no timer. A later import or cached response must not
      // start its countdown from the time the empty page was first mounted.
      if (current !== nowMs) {
        setNowMs(current);
        return;
      }
      schedule();
    };

    const schedule = () => {
      if (isHidden()) return;
      const current = Date.now();
      if (current >= earliestUpcomingMs || Math.abs(current - nowMs) >= maxIntervalMs) {
        setNowMs(current);
        return;
      }
      cancelTimer = scheduleStaticCountdownTick(
        [earliestUpcomingMs],
        () => setNowMs(Date.now()),
        { nowMs: current, maxIntervalMs },
      );
    };

    schedule();

    if (typeof document !== 'undefined') {
      document.addEventListener('visibilitychange', sync);
    }
    if (typeof window !== 'undefined') {
      window.addEventListener('focus', sync);
    }

    return () => {
      clearTimer();
      if (typeof document !== 'undefined') {
        document.removeEventListener('visibilitychange', sync);
      }
      if (typeof window !== 'undefined') {
        window.removeEventListener('focus', sync);
      }
    };
  }, [earliestUpcomingMs, maxIntervalMs, nowMs]);

  return nowMs;
}
