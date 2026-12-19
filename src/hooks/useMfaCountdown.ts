import { useSyncExternalStore } from 'react';
import { getMfaTimeRemaining } from '../utils/mfaVault';

const currentSecond = () => Math.floor(Date.now() / 1000);
const inactive = () => () => {};

function subscribeToClock(notify: () => void) {
  let timer: number | undefined;
  const sync = () => {
    window.clearTimeout(timer);
    if (document.visibilityState === 'hidden') return;
    timer = window.setTimeout(sync, 1000 - (Date.now() % 1000));
    notify();
  };
  sync();
  document.addEventListener('visibilitychange', sync);
  window.addEventListener('focus', sync);
  window.addEventListener('pageshow', sync);
  return () => {
    document.removeEventListener('visibilitychange', sync);
    window.removeEventListener('focus', sync);
    window.removeEventListener('pageshow', sync);
    window.clearTimeout(timer);
  };
}

/** Timers request a refresh. Read the clock at render time even if a tick was delayed. */
export function useMfaSecond(active: boolean): number {
  return useSyncExternalStore(active ? subscribeToClock : inactive, currentSecond, currentSecond);
}

export function useMfaCountdown(active: boolean, secret?: string): number {
  return getMfaTimeRemaining(useMfaSecond(active), secret);
}
