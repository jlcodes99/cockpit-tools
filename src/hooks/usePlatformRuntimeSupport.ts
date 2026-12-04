import { useMemo } from 'react';
import { isPlatformRuntimeSupported, type PlatformRuntimeSupport } from '../utils/platformRuntimeSupport';

export type { PlatformRuntimeSupport } from '../utils/platformRuntimeSupport';

export function usePlatformRuntimeSupport(mode: PlatformRuntimeSupport): boolean {
  return useMemo(() => isPlatformRuntimeSupported(mode), [mode]);
}
