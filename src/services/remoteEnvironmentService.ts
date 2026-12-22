import { invoke } from '@tauri-apps/api/core';
import type {
  RemoteAgentImportResult,
  RemoteAgentKind,
  RemoteAgentProbeResult,
  RemoteAgentSwitchResult,
  RemoteConnectionTestResult,
  RemoteEnvironment,
  RemoteEnvironmentDraft,
  SshConfigHostEntry,
} from '../types/remoteEnvironment';

export async function listRemoteEnvironments(): Promise<RemoteEnvironment[]> {
  return await invoke<RemoteEnvironment[]>('list_remote_environments');
}

export async function upsertRemoteEnvironment(
  draft: RemoteEnvironmentDraft,
): Promise<RemoteEnvironment[]> {
  return await invoke<RemoteEnvironment[]>('upsert_remote_environment', { draft });
}

export async function deleteRemoteEnvironment(envId: string): Promise<RemoteEnvironment[]> {
  return await invoke<RemoteEnvironment[]>('delete_remote_environment', { envId });
}

export async function listRemoteSshConfigHosts(
  customPath?: string,
): Promise<SshConfigHostEntry[]> {
  return await invoke<SshConfigHostEntry[]>('list_remote_ssh_config_hosts', {
    customPath: customPath?.trim() ? customPath.trim() : null,
  });
}

export async function testRemoteEnvironmentConnection(
  envId: string,
): Promise<RemoteConnectionTestResult> {
  return await invoke<RemoteConnectionTestResult>('test_remote_environment_connection', {
    envId,
  });
}

export async function probeRemoteAgent(
  envId: string,
  agent: RemoteAgentKind,
): Promise<RemoteAgentProbeResult> {
  return await invoke<RemoteAgentProbeResult>('probe_remote_agent', { envId, agent });
}

export async function switchRemoteAgentAccount(
  envId: string,
  agent: RemoteAgentKind,
  accountId: string,
): Promise<RemoteAgentSwitchResult> {
  return await invoke<RemoteAgentSwitchResult>('switch_remote_agent_account', {
    envId,
    agent,
    accountId,
  });
}

export async function importRemoteAgentAccount(
  envId: string,
  agent: RemoteAgentKind,
): Promise<RemoteAgentImportResult> {
  return await invoke<RemoteAgentImportResult>('import_remote_agent_account', {
    envId,
    agent,
  });
}

export async function setRemoteAccountBinding(
  envId: string,
  agent: RemoteAgentKind,
  accountId: string,
  bound: boolean,
): Promise<RemoteEnvironment[]> {
  return await invoke<RemoteEnvironment[]>('set_remote_account_binding', {
    envId,
    agent,
    accountId,
    bound,
  });
}
