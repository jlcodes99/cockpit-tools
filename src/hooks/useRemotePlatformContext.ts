import { useCallback, useMemo } from 'react';
import {
  LOCAL_ENVIRONMENT_ID,
  type RemoteBindingFilterMode,
  useRemoteEnvironmentStore,
} from '../stores/useRemoteEnvironmentStore';
import type { RemoteAgentKind, RemoteAgentState, RemoteEnvironment } from '../types/remoteEnvironment';

export interface EnvironmentUsageBadge {
  envId: string;
  label: string;
  isLocal: boolean;
  isCurrentEnv: boolean;
}

export interface RemotePlatformContext {
  isRemote: boolean;
  activeEnvironmentId: string;
  activeEnvironment: RemoteEnvironment | null;
  remoteState: RemoteAgentState | null;
  remoteActiveAccountId: string | null;
  probing: boolean;
  switching: boolean;
  importing: boolean;
  bindingFilter: RemoteBindingFilterMode;
  setBindingFilter: (mode: RemoteBindingFilterMode) => void;
  boundAccountIds: Set<string>;
  isAccountBoundToActiveEnv: (accountId: string) => boolean;
  toggleAccountBinding: (accountId: string) => Promise<void>;
  getUsageBadges: (accountId: string) => EnvironmentUsageBadge[];
  switchRemoteAccount: (accountId: string) => Promise<void>;
  probeRemote: () => Promise<void>;
  importRemoteAccount: () => Promise<string | null>;
}

function buildUsageMap(
  agent: RemoteAgentKind,
  environments: RemoteEnvironment[],
  localActiveAccountId: string | null | undefined,
  activeEnvironmentId: string | null,
  isRemote: boolean,
): Map<string, EnvironmentUsageBadge[]> {
  const map = new Map<string, EnvironmentUsageBadge[]>();
  const pushBadge = (accountId: string, badge: EnvironmentUsageBadge) => {
    const list = map.get(accountId);
    if (list) {
      list.push(badge);
    } else {
      map.set(accountId, [badge]);
    }
  };

  if (localActiveAccountId) {
    pushBadge(localActiveAccountId, {
      envId: LOCAL_ENVIRONMENT_ID,
      label: 'Local',
      isLocal: true,
      isCurrentEnv: !isRemote,
    });
  }

  for (const env of environments) {
    const activeId = env.agent_states?.[agent]?.active_account_id;
    if (activeId) {
      pushBadge(activeId, {
        envId: env.id,
        label: env.name,
        isLocal: false,
        isCurrentEnv: activeEnvironmentId === env.id,
      });
    }
  }
  return map;
}

function buildNonReactRemotePlatformContext(
  agent: RemoteAgentKind,
  localActiveAccountId: string | null | undefined,
): RemotePlatformContext {
  const state = useRemoteEnvironmentStore.getState();
  const activeEnvironment =
    state.activeEnvironmentId === LOCAL_ENVIRONMENT_ID
      ? null
      : state.environments.find((env) => env.id === state.activeEnvironmentId) ?? null;
  const isRemote = activeEnvironment !== null;
  const remoteState = activeEnvironment?.agent_states?.[agent] ?? null;
  const remoteActiveAccountId = remoteState?.active_account_id ?? null;
  const opKey = activeEnvironment ? `${activeEnvironment.id}:${agent}` : '';
  const boundAccountIds = new Set(activeEnvironment?.bound_accounts?.[agent] ?? []);
  const usageMap = buildUsageMap(
    agent,
    state.environments,
    localActiveAccountId,
    activeEnvironment?.id ?? null,
    isRemote,
  );

  return {
    isRemote,
    activeEnvironmentId: state.activeEnvironmentId,
    activeEnvironment,
    remoteState,
    remoteActiveAccountId,
    probing: Boolean(opKey && state.probingKeys[opKey]),
    switching: Boolean(opKey && state.switchingKeys[opKey]),
    importing: Boolean(opKey && state.importingKeys[opKey]),
    bindingFilter: state.bindingFilterByAgent[agent],
    setBindingFilter: (mode) => state.setBindingFilter(agent, mode),
    boundAccountIds,
    isAccountBoundToActiveEnv: (accountId) => boundAccountIds.has(accountId),
    toggleAccountBinding: async (accountId) => {
      if (!activeEnvironment) return;
      await state.setAccountBinding(
        activeEnvironment.id,
        agent,
        accountId,
        !boundAccountIds.has(accountId),
      );
    },
    getUsageBadges: (accountId) => usageMap.get(accountId) ?? [],
    switchRemoteAccount: async (accountId) => {
      if (!activeEnvironment) return;
      await state.switchAgentAccount(activeEnvironment.id, agent, accountId);
    },
    probeRemote: async () => {
      if (!activeEnvironment) return;
      await state.probeAgent(activeEnvironment.id, agent);
    },
    importRemoteAccount: async () => {
      if (!activeEnvironment) return null;
      const res = await state.importRemoteAccount(activeEnvironment.id, agent);
      return res.account_id;
    },
  };
}

export function useRemotePlatformContext(
  agent: RemoteAgentKind,
  localActiveAccountId: string | null | undefined,
): RemotePlatformContext {
  let activeEnvironmentId: string;
  try {
    // eslint-disable-next-line react-hooks/rules-of-hooks
    activeEnvironmentId = useRemoteEnvironmentStore((s) => s.activeEnvironmentId);
  } catch {
    // Lightweight VM hook harnesses evaluate page controllers without a real React dispatcher.
    return buildNonReactRemotePlatformContext(agent, localActiveAccountId);
  }

  const environments = useRemoteEnvironmentStore((s) => s.environments);
  const probingKeys = useRemoteEnvironmentStore((s) => s.probingKeys);
  const switchingKeys = useRemoteEnvironmentStore((s) => s.switchingKeys);
  const importingKeys = useRemoteEnvironmentStore((s) => s.importingKeys);
  const bindingFilter = useRemoteEnvironmentStore((s) => s.bindingFilterByAgent[agent]);
  const setBindingFilterStore = useRemoteEnvironmentStore((s) => s.setBindingFilter);
  const switchAgentAccount = useRemoteEnvironmentStore((s) => s.switchAgentAccount);
  const probeAgent = useRemoteEnvironmentStore((s) => s.probeAgent);
  const importRemoteAgentAccount = useRemoteEnvironmentStore((s) => s.importRemoteAccount);
  const setAccountBinding = useRemoteEnvironmentStore((s) => s.setAccountBinding);

  const activeEnvironment = useMemo(
    () =>
      activeEnvironmentId === LOCAL_ENVIRONMENT_ID
        ? null
        : environments.find((env) => env.id === activeEnvironmentId) ?? null,
    [activeEnvironmentId, environments],
  );

  const isRemote = activeEnvironment !== null;
  const remoteState = activeEnvironment?.agent_states?.[agent] ?? null;
  const remoteActiveAccountId = remoteState?.active_account_id ?? null;

  const opKey = activeEnvironment ? `${activeEnvironment.id}:${agent}` : '';
  const probing = Boolean(opKey && probingKeys[opKey]);
  const switching = Boolean(opKey && switchingKeys[opKey]);
  const importing = Boolean(opKey && importingKeys[opKey]);

  const boundAccountIds = useMemo(() => {
    const ids = activeEnvironment?.bound_accounts?.[agent] ?? [];
    return new Set(ids);
  }, [activeEnvironment, agent]);

  const usageMap = useMemo(
    () =>
      buildUsageMap(
        agent,
        environments,
        localActiveAccountId,
        activeEnvironment?.id ?? null,
        isRemote,
      ),
    [agent, activeEnvironment?.id, environments, isRemote, localActiveAccountId],
  );

  const getUsageBadges = useCallback(
    (accountId: string) => usageMap.get(accountId) ?? [],
    [usageMap],
  );

  const isAccountBoundToActiveEnv = useCallback(
    (accountId: string) => boundAccountIds.has(accountId),
    [boundAccountIds],
  );

  const setBindingFilter = useCallback(
    (mode: RemoteBindingFilterMode) => setBindingFilterStore(agent, mode),
    [agent, setBindingFilterStore],
  );

  const toggleAccountBinding = useCallback(
    async (accountId: string) => {
      if (!activeEnvironment) return;
      await setAccountBinding(
        activeEnvironment.id,
        agent,
        accountId,
        !boundAccountIds.has(accountId),
      );
    },
    [activeEnvironment, agent, boundAccountIds, setAccountBinding],
  );

  const switchRemoteAccount = useCallback(
    async (accountId: string) => {
      if (!activeEnvironment) return;
      await switchAgentAccount(activeEnvironment.id, agent, accountId);
    },
    [activeEnvironment, agent, switchAgentAccount],
  );

  const probeRemote = useCallback(async () => {
    if (!activeEnvironment) return;
    await probeAgent(activeEnvironment.id, agent);
  }, [activeEnvironment, agent, probeAgent]);

  const importRemoteAccount = useCallback(async () => {
    if (!activeEnvironment) return null;
    const res = await importRemoteAgentAccount(activeEnvironment.id, agent);
    return res.account_id;
  }, [activeEnvironment, agent, importRemoteAgentAccount]);

  return {
    isRemote,
    activeEnvironmentId,
    activeEnvironment,
    remoteState,
    remoteActiveAccountId,
    probing,
    switching,
    importing,
    bindingFilter,
    setBindingFilter,
    boundAccountIds,
    isAccountBoundToActiveEnv,
    toggleAccountBinding,
    getUsageBadges,
    switchRemoteAccount,
    probeRemote,
    importRemoteAccount,
  };
}
