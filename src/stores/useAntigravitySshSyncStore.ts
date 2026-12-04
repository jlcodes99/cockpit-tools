import { create } from 'zustand';
import {
  getAntigravitySshSyncConfig,
  saveAntigravitySshSyncConfig,
  type AntigravitySshSelection,
  type AntigravitySshSyncConfig,
} from '../services/antigravitySshService';

interface AntigravitySshSyncState {
  config: AntigravitySshSyncConfig | null;
  loading: boolean;
  loadFailed: boolean;
  saving: boolean;
  load: (refresh?: boolean) => Promise<void>;
  save: (revision: string, enabled: boolean, targets?: AntigravitySshSelection[]) => Promise<void>;
}

export const useAntigravitySshSyncStore = create<AntigravitySshSyncState>((set, get) => ({
  config: null,
  loading: false,
  loadFailed: false,
  saving: false,
  load: async (refresh = false) => {
    const { config, loading, saving } = get();
    if (loading || saving || (config && !refresh)) return;
    set({ loading: true, loadFailed: false });
    try {
      set({ config: await getAntigravitySshSyncConfig() });
    } catch {
      set({ loadFailed: true });
    } finally {
      set({ loading: false });
    }
  },
  save: async (revision, enabled, targets) => {
    if (get().saving || get().loading) throw new Error('ANTIGRAVITY_SSH_CONFIG_BUSY');
    set({ saving: true });
    try {
      set({ config: await saveAntigravitySshSyncConfig(revision, enabled, targets), loadFailed: false });
    } finally {
      set({ saving: false });
    }
  },
}));
