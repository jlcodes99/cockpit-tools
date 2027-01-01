export type RemoteAgentKind = 'codex' | 'claude' | 'antigravity';

export const REMOTE_SUPPORTED_AGENTS: readonly RemoteAgentKind[] = [
  'codex',
  'claude',
  'antigravity',
] as const;

export type RemoteSshAuth =
  | { kind: 'agent' }
  | { kind: 'private_key_file'; path: string };

export type RemoteSshConnection =
  | {
      mode: 'ssh_config_host';
      host_alias: string;
      config_file?: string | null;
    }
  | {
      mode: 'direct';
      host: string;
      port: number;
      username: string;
      auth: RemoteSshAuth;
    };

export interface RemoteAgentPaths {
  codex_home: string;
  claude_home: string;
  antigravity_home: string;
}

export const DEFAULT_REMOTE_AGENT_PATHS: RemoteAgentPaths = {
  codex_home: '~/.codex',
  claude_home: '~/.claude',
  antigravity_home: '~/.gemini',
};

export interface RemoteAgentState {
  active_account_id?: string | null;
  observed_email?: string | null;
  observed_label?: string | null;
  observed_account_key?: string | null;
  unmanaged_detected: boolean;
  installed: boolean;
  last_probed_at?: number | null;
  last_switched_at?: number | null;
  last_error?: string | null;
  /** In-memory warning for a completed operation, never written to the SSH profile. */
  status_save_error?: string | null;
}

export interface RemoteEnvironment {
  id: string;
  name: string;
  connection: RemoteSshConnection;
  agent_paths: RemoteAgentPaths;
  agent_states: Partial<Record<RemoteAgentKind, RemoteAgentState>>;
  bound_accounts: Partial<Record<RemoteAgentKind, string[]>>;
  created_at: number;
  updated_at: number;
}

/** A saved entry keeps its id when the SSH destination or client directories change. */
export function remoteTargetKey(env: RemoteEnvironment): string {
  return JSON.stringify([env.id, env.connection, env.agent_paths]);
}

export interface RemoteEnvironmentDraft {
  id?: string;
  name: string;
  connection: RemoteSshConnection;
  agent_paths: RemoteAgentPaths;
}

export interface SshConfigHostEntry {
  alias: string;
  hostname?: string | null;
  user?: string | null;
  port?: number | null;
  identity_file?: string | null;
  proxy_jump?: string | null;
  config_file: string;
}

export interface RemoteConnectionTestResult {
  ok: boolean;
  hostname?: string | null;
  os?: string | null;
  arch?: string | null;
  message: string;
}

export interface RemoteAgentProbeResult {
  environment_id: string;
  agent: RemoteAgentKind;
  state: RemoteAgentState;
}

export interface RemoteAgentSwitchResult {
  environment_id: string;
  environment_name: string;
  agent: RemoteAgentKind;
  account_id: string;
  account_label: string;
  status_save_error?: string | null;
  state: RemoteAgentState;
  message: string;
}

export interface RemoteAgentImportResult {
  environment_id: string;
  agent: RemoteAgentKind;
  account_id: string;
  account_label: string;
  status_save_error?: string | null;
  state: RemoteAgentState;
}

export function formatRemoteConnectionLabel(connection: RemoteSshConnection): string {
  if (connection.mode === 'ssh_config_host') {
    return connection.host_alias;
  }
  const portSuffix = connection.port && connection.port !== 22 ? `:${connection.port}` : '';
  return `${connection.username}@${connection.host}${portSuffix}`;
}
