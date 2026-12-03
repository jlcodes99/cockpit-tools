import { invoke } from '@tauri-apps/api/core';

import type {
  GeminiAccountNote,
  GeminiDesktopAccount,
  GeminiDesktopClientInfo,
  GeminiDesktopStatus,
  GeminiOAuthStartResponse,
  GeminiRecycledAccount,
  GeminiSwitchResult,
  GeminiWindowsLoginStartResponse,
} from '../types/geminiDesktop';

export type { GeminiDesktopStatus } from '../types/geminiDesktop';

export interface GeminiRefreshConfig {
  gemini_desktop_auto_refresh_minutes?: number;
}

export const GEMINI_DEFAULT_REFRESH_MINUTES = -1;

type WireAccount = Omit<GeminiDesktopAccount, 'email'> & { email: string | null };

function normalizeAccount(account: WireAccount): GeminiDesktopAccount {
  return { ...account, email: account.email ?? '' };
}

function invokeAccount(command: string, args: Record<string, unknown>): Promise<GeminiDesktopAccount> {
  return invoke<WireAccount>(command, args).then(normalizeAccount);
}

function invokeAccounts(command: string, args?: Record<string, unknown>): Promise<GeminiDesktopAccount[]> {
  return invoke<WireAccount[]>(command, args).then((accounts) => accounts.map(normalizeAccount));
}

let pendingStatus: Promise<GeminiDesktopStatus> | undefined;

export function readGeminiDesktopStatus(): Promise<GeminiDesktopStatus> {
  if (!pendingStatus) {
    pendingStatus = invoke<GeminiDesktopStatus>('gemini_desktop_status').finally(() => {
      pendingStatus = undefined;
    });
  }
  return pendingStatus;
}

export function launchGeminiDesktop(): Promise<void> {
  return invoke('gemini_desktop_launch');
}

export function openGeminiDesktopAccountPicker(): Promise<void> {
  return invoke('gemini_desktop_open_account_picker');
}

export function getGeminiDesktopClientInfo(): Promise<GeminiDesktopClientInfo> {
  return invoke('gemini_desktop_client_info');
}

export function listGeminiDesktopAccounts(): Promise<GeminiDesktopAccount[]> {
  return invokeAccounts('list_gemini_desktop_accounts');
}

export function getCurrentGeminiDesktopAccountId(): Promise<string | null> {
  return invoke('get_current_gemini_desktop_account_id');
}

export function deleteGeminiDesktopAccount(accountId: string): Promise<void> {
  return invoke('delete_gemini_desktop_account', { accountId });
}

export function deleteGeminiDesktopAccounts(accountIds: string[]): Promise<void> {
  return invoke('delete_gemini_desktop_accounts', { accountIds });
}

export function updateGeminiDesktopAccountTags(accountId: string, tags: string[]): Promise<GeminiDesktopAccount> {
  return invokeAccount('update_gemini_desktop_account_tags', { accountId, tags });
}

export function getGeminiDesktopAccountNote(accountId: string): Promise<GeminiAccountNote> {
  return invoke('get_gemini_desktop_account_note', { accountId });
}

export function updateGeminiDesktopAccountNote(accountId: string, fields: GeminiAccountNote): Promise<GeminiDesktopAccount> {
  return invokeAccount('update_gemini_desktop_account_note', { accountId, fields });
}

export function startGeminiDesktopOAuth(targetAccountId?: string, loginHint?: string): Promise<GeminiOAuthStartResponse> {
  return invoke('gemini_desktop_oauth_start', { targetAccountId, loginHint });
}

export function peekGeminiDesktopOAuth(): Promise<GeminiOAuthStartResponse | null> {
  return invoke('gemini_desktop_oauth_peek');
}

export function completeGeminiDesktopOAuth(loginId: string): Promise<GeminiDesktopAccount> {
  return invokeAccount('gemini_desktop_oauth_complete', { loginId });
}

export function submitGeminiDesktopOAuthCallback(loginId: string, callbackUrlOrCode: string): Promise<void> {
  return invoke('gemini_desktop_oauth_submit_callback', { loginId, callbackUrlOrCode });
}

export function cancelGeminiDesktopOAuth(loginId?: string): Promise<void> {
  return invoke('gemini_desktop_oauth_cancel', { loginId });
}

export function startGeminiDesktopWindowsLogin(targetAccountId?: string): Promise<GeminiWindowsLoginStartResponse> {
  return invoke('gemini_desktop_windows_login_start', { targetAccountId });
}

export function completeGeminiDesktopWindowsLogin(loginId: string): Promise<GeminiDesktopAccount> {
  return invokeAccount('gemini_desktop_windows_login_complete', { loginId });
}

export function cancelGeminiDesktopWindowsLogin(loginId?: string): Promise<void> {
  return invoke('gemini_desktop_windows_login_cancel', { loginId });
}

const pendingAccountRefreshes = new Map<string, Promise<GeminiDesktopAccount>>();

export function refreshGeminiDesktopAccount(accountId: string): Promise<GeminiDesktopAccount> {
  const pending = pendingAccountRefreshes.get(accountId);
  if (pending) return pending;
  const refresh = invokeAccount('refresh_gemini_desktop_account', { accountId })
    .finally(() => pendingAccountRefreshes.delete(accountId));
  pendingAccountRefreshes.set(accountId, refresh);
  return refresh;
}

export function refreshAllGeminiDesktopAccounts(): Promise<number> {
  return invoke('refresh_all_gemini_desktop_accounts');
}

export async function switchGeminiDesktopAccount(accountId: string, launchOnSwitch: boolean): Promise<GeminiSwitchResult> {
  const result = await invoke<Omit<GeminiSwitchResult, 'account'> & { account: WireAccount }>(
    'switch_gemini_desktop_account', { accountId, launchOnSwitch },
  );
  return { ...result, account: normalizeAccount(result.account) };
}

export async function listGeminiDesktopRecycledAccounts(): Promise<GeminiRecycledAccount[]> {
  type WireRecycledAccount = Omit<GeminiRecycledAccount, 'account'> & { account: WireAccount };
  const records = await invoke<WireRecycledAccount[]>('list_gemini_desktop_recycled_accounts');
  return records.map((record) => ({ ...record, account: normalizeAccount(record.account) }));
}

export function restoreGeminiDesktopRecycledAccount(recycleId: string): Promise<GeminiDesktopAccount> {
  return invokeAccount('restore_gemini_desktop_recycled_account', { recycleId });
}

export function deleteGeminiDesktopRecycledAccounts(recycleIds: string[]): Promise<void> {
  return invoke('delete_gemini_desktop_recycled_accounts', { recycleIds });
}
