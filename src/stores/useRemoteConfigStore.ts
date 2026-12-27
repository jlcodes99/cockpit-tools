import { invoke } from '@tauri-apps/api/core';
import { applyRelayRoutes, type RelayRoutes } from '../utils/apikeyFunLinks';
import { useSponsorStore } from './useSponsorStore';
import { create } from 'zustand';
import type { PlatformId } from '../types/platform';
import type { RemoteConfigState } from '../types/remoteConfig';
import {
  forceRefreshRemoteConfigState,
  getRemoteConfigState,
} from '../services/remoteConfigService';

const DEFAULT_REFRESH_INTERVAL_MS = 60 * 60 * 1000;

const EMPTY_STATE: RemoteConfigState = {
  version: '',
  codexOAuthAppVersion: '26.820.60940',
  updatedAt: 0,
  currentOs: '',
  hiddenPlatformIds: [],
  appliedRules: [],
  refreshIntervalMs: DEFAULT_REFRESH_INTERVAL_MS,
  updatePromptMode: 'normal',
};

interface RemoteConfigStoreState {
  state: RemoteConfigState;
  hiddenPlatformIds: PlatformId[];
  loading: boolean;
  initialized: boolean;
  lastError: string | null;
  fetchState: (force?: boolean) => Promise<RemoteConfigState>;
}

export const useRemoteConfigStore = create<RemoteConfigStoreState>((set, get) => {
  let latestRead = 0;
  let active: { force: boolean; result: Promise<RemoteConfigState> } | null = null;

  const refresh = async (request: number, force: boolean) => {
    set({ loading: true });
    try {
      if (!get().initialized) {
        const cached = await invoke<RelayRoutes>('remote_config_cached_routes').catch(() => null);
        if (request !== latestRead) return get().state;
        if (cached && applyRelayRoutes(cached)) {
          set(current => ({ state: { ...current.state, relayRoutes: cached } }));
          window.dispatchEvent(new CustomEvent('sponsor-routes-updated'));
        }
      }
      const nextState = force
        ? await forceRefreshRemoteConfigState()
        : await getRemoteConfigState();
      if (request !== latestRead) return get().state;
      const changed = nextState.relayRoutes && applyRelayRoutes(nextState.relayRoutes);
      if (changed) void useSponsorStore.getState().fetchState();
      if (changed || nextState.relayMigrated) window.dispatchEvent(new CustomEvent('sponsor-routes-updated'));
      set({
        state: nextState,
        hiddenPlatformIds: nextState.hiddenPlatformIds,
        loading: false,
        initialized: true,
        lastError: null,
      });
      return nextState;
    } catch (error) {
      if (request !== latestRead) return get().state;
      console.error('加载远端配置失败:', error);
      set((current) => ({
        loading: false,
        initialized: true,
        lastError: String(error),
        hiddenPlatformIds: current.state.hiddenPlatformIds,
      }));
      return get().state;
    } finally {
      if (request === latestRead) active = null;
    }
  };

  return {
    state: EMPTY_STATE,
    hiddenPlatformIds: [],
    loading: false,
    initialized: false,
    lastError: null,
    fetchState: (force = false) => {
      // Startup and update checks share a read. A cache-only read must
      // never displace an explicit refresh or duplicate its network work.
      if (active && (active.force || !force)) return active.result;
      const result = refresh(++latestRead, force);
      active = { force, result };
      return result;
    },
  };
});
