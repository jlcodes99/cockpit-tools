import { create } from 'zustand';
import { invoke } from '@tauri-apps/api/core';
import type { WorkbuddyCliCredits } from '../types/codexLocalAccess';

export interface CodebuddyCliLogin {
  id: string;
  name: string;
  planType?: string | null;
  signedInAt?: number | null;
  needsLogin: boolean;
  tags?: string[];
  notes?: string;
  credits: WorkbuddyCliCredits;
}

interface LoginState {
  accounts: CodebuddyCliLogin[];
  loaded: boolean;
  loading: boolean;
  pending?: { requestId: string; accountId?: string; cancelling?: boolean };
  readError?: string;
  error?: string;
  success?: string;
  load: () => Promise<void>;
  reload: () => Promise<void>;
  updateAccountTags: (id: string, tags: string[], notes?: string) => Promise<void>;
  recycle: (ids: string[]) => Promise<void>;
  signIn: (id?: string) => Promise<void>;
  cancel: () => Promise<void>;
}

export const cliMemberId = (id: string) => 'workbuddy-oauth:' + id;

const failures: Record<string, string> = {
  CODEBUDDY_CLI_MISMATCH: 'common.shared.oauth.reauthorizationAccountMismatch',
  CODEBUDDY_CLI_PERSONAL: 'codebuddyCliLogin.personalOnly',
  CODEBUDDY_CLI_RUNTIME: 'codebuddyCliLogin.runtime',
  CODEBUDDY_CLI_INSTALL: 'codebuddyCliLogin.installFailed',
  CODEBUDDY_CLI_STORAGE: 'common.shared.oauth.accountSaveFailed',
  CODEBUDDY_CLI_TIMEOUT: 'common.shared.oauth.sessionTimeout',
  CODEBUDDY_CLI_CHANGED: 'codebuddyCliLogin.changed',
  CODEBUDDY_CLI_MISSING: 'codebuddyCliLogin.changed',
  CODEBUDDY_CLI_LIMIT: 'codebuddyCliLogin.limit',
  CODEBUDDY_CLI_BUSY: 'codex.apiService.workbuddyCli.creditBusy',
  workbuddy_standalone_cli_missing: 'codebuddyCliLogin.runtime',
  workbuddy_cli_config_invalid: 'codebuddyCliLogin.readFailed',
  workbuddy_cli_profile_missing: 'codex.apiService.workbuddyCli.profileUnavailable',
};

export function cliLoginError(reason: unknown, fallback = 'common.shared.oauth.failed') {
  const code = String(reason).replace(/^Error:\s*/, '');
  return Object.prototype.hasOwnProperty.call(failures, code) ? failures[code] : fallback;
}

let reading: Promise<void> | undefined;
export const useCodebuddyCliLoginStore = create<LoginState>((set, get) => ({
  accounts: [], loaded: false, loading: false,
  load: () => {
    if (reading) return reading;
    const current = invoke<CodebuddyCliLogin[]>('list_codebuddy_cli_logins')
      .then(accounts => {
        if (current === reading) set({ accounts, loaded: true, readError: undefined });
      })
      .catch(reason => {
        if (current === reading) set({ readError: cliLoginError(reason, 'codebuddyCliLogin.readFailed') });
      })
      .finally(() => {
        if (current === reading) {
          reading = undefined;
          set({ loading: false });
        }
      });
    reading = current;
    set({ loading: true });
    return current;
  },
  reload: async () => {
    reading = undefined;
    await get().load();
  },
  updateAccountTags: async (accountId, tags, notes) => {
    const row = get().accounts.find(item => item.id === accountId);
    if (!row) throw new Error('CODEBUDDY_CLI_MISSING');
    await invoke('update_codebuddy_cli_labels', { accountId, tags, notes: notes ?? row.notes ?? '' });
    await get().reload();
  },
  recycle: async (accountIds) => {
    await invoke('recycle_codebuddy_cli_accounts', { accountIds });
    const removed = new Set(accountIds);
    set(state => ({
      accounts: state.accounts.filter(row => !removed.has(row.id)),
      success: state.success && removed.has(state.success) ? undefined : state.success,
    }));
    await get().reload();
  },
  signIn: async (accountId) => {
    if (get().pending) return;
    const requestId = crypto.randomUUID();
    set({ pending: { requestId, accountId }, success: undefined, error: undefined });
    try {
      const id = await invoke<string>('start_codebuddy_cli_login', { requestId, accountId: accountId ?? null });
      if (get().pending?.requestId !== requestId) return;
      reading = undefined;
      set({ success: id });
      await get().load();
    } catch (reason) {
      if (String(reason) !== 'CODEBUDDY_CLI_CANCELLED') set({ error: cliLoginError(reason) });
    } finally {
      if (get().pending?.requestId === requestId) set({ pending: undefined });
    }
  },
  cancel: async () => {
    const current = get().pending;
    if (!current || current.cancelling) return;
    set({ pending: { ...current, cancelling: true } });
    try {
      await invoke('cancel_codebuddy_cli_login', { requestId: current.requestId });
    } catch (reason) {
      if (get().pending?.requestId === current.requestId) set({ pending: current, error: cliLoginError(reason) });
    }
  },
}));
