import { useEffect, useState } from 'react';
import { getMfaTimeRemaining } from '../utils/mfaVault';

/** Align the preview with the system clock, including after a suspended WebView resumes. */
export function useMfaSecond(active: boolean): number {
  const [second, setSecond] = useState(() => Math.floor(Date.now() / 1000));
  useEffect(() => {
    if (!active) return;
    let timer: number;
    const sync = () => {
      window.clearTimeout(timer);
      const now = Date.now();
      setSecond(Math.floor(now / 1000));
      timer = window.setTimeout(sync, 1000 - (now % 1000));
    };
    sync();
    document.addEventListener('visibilitychange', sync);
    window.addEventListener('focus', sync);
    return () => {
      document.removeEventListener('visibilitychange', sync);
      window.removeEventListener('focus', sync);
      window.clearTimeout(timer);
    };
  }, [active]);
  return second;
}

export function useMfaCountdown(active: boolean, secret?: string): number {
  return getMfaTimeRemaining(useMfaSecond(active), secret);
}
