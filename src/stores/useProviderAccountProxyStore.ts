import { create } from 'zustand';
import { providerAccountProxyApi, type ProviderProxyPlatform } from '../services/platformAccountProxyApi';
import type { AntigravityProxyView } from '../services/antigravityProxyService';

type PlatformBindings = Record<string, AntigravityProxyView>;
const inFlight = new Map<ProviderProxyPlatform, Promise<void>>();

interface ProxyBindingState {
  views: Partial<Record<ProviderProxyPlatform, PlatformBindings>>;
  failed: Partial<Record<ProviderProxyPlatform, boolean>>;
  load(platform: ProviderProxyPlatform, refresh?: boolean): Promise<void>;
  accept(platform: ProviderProxyPlatform, view: AntigravityProxyView): void;
}

export const useProviderAccountProxyStore = create<ProxyBindingState>((set, get) => ({
  views: {},
  failed: {},
  load(platform, refresh = false) {
    const pending = inFlight.get(platform);
    if (pending) return pending;
    const before = get().views[platform];
    if (!refresh && (before || get().failed[platform])) return Promise.resolve();
    const request = providerAccountProxyApi(platform).list().then((records) => {
      set((state) => {
        const views = Object.fromEntries(records.map((view) => [view.accountId, view]));
        for (const [id, view] of Object.entries(state.views[platform] ?? {})) {
          if (view !== before?.[id]) views[id] = view;
        }
        return { views: { ...state.views, [platform]: views }, failed: { ...state.failed, [platform]: false } };
      });
    }).catch(() => {
      set((state) => ({ failed: { ...state.failed, [platform]: true } }));
    }).finally(() => { inFlight.delete(platform); });
    inFlight.set(platform, request);
    return request;
  },
  accept(platform, view) {
    set((state) => ({ views: {
      ...state.views,
      [platform]: { ...state.views[platform], [view.accountId]: view },
    } }));
  },
}));
