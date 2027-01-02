import { invoke } from '@tauri-apps/api/core';

export type CodebuddyCliRegion = 'international' | 'china';

export interface CodebuddyCliAccountRef {
  region: CodebuddyCliRegion;
  accountId: string;
}

export type CodebuddyCliLaunchAccount = CodebuddyCliAccountRef | { cliLoginId: string };

export type CodebuddyCliLaunchTarget = {
  kind: 'account';
  account: CodebuddyCliLaunchAccount;
  workingDir?: string;
  rememberWorkingDir?: boolean;
} | {
  kind: 'instance';
  id: string;
  cliLoginId: string;
  workingDir?: string;
} | {
  kind: 'session';
  cliLoginId: string;
  session: Pick<CodebuddyCliSession, 'project' | 'sessionId'>;
  workingDir?: string;
};

export interface CodebuddyCliInstance {
  id: string;
  name: string;
  account: { cliLoginId: string };
  workingDir: string;
}

export interface CodebuddyCliSession {
  project: string;
  sessionId: string;
  workingDir: string;
  title: string;
  updatedAt: number;
}
export interface CodebuddyCliSessionPage {
  items: CodebuddyCliSession[];
  hasMore: boolean;
  unavailable: number;
  indexed: boolean;
}

export async function cliRead<T>(request: Promise<T>, ms = 15000): Promise<T> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  try {
    return await Promise.race([request, new Promise<never>((_, reject) => {
      timer = setTimeout(() => reject('CODEBUDDY_CLI_TIMEOUT'), ms);
    })]);
  } finally {
    clearTimeout(timer);
  }
}

async function personalInstances(command: string, params?: Record<string, unknown>) {
  const rows = await cliRead(invoke<Array<Omit<CodebuddyCliInstance, 'account'> & { account: CodebuddyCliLaunchAccount }>>(command, params));
  return rows.filter((row): row is CodebuddyCliInstance => 'cliLoginId' in row.account);
}
export const listCliInstances = () => personalInstances('codebuddy_cli_list_instances');
export const saveCliInstance = (draft: Omit<CodebuddyCliInstance, 'id'> & { id?: string }) =>
  personalInstances('codebuddy_cli_save_instance', { draft });
export const removeCliInstance = (id: string) =>
  personalInstances('codebuddy_cli_remove_instance', { id });
export const listCliSessions = (accountId: string, search: string, page: number, unavailable = false) =>
  cliRead(invoke<CodebuddyCliSessionPage>('list_codebuddy_cli_sessions', { accountId, search, page, unavailable }));
export const syncCliSessions = (accountId: string, manual: boolean) =>
  cliRead(invoke<void>('sync_codebuddy_cli_sessions', { accountId, manual }), 95000);

export interface CliUsage {
  requestTime?: string | null;
  credit?: number | null;
  model?: string | null;
}

const pendingUsage = new Map<string, Promise<CliUsage[]>>();
export function listCliUsage(accountId: string) {
  const pending = pendingUsage.get(accountId);
  if (pending) return pending;
  const request = invoke<CliUsage[]>('codebuddy_cli_recent_usage', { accountId })
    .finally(() => pendingUsage.delete(accountId));
  pendingUsage.set(accountId, request);
  return request;
}

export const launchCodebuddyCli = (target: CodebuddyCliLaunchTarget, terminal?: string, customCommand?: string) =>
  invoke<void>('codebuddy_cli_launch', { target, terminal, customCommand });

export const getCodebuddyCliLaunchCommand = (target: CodebuddyCliLaunchTarget, customCommand?: string) =>
  invoke<string>('codebuddy_cli_launch_command', { target, customCommand });

export const getCodebuddyCliWorkingDir = (account: CodebuddyCliLaunchAccount) =>
  invoke<string | null>('codebuddy_cli_working_dir', { account });

export interface CodebuddyCliTerminalFollowStatus {
  pointerPath: string | null;
  pointerPresent: boolean;
  profilePaths: string[];
  installedProfilePaths: string[];
}

export const getCodebuddyCliTerminalFollowStatus = () =>
  invoke<CodebuddyCliTerminalFollowStatus>('codebuddy_cli_terminal_follow_status');

// Opt-in only: installing writes the PowerShell profile hook block.
export const installCodebuddyCliTerminalFollow = () =>
  invoke<CodebuddyCliTerminalFollowStatus>('codebuddy_cli_terminal_follow_install');

export const uninstallCodebuddyCliTerminalFollow = () =>
  invoke<CodebuddyCliTerminalFollowStatus>('codebuddy_cli_terminal_follow_uninstall');
