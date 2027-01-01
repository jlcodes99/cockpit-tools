import type {
  LinuxUpdateProgressPayload,
  UpdateAction,
  UpdateRuntimeInfo,
} from '../types/updater';

export function isInAppUpdateSupported(
  info: UpdateRuntimeInfo | null | undefined,
): boolean {
  if (info?.platform === 'windows') {
    return !info.windows_portable && info.windows_update_path_safe === true
      && Boolean(info.updater_target?.trim());
  }
  if (!info || info.platform !== 'linux') {
    return true;
  }
  return info.linux_managed_install_supported || info.linux_install_kind === 'appimage';
}

export function canInstallUpdateInAppForRuntime(
  info: UpdateRuntimeInfo | null | undefined,
  requiresInstallDetection: boolean,
): boolean {
  if (!info) {
    return !requiresInstallDetection;
  }
  return isInAppUpdateSupported(info);
}

export function linuxUpdateProgress(
  previous: UpdateAction,
  { version, phase, progress, package_path }: LinuxUpdateProgressPayload,
): UpdateAction {
  // Ignore late events after a failed or completed command and unrelated versions.
  if (previous.version !== version || !['downloading', 'authorizing', 'installing'].includes(previous.state)) {
    return previous;
  }
  const base = { version, requiresInstall: false, progress: 100 };
  switch (phase) {
    case 'completed':
      return { ...base, state: 'ready' };
    case 'installing':
      return { ...base, state: 'installing', debPackagePath: package_path };
    case 'auth_required':
      return { ...base, state: 'authorizing', debPackagePath: package_path };
    case 'downloaded':
      return { ...base, state: 'downloading' };
    default:
      return { ...base, state: 'downloading', progress: Math.max(0, Math.min(100, Math.round(progress ?? 0))) };
  }
}

// Display only. Quote the complete path as one POSIX shell argument, including
// apostrophes in XDG_DATA_HOME, and do not generate commands for invalid paths.
export function debInstallCommand(path?: string): string | undefined {
  if (!path?.startsWith('/') || !path.endsWith('.deb') || /[\x00-\x1f\x7f]/.test(path)) {
    return undefined;
  }
  return `sudo apt install '${path.replace(/'/g, "'\\''")}'`;
}
