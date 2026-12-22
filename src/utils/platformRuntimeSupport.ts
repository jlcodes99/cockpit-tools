export type PlatformRuntimeSupport = 'desktop' | 'macos-only' | 'windows-only' | 'linux-only' | 'windows-or-macos';

export function isPlatformRuntimeSupported(mode: PlatformRuntimeSupport): boolean {
  if (typeof navigator === 'undefined') return false;
  const nav = navigator as Navigator & { userAgentData?: { platform?: string } };
  const platform = nav.userAgentData?.platform || navigator.platform || '';
  const ua = navigator.userAgent || '';
  const isMac = /mac/i.test(platform) || /mac/i.test(ua);
  const isWindows = /win/i.test(platform) || /windows/i.test(ua);
  const isLinux = /linux/i.test(platform) || /linux/i.test(ua);

  if (mode === 'macos-only') return isMac;
  if (mode === 'windows-only') return isWindows;
  if (mode === 'linux-only') return isLinux;
  if (mode === 'windows-or-macos') return isWindows || isMac;
  return isMac || isWindows || isLinux;
}
