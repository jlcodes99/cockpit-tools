import { create } from "zustand";
import {
  CodexInstanceModelRouting,
  InstanceDefaults,
  InstanceInitMode,
  InstanceLaunchMode,
  InstanceProfile,
} from "../types/instance";
import type { CodexAppSpeed } from "../types/codex";

export type InstanceStoreState = {
  instances: InstanceProfile[];
  defaults: InstanceDefaults | null;
  loading: boolean;
  error: string | null;
  defaultsError?: string | null;
  fetchInstances: () => Promise<void>;
  refreshInstances: (options?: { throwOnError?: boolean }) => Promise<InstanceProfile[]>;
  fetchDefaults: () => Promise<void>;
  createInstance: (payload: {
    name: string;
    userDataDir: string;
    workingDir?: string | null;
    extraArgs?: string;
    bindAccountId?: string | null;
    modelRouting?: CodexInstanceModelRouting | null;
    launchMode?: InstanceLaunchMode;
    appSpeed?: CodexAppSpeed;
    copySourceInstanceId: string;
    copyTimeoutSeconds?: number;
    initMode?: InstanceInitMode;
  }) => Promise<InstanceProfile>;
  updateInstance: (payload: {
    instanceId: string;
    name?: string;
    workingDir?: string | null;
    extraArgs?: string;
    bindAccountId?: string | null;
    modelRouting?: CodexInstanceModelRouting | null;
    followLocalAccount?: boolean;
    launchMode?: InstanceLaunchMode;
    appSpeed?: CodexAppSpeed;
    autoSyncThreads?: boolean;
    deferBindAccountApplication?: boolean;
  }) => Promise<InstanceProfile>;
  deleteInstance: (instanceId: string) => Promise<void>;
  startInstance: (instanceId: string) => Promise<InstanceProfile>;
  stopInstance: (instanceId: string) => Promise<InstanceProfile>;
  closeAllInstances: () => Promise<void>;
  openInstanceWindow: (instanceId: string) => Promise<void>;
};

type InstanceService = {
  getInstanceDefaults: () => Promise<InstanceDefaults>;
  listInstances: () => Promise<InstanceProfile[]>;
  createInstance: (payload: {
    name: string;
    userDataDir: string;
    workingDir?: string | null;
    extraArgs?: string;
    bindAccountId?: string | null;
    modelRouting?: CodexInstanceModelRouting | null;
    launchMode?: InstanceLaunchMode;
    appSpeed?: CodexAppSpeed;
    copySourceInstanceId: string;
    copyTimeoutSeconds?: number;
    initMode?: InstanceInitMode;
  }) => Promise<InstanceProfile>;
  updateInstance: (payload: {
    instanceId: string;
    name?: string;
    workingDir?: string | null;
    extraArgs?: string;
    bindAccountId?: string | null;
    modelRouting?: CodexInstanceModelRouting | null;
    followLocalAccount?: boolean;
    launchMode?: InstanceLaunchMode;
    appSpeed?: CodexAppSpeed;
    autoSyncThreads?: boolean;
    deferBindAccountApplication?: boolean;
  }) => Promise<InstanceProfile>;
  deleteInstance: (instanceId: string) => Promise<void>;
  startInstance: (instanceId: string) => Promise<InstanceProfile>;
  stopInstance: (instanceId: string) => Promise<InstanceProfile>;
  closeAllInstances: () => Promise<void>;
  openInstanceWindow: (instanceId: string) => Promise<void>;
};

export function createInstanceStore(
  service: InstanceService,
  cacheKey: string,
) {
  const loadCachedInstances = () => {
    try {
      const raw = localStorage.getItem(cacheKey);
      if (!raw) return { instances: [], loaded: false };
      const parsed = JSON.parse(raw);
      return Array.isArray(parsed)
        ? { instances: parsed as InstanceProfile[], loaded: true }
        : { instances: [], loaded: false };
    } catch {
      return { instances: [], loaded: false };
    }
  };

  const persistInstancesCache = (instances: InstanceProfile[]) => {
    try {
      localStorage.setItem(cacheKey, JSON.stringify(instances));
    } catch {
      // ignore cache write failures
    }
  };

  const cachedInstances = loadCachedInstances();
  let hasLoadedInstances = cachedInstances.loaded;
  let listRequest = 0;
  let latestList: Promise<InstanceProfile[]>;

  return create<InstanceStoreState>((set, get) => ({
    instances: cachedInstances.instances,
    defaults: null,
    loading: false,
    error: null,

    fetchInstances: async () => {
      if (!hasLoadedInstances && get().instances.length === 0) set({ loading: true });
      await get().refreshInstances();
    },

    refreshInstances: async (options) => {
      const request = ++listRequest;
      const before = get().instances;
      const read = async (): Promise<InstanceProfile[]> => {
        let instances: InstanceProfile[];
        try {
          instances = await service.listInstances();
        } catch (error) {
          if (request !== listRequest) return latestList;
          set({ error: String(error), loading: false });
          throw error;
        }
        if (request !== listRequest) return latestList;
        // Deferred bindings and launch previews patch individual rows without
        // a second list read. Keep those edits, but still load the other rows.
        const current = get().instances;
        if (current !== before) {
          const previous = new Map(before.map(row => [row.id, row]));
          const edits = new Map(current.filter(row => previous.get(row.id) !== row)
            .map(row => [row.id, row]));
          instances = instances.map(row => {
            const edited = edits.get(row.id);
            edits.delete(row.id);
            return edited ?? row;
          });
          instances.push(...edits.values());
        }
        hasLoadedInstances = true;
        set({ instances, loading: false, error: null });
        persistInstancesCache(instances);
        return instances;
      };
      // The list can be polled while an action is choosing a target. Both callers
      // must agree on the latest result, even when one only wants cached data.
      latestList = read();
      try {
        return await latestList;
      } catch (error) {
        if (options?.throwOnError) throw error;
        return get().instances;
      }
    },

    fetchDefaults: async () => {
      try {
        const defaults = await service.getInstanceDefaults();
        set({ defaults, defaultsError: null });
      } catch (e) {
        set({ defaultsError: String(e) });
      }
    },

    createInstance: async (payload) => {
      const instance = await service.createInstance(payload);
      await get().fetchInstances();
      return instance;
    },

    updateInstance: async (payload) => {
      const instance = await service.updateInstance(payload);
      if (payload.deferBindAccountApplication) {
        set((state) => ({
          instances: state.instances.some((item) => item.id === instance.id)
            ? state.instances.map((item) =>
                item.id === instance.id ? instance : item,
              )
            : [...state.instances, instance],
        }));
        persistInstancesCache(get().instances);
      } else {
        await get().fetchInstances();
      }
      return instance;
    },

    deleteInstance: async (instanceId) => {
      await service.deleteInstance(instanceId);
      await get().fetchInstances();
    },

    startInstance: async (instanceId) => {
      const flowStartedAt = performance.now();
      console.info("[Instance Start][Store] startInstance started", {
        instanceId,
      });
      const instance = await service.startInstance(instanceId);
      console.info("[Instance Start][Store] service.startInstance finished", {
        instanceId,
        elapsedMs: Math.round(performance.now() - flowStartedAt),
      });
      await get().fetchInstances();
      console.info(
        "[Instance Start][Store] fetchInstances after start finished",
        {
          instanceId,
          elapsedMs: Math.round(performance.now() - flowStartedAt),
        },
      );
      return instance;
    },

    stopInstance: async (instanceId) => {
      const instance = await service.stopInstance(instanceId);
      await get().fetchInstances();
      return instance;
    },

    closeAllInstances: async () => {
      await service.closeAllInstances();
      await get().fetchInstances();
    },

    openInstanceWindow: async (instanceId) => {
      await service.openInstanceWindow(instanceId);
    },
  }));
}
