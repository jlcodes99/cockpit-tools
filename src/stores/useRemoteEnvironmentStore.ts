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
  envId: string,
  agent: RemoteAgentKind,
  state: RemoteAgentState,
): RemoteEnvironment[] {
  return environments.map((env) =>
    env.id === envId
      ? {
          ...env,
          agent_states: {
            ...env.agent_states,
            [agent]: state,
          },
        }
      : env,
  );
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
    set({ loading: true, error: null });
    try {
      const environments = await remoteEnvService.listRemoteEnvironments();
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
      set({ error: String(err), loading: false, loaded: true });
      return get().environments;
    }
  },

  fetchSshConfigHosts: async (customPath) => {
    const hosts = await remoteEnvService.listRemoteSshConfigHosts(customPath);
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

  probeAgent: async (envId, agent) => {
    const key = opKey(envId, agent);
    set((state) => ({
      probingKeys: { ...state.probingKeys, [key]: true },
    }));
    try {
      const result = await remoteEnvService.probeRemoteAgent(envId, agent);
      set((state) => ({
        environments: patchEnvironmentAgentState(
          state.environments,
          envId,
          agent,
          result.state,
        ),
        probingKeys: { ...state.probingKeys, [key]: false },
      }));
      return result;
    } catch (err) {
      set((state) => ({
        probingKeys: { ...state.probingKeys, [key]: false },
      }));
      throw err;
    }
  },

  switchAgentAccount: async (envId, agent, accountId) => {
    const key = opKey(envId, agent);
    set((state) => ({
      switchingKeys: { ...state.switchingKeys, [key]: true },
    }));
    try {
      const result = await remoteEnvService.switchRemoteAgentAccount(envId, agent, accountId);
      set((state) => ({
        environments: patchEnvironmentAgentState(
          state.environments,
          envId,
          agent,
          result.state,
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
    set((state) => ({
      importingKeys: { ...state.importingKeys, [key]: true },
    }));
    try {
      const result = await remoteEnvService.importRemoteAgentAccount(envId, agent);
      set((state) => ({
        environments: patchEnvironmentAgentState(
          state.environments,
          envId,
          agent,
          result.state,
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
