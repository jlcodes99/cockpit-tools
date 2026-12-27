import { create } from 'zustand';
import * as remoteEnvService from '../services/remoteEnvironmentService';
import type {
  RemoteAgentImportResult,
  RemoteAgentKind,
  RemoteAgentProbeResult,
  RemoteAgentState,
  RemoteAgentSwitchResult,
  RemoteConnectionTestResult,
  RemoteEnvironment,
  RemoteEnvironmentDraft,
  SshConfigHostEntry,
} from '../types/remoteEnvironment';
import { remoteTargetKey } from '../types/remoteEnvironment';
import type { Page } from '../types/navigation';
import type { PlatformId } from '../types/platform';

export const LOCAL_ENVIRONMENT_ID = 'local';
const ACTIVE_ENV_STORAGE_KEY = 'cockpit.remote_env.active_id';

export const REMOTE_SUPPORTED_PLATFORMS: readonly PlatformId[] = [
  'codex',
  'claude_manager',
  'antigravity',
] as const;

export const REMOTE_SUPPORTED_PAGES: readonly Page[] = [
  'codex',
  'claude',
  'claude-cli',
  'overview',
  'accounts',
  'settings',
  '2fa',
] as const;

export function isPlatformSupportedInRemoteEnvironment(platformId: PlatformId): boolean {
  return REMOTE_SUPPORTED_PLATFORMS.includes(platformId);
}

export function isPageSupportedInRemoteEnvironment(page: Page): boolean {
  return REMOTE_SUPPORTED_PAGES.includes(page);
}

export function resolveRemoteAgentFromPage(page: Page): RemoteAgentKind | null {
  if (page === 'codex') return 'codex';
  if (page === 'claude' || page === 'claude-cli') return 'claude';
  if (page === 'overview' || page === 'accounts') return 'antigravity';
  return null;
}

function readStoredActiveEnvId(): string {
  try {
    const value = localStorage.getItem(ACTIVE_ENV_STORAGE_KEY)?.trim();
    return value || LOCAL_ENVIRONMENT_ID;
  } catch {
    return LOCAL_ENVIRONMENT_ID;
  }
}

function writeStoredActiveEnvId(id: string) {
  try {
    localStorage.setItem(ACTIVE_ENV_STORAGE_KEY, id);
  } catch {
    // Ignore storage quota or SSR errors.
  }
}

function patchEnvironmentAgentState(
  environments: RemoteEnvironment[],
  source: RemoteEnvironment | undefined,
  agent: RemoteAgentKind,
  state: RemoteAgentState,
  saveError?: string | null,
): RemoteEnvironment[] {
  if (!source) return environments;
  const current = environments.find(env => env.id === source.id);
  if (!current || remoteTargetKey(current) !== remoteTargetKey(source)) return environments;
  const result = saveError ? { ...state, status_save_error: saveError } : state;
  return environments.map(env => env === current
    ? { ...env, agent_states: { ...env.agent_states, [agent]: result } }
    : env);
}

export type RemoteBindingFilterMode = 'all' | 'bound';

interface RemoteEnvironmentStoreState {
  activeEnvironmentId: string;
  environments: RemoteEnvironment[];
  sshConfigHosts: SshConfigHostEntry[];
  loaded: boolean;
  loading: boolean;
  error: string | null;
  manageModalOpen: boolean;
  probingKeys: Record<string, boolean>;
  switchingKeys: Record<string, boolean>;
  importingKeys: Record<string, boolean>;
  bindingFilterByAgent: Record<RemoteAgentKind, RemoteBindingFilterMode>;

  fetchEnvironments: () => Promise<RemoteEnvironment[]>;
  fetchSshConfigHosts: (customPath?: string) => Promise<SshConfigHostEntry[]>;
  setActiveEnvironmentId: (envId: string) => void;
  setManageModalOpen: (open: boolean) => void;
  setBindingFilter: (agent: RemoteAgentKind, mode: RemoteBindingFilterMode) => void;
  upsertEnvironment: (draft: RemoteEnvironmentDraft) => Promise<RemoteEnvironment[]>;
  deleteEnvironment: (envId: string) => Promise<RemoteEnvironment[]>;
  testConnection: (envId: string) => Promise<RemoteConnectionTestResult>;
  probeAgent: (envId: string, agent: RemoteAgentKind) => Promise<RemoteAgentProbeResult>;
  switchAgentAccount: (
    envId: string,
    agent: RemoteAgentKind,
    accountId: string,
  ) => Promise<RemoteAgentSwitchResult>;
  importRemoteAccount: (
    envId: string,
    agent: RemoteAgentKind,
  ) => Promise<RemoteAgentImportResult>;
  setAccountBinding: (
    envId: string,
    agent: RemoteAgentKind,
    accountId: string,
    bound: boolean,
  ) => Promise<RemoteEnvironment[]>;
}

const opKey = (envId: string, agent: RemoteAgentKind) => `${envId}:${agent}`;

let environmentRequest = 0;
let sshHostsRequest = 0;
const probes = new Map<string, { target: string; task: Promise<RemoteAgentProbeResult> }>();

export const useRemoteEnvironmentStore = create<RemoteEnvironmentStoreState>((set, get) => ({
  activeEnvironmentId: readStoredActiveEnvId(),
  environments: [],
  sshConfigHosts: [],
  loaded: false,
  loading: false,
  error: null,
  manageModalOpen: false,
  probingKeys: {},
  switchingKeys: {},
  importingKeys: {},
  bindingFilterByAgent: {
    codex: 'all',
    claude: 'all',
    antigravity: 'all',
  },

  fetchEnvironments: async () => {
    const request = ++environmentRequest;
    const before = get().environments;
    set({ loading: true, error: null });
    try {
      const environments = await remoteEnvService.listRemoteEnvironments();
      if (request !== environmentRequest) return get().environments;
      // A save, delete, binding or agent operation already supplied newer data.
      // Discard the old list before it can reset the selected server to local.
      if (get().environments !== before) {
        set({ loading: false, loaded: true });
        return get().environments;
      }
      const currentActive = get().activeEnvironmentId;
      const validActive =
        currentActive === LOCAL_ENVIRONMENT_ID ||
        environments.some((env) => env.id === currentActive)
          ? currentActive
          : LOCAL_ENVIRONMENT_ID;
      if (validActive !== currentActive) {
        writeStoredActiveEnvId(validActive);
      }
      set({
        environments,
        activeEnvironmentId: validActive,
        loaded: true,
        loading: false,
      });
      return environments;
    } catch (err) {
      if (request === environmentRequest) {
        set({ error: get().environments === before ? String(err) : null, loading: false, loaded: true });
      }
      return get().environments;
    }
  },

  fetchSshConfigHosts: async (customPath) => {
    const request = ++sshHostsRequest;
    const hosts = await remoteEnvService.listRemoteSshConfigHosts(customPath);
    if (request !== sshHostsRequest) return get().sshConfigHosts;
    set({ sshConfigHosts: hosts });
    return hosts;
  },

  setActiveEnvironmentId: (envId) => {
    const normalized = envId.trim() || LOCAL_ENVIRONMENT_ID;
    const valid =
      normalized === LOCAL_ENVIRONMENT_ID ||
      get().environments.some((env) => env.id === normalized)
        ? normalized
        : LOCAL_ENVIRONMENT_ID;
    writeStoredActiveEnvId(valid);
    set({ activeEnvironmentId: valid });
  },

  setManageModalOpen: (open) => {
    set({ manageModalOpen: open });
  },

  setBindingFilter: (agent, mode) => {
    set((state) => ({
      bindingFilterByAgent: {
        ...state.bindingFilterByAgent,
        [agent]: mode,
      },
    }));
  },

  upsertEnvironment: async (draft) => {
    const environments = await remoteEnvService.upsertRemoteEnvironment(draft);
    set({ environments, error: null });
    return environments;
  },

  deleteEnvironment: async (envId) => {
    const environments = await remoteEnvService.deleteRemoteEnvironment(envId);
    const activeEnvironmentId =
      get().activeEnvironmentId === envId ? LOCAL_ENVIRONMENT_ID : get().activeEnvironmentId;
    if (activeEnvironmentId !== get().activeEnvironmentId) {
      writeStoredActiveEnvId(activeEnvironmentId);
    }
    set({ environments, activeEnvironmentId, error: null });
    return environments;
  },

  testConnection: async (envId) => {
    return await remoteEnvService.testRemoteEnvironmentConnection(envId);
  },

  probeAgent: (envId, agent) => {
    const key = opKey(envId, agent);
    const source = get().environments.find(env => env.id === envId);
    const target = source ? remoteTargetKey(source) : '';
    const pending = probes.get(key);
    if (pending?.target === target) return pending.task;

    const task = remoteEnvService.probeRemoteAgent(envId, agent).then(result => {
      const current = get().environments.find(env => env.id === envId);
      // A plain list reload creates new objects, even if this agent never changed.
      if (probes.get(key)?.task === task && current
        && JSON.stringify(current.agent_states[agent]) === JSON.stringify(source?.agent_states[agent])) {
        set(state => ({
          environments: patchEnvironmentAgentState(state.environments, source, agent, result.state),
        }));
      }
      return result;
    }).finally(() => {
      if (probes.get(key)?.task !== task) return;
      probes.delete(key);
      set(state => ({ probingKeys: { ...state.probingKeys, [key]: false } }));
    });
    probes.set(key, { target, task });
    set(state => ({ probingKeys: { ...state.probingKeys, [key]: true } }));
    return task;
  },

  switchAgentAccount: async (envId, agent, accountId) => {
    const key = opKey(envId, agent);
    const source = get().environments.find(env => env.id === envId);
    set((state) => ({
      switchingKeys: { ...state.switchingKeys, [key]: true },
    }));
    try {
      const result = await remoteEnvService.switchRemoteAgentAccount(envId, agent, accountId);
      set((state) => ({
        environments: patchEnvironmentAgentState(
          state.environments,
          source,
          agent,
          result.state,
          result.status_save_error,
        ),
        switchingKeys: { ...state.switchingKeys, [key]: false },
      }));
      return result;
    } catch (err) {
      set((state) => ({
        switchingKeys: { ...state.switchingKeys, [key]: false },
      }));
      throw err;
    }
  },

  importRemoteAccount: async (envId, agent) => {
    const key = opKey(envId, agent);
    const source = get().environments.find(env => env.id === envId);
    set((state) => ({
      importingKeys: { ...state.importingKeys, [key]: true },
    }));
    try {
      const result = await remoteEnvService.importRemoteAgentAccount(envId, agent);
      set((state) => ({
        environments: patchEnvironmentAgentState(
          state.environments,
          source,
          agent,
          result.state,
          result.status_save_error,
        ),
        importingKeys: { ...state.importingKeys, [key]: false },
      }));
      return result;
    } catch (err) {
      set((state) => ({
        importingKeys: { ...state.importingKeys, [key]: false },
      }));
      throw err;
    }
  },

  setAccountBinding: async (envId, agent, accountId, bound) => {
    const environments = await remoteEnvService.setRemoteAccountBinding(
      envId,
      agent,
      accountId,
      bound,
    );
    set({ environments });
    return environments;
  },
}));
