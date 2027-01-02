import { useCallback, useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import type { UpdateRuntimeInfo } from '../types/updater';
import { sanitizeUpdaterErrorMessage } from '../utils/updaterRetry';

// Tauri gives platforms[target] priority over the top-level URL. Never use a
// mismatched package with installer arguments intended for a different format.
function matchesInstaller(target: string, manifest: Record<string, unknown>): boolean {
  const platforms = manifest.platforms as Record<string, { url?: unknown }> | undefined;
  const url = platforms ? platforms[target]?.url : manifest.url;
  if (typeof url !== 'string') return false;
  try {
    const path = new URL(url).pathname.toLowerCase();
    return (target.endsWith('-nsis') && path.endsWith('.exe'))
      || (target.endsWith('-msi') && path.endsWith('.msi'));
  } catch {
    return false;
  }
}

export function useUpdaterRuntime(writeUpdateLog: (level: 'warn', message: string) => void) {
  const [updateRuntimeInfo, setUpdateRuntimeInfo] = useState<UpdateRuntimeInfo | null>(null);
  const [updateRuntimeInfoLoaded, setUpdateRuntimeInfoLoaded] = useState(false);
  const updateRuntimeInfoRef = useRef<UpdateRuntimeInfo | null>(null);
  const updateRuntimeInfoPromiseRef = useRef<Promise<UpdateRuntimeInfo | null> | null>(null);

  const loadUpdateRuntimeInfo = useCallback(async (): Promise<UpdateRuntimeInfo | null> => {
    if (updateRuntimeInfoRef.current) {
      return updateRuntimeInfoRef.current;
    }
    if (!updateRuntimeInfoPromiseRef.current) {
      updateRuntimeInfoPromiseRef.current = invoke<UpdateRuntimeInfo>('get_update_runtime_info')
        .then((info) => {
          updateRuntimeInfoRef.current = info;
          setUpdateRuntimeInfo(info);
          return info;
        })
        .catch((error) => {
          console.error('[App] Failed to load update runtime info:', error);
          writeUpdateLog('warn', `加载更新运行时信息失败: error=${sanitizeUpdaterErrorMessage(error)}`);
          return null;
        })
        .finally(() => {
          updateRuntimeInfoPromiseRef.current = null;
          setUpdateRuntimeInfoLoaded(true);
        });
    }
    return updateRuntimeInfoPromiseRef.current;
  }, [writeUpdateLog]);

  useEffect(() => {
    void loadUpdateRuntimeInfo();
  }, [loadUpdateRuntimeInfo]);

  // A staged download may outlive the installation that was detected at startup.
  const recheckWindowsInstall = useCallback(async (manifest: Record<string, unknown>) => {
    const target = updateRuntimeInfoRef.current?.updater_target;
    let verified: UpdateRuntimeInfo | null = null;
    try {
      const info = await invoke<UpdateRuntimeInfo>('get_update_runtime_info');
      const manualOnly = info.windows_portable || info.windows_update_path_safe === false;
      const sameInstaller = info.windows_update_path_safe === true && target
        && info.updater_target === target && matchesInstaller(target, manifest);
      if (info.platform === 'windows' && (manualOnly || sameInstaller)) {
        verified = info;
      }
    } catch (error) {
      writeUpdateLog('warn', `更新安装路径复核失败: error=${sanitizeUpdaterErrorMessage(error)}`);
    }
    updateRuntimeInfoRef.current = verified;
    setUpdateRuntimeInfo(verified);
    return verified;
  }, [writeUpdateLog]);

  const runUpdaterCheck = useCallback(async (override?: UpdateRuntimeInfo | null) => {
    const info = override === undefined ? await loadUpdateRuntimeInfo() : override;
    const { check } = await import('@tauri-apps/plugin-updater');
    const target = info?.updater_target?.trim();
    return target ? check({ target }) : check();
  }, [loadUpdateRuntimeInfo]);

  return {
    updateRuntimeInfo, updateRuntimeInfoLoaded, updateRuntimeInfoRef,
    loadUpdateRuntimeInfo, runUpdaterCheck, recheckWindowsInstall,
  };
}
