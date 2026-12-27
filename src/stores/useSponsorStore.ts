import { create } from 'zustand';
import type { SponsorModuleState } from '../types/sponsor';
import {
  forceRefreshSponsorModuleState,
  getSponsorModuleState,
  syncSponsorRoutes,
} from '../services/sponsorService';

const EMPTY_STATE: SponsorModuleState = {
  sponsorModule: null,
};

interface SponsorStoreState {
  state: SponsorModuleState;
  loading: boolean;
  initialized: boolean;
  fetchState: (force?: boolean) => Promise<SponsorModuleState>;
}

let latestRead = 0;

export const useSponsorStore = create<SponsorStoreState>((set, get) => ({
  state: EMPTY_STATE,
  loading: false,
  initialized: false,

  fetchState: async (force = false) => {
    const request = ++latestRead;
    set({ loading: true });
    try {
      const nextState = force
        ? await forceRefreshSponsorModuleState()
        : await getSponsorModuleState();
      if (request !== latestRead) return get().state;
      set({ state: nextState, loading: false, initialized: true });
      if (nextState.sponsorModule) {
        void syncSponsorRoutes()
          .then((summary) => {
            if (summary.changed) {
              window.dispatchEvent(new CustomEvent('sponsor-routes-updated'));
            }
          })
          .catch((error) => {
            console.warn('同步赞助商线路失败:', error);
          });
      }
      return nextState;
    } catch (error) {
      if (request !== latestRead) return get().state;
      console.error('加载赞助商模块失败:', error);
      set({ loading: false, initialized: true });
      return get().state;
    }
  },
}));
