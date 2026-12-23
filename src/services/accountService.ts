import type { LocalHistoryRead } from '../hooks/useLocalHistory';
import { invoke } from '@tauri-apps/api/core';
import { Account, AccountNoteUpdate, RefreshStats } from '../types/account';
import { AntigravityRuntimeTarget, getAntigravityRuntimeTarget } from '../utils/antigravityRuntimeTarget';
import type { AntigravitySshSwitchResult } from './antigravitySshService';


export async function listAccounts(): Promise<Account[]> {
    return await invoke('list_accounts');
}

export interface PowertoolsSyncReport {
    skippedPendingSwitch: boolean;
    importedToCockpit: number;
    updatedInCockpit: number;
    exportedToPowertools: number;
    updatedInPowertools: number;
    cockpitActiveUpdated: boolean;
    powertoolsActiveUpdated: boolean;
    skippedConflicts: number;
    skippedIneligible: number;
    warnings: string[];
}

export function syncAntigravityStandaloneAcp(accountId: string): Promise<void> {
    return invoke('sync_antigravity_standalone_acp', { accountId });
}

export function syncAgyPowertoolsAccounts(): Promise<PowertoolsSyncReport> {
    return invoke('sync_agy_powertools_accounts');
}

export interface T3CodeAntigravitySyncResult {
    appliedLive: boolean;
    restartRequired: boolean;
    message: string;
}

export function syncAntigravityT3CodeAccount(accountId: string): Promise<T3CodeAntigravitySyncResult> {
    return invoke('sync_antigravity_t3code_account', { accountId });
}

export async function addAccountWithToken(refreshToken: string, refreshQuota = false): Promise<Account> {
    return await invoke('add_account', { refreshToken, refreshQuota });
}

export async function addAccount(_email: string, refreshToken: string): Promise<Account> {
    return await addAccountWithToken(refreshToken);
}

export async function createPendingOAuthAccount(
    email: string,
    update: AccountNoteUpdate,
): Promise<Account> {
    return await invoke('create_pending_oauth_account', { email, ...update });
}

export async function deleteAccount(accountId: string): Promise<void> {
    return await invoke('delete_account', { accountId });
}

export async function deleteAccounts(accountIds: string[]): Promise<void> {
    return await invoke('delete_accounts', { accountIds });
}

export async function reorderAccounts(accountIds: string[]): Promise<void> {
    return await invoke('reorder_accounts', { accountIds });
}

export async function getCurrentAccount(
    runtimeTarget?: AntigravityRuntimeTarget,
): Promise<Account | null> {
    return await invoke('get_current_account', { runtimeTarget });
}

export interface AntigravityQuotaCapsuleSyncStatus {
    enabled: boolean;
    active: boolean;
    accountId?: string | null;
}

export async function getAntigravityQuotaCapsuleSyncStatus(
    runtimeTarget?: AntigravityRuntimeTarget,
): Promise<AntigravityQuotaCapsuleSyncStatus> {
    return await invoke('get_antigravity_quota_capsule_sync_status', { runtimeTarget });
}

export async function setCurrentAccount(
    accountId: string,
    runtimeTarget?: AntigravityRuntimeTarget,
): Promise<void> {
    return await invoke('set_current_account', { accountId, runtimeTarget });
}

export async function reconcileAntigravityActiveAccount(): Promise<string | null> {
    return await invoke('reconcile_antigravity_active_account');
}

export function setAntigravityDirectQuota(accountId: string, enabled: boolean): Promise<void> {
    return invoke('set_antigravity_direct_quota', { accountId, enabled });
}

export async function fetchAccountQuota(accountId: string): Promise<Account> {
    return await invoke('fetch_account_quota', { accountId });
}

export async function refreshAllQuotas(
    trigger?: 'auto' | 'manual',
): Promise<RefreshStats> {
    return await invoke('refresh_all_quotas', { trigger, runtimeTarget: getAntigravityRuntimeTarget() });
}

export async function startOAuthLogin(
    flowId: string,
    update?: AccountNoteUpdate,
    browserId?: string | null,
    expectedEmail?: string,
): Promise<Account> {
    return await invoke('start_oauth_login', { flowId, ...(update ?? {}), browserId, expectedEmail });
}

export type AntigravityLoginMode = 'unified' | 'legacy';

export async function prepareOAuthUrl(
    flowId: string,
    accountId: string | undefined,
    mode: AntigravityLoginMode,
): Promise<string> {
    return await invoke('prepare_oauth_url', { flowId, accountId, mode });
}

export async function completeOAuthLogin(
    flowId: string,
    update?: AccountNoteUpdate,
    expectedEmail?: string,
): Promise<Account> {
    return await invoke('complete_oauth_login', { flowId, ...(update ?? {}), expectedEmail });
}

export async function submitOAuthCallbackUrl(flowId: string, callbackUrl: string): Promise<void> {
    return await invoke('submit_oauth_callback_url', { flowId, callbackUrl });
}

export async function cancelOAuthLogin(flowId: string): Promise<void> {
    return await invoke('cancel_oauth_login', { flowId });
}

export async function openDataFolder(): Promise<void> {
    return await invoke('open_data_folder');
}

export async function switchAccount(
    accountId: string,
    runtimeTarget?: AntigravityRuntimeTarget,
    launch?: boolean,
    inlinePathRecovery?: boolean,
): Promise<Account> {
    return await invoke('switch_account', { accountId, runtimeTarget, launch, inlinePathRecovery });
}

export interface AntigravitySwitchReport {
    account: Account;
    launchError: string | null;
    sshResults: AntigravitySshSwitchResult[];
    sshError: boolean;
}

export function switchAntigravityAccountFromDialog(
    accountId: string,
    runtimeTarget: AntigravityRuntimeTarget,
    launch: boolean,
): Promise<AntigravitySwitchReport> {
    return invoke('switch_antigravity_account_from_dialog', { accountId, runtimeTarget, launch });
}

export interface AntigravityCliLaunchOptions {
    workingDir?: string;
    terminal?: string;
    customCommand?: string;
}

export function switchAntigravityCli(accountId: string, launch: boolean, options?: AntigravityCliLaunchOptions): Promise<Account> {
    return invoke('switch_antigravity_cli', { accountId, launch, ...options });
}

export function launchAntigravityCli(options: AntigravityCliLaunchOptions): Promise<void> {
    return invoke('launch_antigravity_cli', { ...options });
}

export function getAntigravityCliLaunchCommand(options: AntigravityCliLaunchOptions, accountId?: string): Promise<string> {
    return invoke('antigravity_cli_launch_command', { ...options, ...(accountId ? { accountId } : {}) });
}



export interface AntigravitySwitchHistoryItem {
    id: string;
    timestamp: number;
    accountId: string;
    targetEmail: string;
    triggerType?: string;
    triggerSource?: string;
    localOk: boolean;
    seamlessOk: boolean;
    success: boolean;
    localDurationMs: number;
    seamlessDurationMs?: number | null;
    totalDurationMs: number;
    errorStage?: string | null;
    errorCode?: string | null;
    errorMessage?: string | null;
    seamlessEffectiveMode?: string | null;
    seamlessFromEmail?: string | null;
  seamlessToEmail?: string | null;
  seamlessExecutionId?: string | null;
  seamlessFinishedAt?: string | null;
  autoSwitchReason?: AntigravityAutoSwitchReason | null;
}

export interface AntigravityAutoSwitchHitGroup {
  groupId: string;
  groupName: string;
  percentage: number;
  threshold?: number | null;
}

export interface AntigravityAutoSwitchReason {
  rule: string;
  threshold: number;
  scopeMode: string;
  creditsEnabled?: boolean;
  creditsThreshold?: number | null;
  creditsTriggered?: boolean;
  currentCreditsRemaining?: number | null;
  selectedGroupIds: string[];
  selectedGroupNames: string[];
  hitGroups: AntigravityAutoSwitchHitGroup[];
  candidateCount: number;
  selectedPolicy: string;
}

export function loadAntigravitySwitchHistory(retry = false): Promise<LocalHistoryRead<AntigravitySwitchHistoryItem>> {
    return invoke('load_antigravity_switch_history', { retry });
}

export async function clearAntigravitySwitchHistory(): Promise<void> {
    return await invoke('clear_antigravity_switch_history');
}

export async function updateAccountTags(accountId: string, tags: string[]): Promise<Account> {
    return await invoke('update_account_tags', { accountId, tags });
}

export async function updateAccountNotes(accountId: string, notes: string): Promise<Account> {
    return await invoke('update_account_notes', { accountId, notes });
}

export async function updateAccountNote(
    accountId: string,
    update: AccountNoteUpdate,
): Promise<Account> {
    return await invoke('update_account_note', { accountId, ...update });
}

export async function syncFromExtension(): Promise<number> {
    return await invoke('sync_from_extension');
}

export async function importFromOldTools(): Promise<Account[]> {
    return await invoke('import_from_old_tools');
}


export async function importFromLocal(runtimeTarget: AntigravityRuntimeTarget): Promise<Account> {
    return await invoke('import_from_local', { runtimeTarget });
}

export async function importFromJson(jsonContent: string, refreshQuota = false): Promise<Account[]> {
    const { imported, failed } = await importFromJsonWithResults(jsonContent, refreshQuota);
    if (!imported.length && failed.length) throw new Error(failed[0].error);
    return imported;
}

export interface FileImportResult {
    imported: Account[];
    failed: { email: string; error: string }[];
}

export async function importFromJsonWithResults(jsonContent: string, refreshQuota: boolean): Promise<FileImportResult> {
    return await invoke('import_from_json', { jsonContent, refreshQuota });
}

export async function importFromFiles(filePaths: string[]): Promise<FileImportResult> {
    return await invoke('import_from_files', { filePaths, refreshQuota: true });
}

export async function exportAccounts(accountIds: string[]): Promise<string> {
    return await invoke('export_accounts', { accountIds });
}

export interface AccountMailPreviewFetchResult {
  status: number;
  contentType?: string | null;
  body: string;
  truncated: boolean;
}

export async function fetchAccountNoteMailUrl(
  mailUrl: string,
): Promise<AccountMailPreviewFetchResult> {
  return await invoke('fetch_account_note_mail_url', { mailUrl });
}

export async function syncCurrentFromClient(): Promise<string | null> {
    return await invoke('sync_current_from_client');
}
