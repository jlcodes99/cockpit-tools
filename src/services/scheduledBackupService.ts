import { invoke } from '@tauri-apps/api/core';
import type { TFunction } from 'i18next';
import { type DataTransferSelection, exportDataTransferBundle } from './dataTransferService';
import { ALL_PLATFORM_IDS, PlatformId } from '../types/platform';
import type { CodexAccount } from '../types/codex';
import { getWebdavSyncSettings, uploadAutoBackupToWebdav } from './webdavSyncService';

export type AutoBackupMode = 'full' | 'accounts' | 'config';
export type AutoBackupTrigger = 'auto' | 'manual';

export const AUTO_BACKUP_STATE_CHANGED_EVENT = 'auto-backup-state-changed';
export const BACKUP_DIRECTORY_MIGRATION_PROGRESS_EVENT = 'backup-directory-migration-progress';

const AUTO_BACKUP_INTERVAL_MS = 24 * 60 * 60 * 1000;
const BACKUP_LOAD_TIMEOUT_MS = 15_000;
const pendingBackupReads = new Map<string, Promise<unknown>>();

export interface AutoBackupSettings {
  enabled: boolean;
  include_accounts: boolean;
  include_config: boolean;
  retention_days: number;
  last_backup_at: string | null;
  directory_path: string;
}

export interface BackupUsageEntry {
  source: string;
  file_count: number;
  size_bytes: number;
  path: string;
}

export interface BackupUsageSummary {
  repair_reclaimable_bytes: number;
  total_file_count: number;
  total_size_bytes: number;
  entries: BackupUsageEntry[];
}

export interface BackupDirectoryChangeResult {
  old_directory: string;
  new_directory: string;
  migrated: boolean;
  migrated_file_count: number;
  migrated_size_bytes: number;
  removed_file_count: number;
  removed_size_bytes: number;
  remaining_paths: string[];
}

export interface BackupMigrationSourceSummary {
  source: string;
  file_count: number;
  size_bytes: number;
}

export interface BackupDirectoryMigrationPreview {
  old_directory: string;
  new_directory: string;
  file_count: number;
  size_bytes: number;
  sources: BackupMigrationSourceSummary[];
  source_error: string | null;
}

export type BackupDirectoryMigrationPhase =
  | 'scanning'
  | 'copying'
  | 'verifying'
  | 'switching'
  | 'cleaning'
  | 'completed'
  | 'cancelled';

export interface BackupDirectoryMigrationProgress {
  migration_id: string;
  phase: BackupDirectoryMigrationPhase;
  total_file_count: number;
  processed_file_count: number;
  total_size_bytes: number;
  processed_size_bytes: number;
  current_source: string | null;
  current_path: string | null;
  cancellable: boolean;
}

export interface BackupCleanupResult {
  deleted_file_count: number;
  deleted_directory_count: number;
  deleted_size_bytes: number;
  sources: string[];
}

export interface AutoBackupFileEntry {
  file_name: string;
  path: string;
  file_kind: 'json' | 'zip';
  size_bytes: number;
  modified_at_ms: number | null;
  archive_file_name?: string | null;
  archive_path?: string | null;
  archive_size_bytes?: number | null;
  platforms: AutoBackupPlatformEntry[];
}

export interface AutoBackupPlatformEntry {
  platform: PlatformId;
  account_count: number;
}

export interface ManagedBackupResult {
  file_name: string;
  path: string;
  executed_at: string;
  deleted_files: string[];
  cleanup_error?: string;
  last_run_error?: string;
  selection: DataTransferSelection;
  trigger: AutoBackupTrigger;
}

export function backupMaintenanceWarning(t: TFunction, backup: ManagedBackupResult): string {
  return [
    backup.cleanup_error && t('settings.transfer.backup.feedback.cleanupFailed', { error: backup.cleanup_error }),
    backup.last_run_error && t('settings.transfer.backup.feedback.timeSaveFailed', { error: backup.last_run_error }),
  ].filter(Boolean).join(' · ');
}

function dispatchAutoBackupStateChanged() {
  pendingBackupReads.clear();
  if (typeof window === 'undefined') return;
  window.dispatchEvent(new Event(AUTO_BACKUP_STATE_CHANGED_EVENT));
}

function hasSelection(selection: DataTransferSelection): boolean {
  return selection.includeAccounts || selection.includeConfig;
}

function formatTimestampForFileName(date: Date): string {
  const pad = (value: number) => String(value).padStart(2, '0');
  return [
    date.getFullYear(),
    pad(date.getMonth() + 1),
    pad(date.getDate()),
  ].join('-') + `_${pad(date.getHours())}-${pad(date.getMinutes())}-${pad(date.getSeconds())}`;
}

export function autoBackupModeToSelection(mode: AutoBackupMode): DataTransferSelection {
  if (mode === 'accounts') {
    return { includeAccounts: true, includeConfig: false };
  }
  if (mode === 'config') {
    return { includeAccounts: false, includeConfig: true };
  }
  return { includeAccounts: true, includeConfig: true };
}

export function selectionToAutoBackupMode(selection: DataTransferSelection): AutoBackupMode {
  if (selection.includeAccounts && selection.includeConfig) {
    return 'full';
  }
  if (selection.includeAccounts) {
    return 'accounts';
  }
  return 'config';
}

export function getSelectionFromAutoBackupSettings(
  settings: Pick<AutoBackupSettings, 'include_accounts' | 'include_config'>,
): DataTransferSelection {
  if (settings.include_accounts && settings.include_config) {
    return autoBackupModeToSelection('full');
  }
  if (settings.include_accounts) {
    return autoBackupModeToSelection('accounts');
  }
  if (settings.include_config) {
    return autoBackupModeToSelection('config');
  }
  return autoBackupModeToSelection('full');
}

function buildManagedBackupFileName(
  selection: DataTransferSelection,
  trigger: AutoBackupTrigger,
  date: Date,
  savedMfaPending: boolean,
  refreshId?: string,
): string {
  const mode = selectionToAutoBackupMode(selection);
  const refresh = refreshId ? `_token-refresh-${refreshId}` : '';
  return `cockpit_${trigger}_backup_${mode}_${formatTimestampForFileName(date)}${refresh}${savedMfaPending ? '_mfa-pending' : ''}.json`;
}

function normalizeDate(value: string | null | undefined): Date | null {
  if (!value) return null;
  const parsed = new Date(value);
  return Number.isFinite(parsed.getTime()) ? parsed : null;
}

async function updateAutoBackupLastRunInternal(lastBackupAt: string | null): Promise<AutoBackupSettings> {
  return invoke<AutoBackupSettings>('update_auto_backup_last_run', {
    lastBackupAt,
  });
}

async function cleanupAutoBackupFilesInternal(retentionDays: number): Promise<string[]> {
  return invoke<string[]>('cleanup_auto_backup_files', {
    retentionDays,
  });
}

export async function getAutoBackupSettings(): Promise<AutoBackupSettings> {
  return invoke<AutoBackupSettings>('get_auto_backup_settings');
}

export async function getBackupUsage(): Promise<BackupUsageSummary> {
  return invoke<BackupUsageSummary>('get_backup_usage');
}

export async function previewBackupDirectoryChange(
  directory: string,
): Promise<BackupDirectoryMigrationPreview> {
  return invoke<BackupDirectoryMigrationPreview>('preview_backup_directory_change', {
    directory,
  });
}

export async function changeBackupDirectory(
  directory: string,
  migrateExisting: boolean,
  migrationId: string,
): Promise<BackupDirectoryChangeResult> {
  const result = await invoke<BackupDirectoryChangeResult>('change_backup_directory', {
    directory,
    migrateExisting,
    migrationId,
  });
  dispatchAutoBackupStateChanged();
  return result;
}

export async function cancelBackupDirectoryChange(migrationId: string): Promise<boolean> {
  return invoke<boolean>('cancel_backup_directory_change', { migrationId });
}

export async function cleanupBehaviorBackups(repairOnly = false): Promise<BackupCleanupResult> {
  const result = await invoke<BackupCleanupResult>('cleanup_behavior_backups', { repairOnly });
  dispatchAutoBackupStateChanged();
  return result;
}

export async function saveAutoBackupSettings(params: {
  enabled: boolean;
  selection: DataTransferSelection;
  retentionDays: number;
}): Promise<AutoBackupSettings> {
  const next = await invoke<AutoBackupSettings>('save_auto_backup_settings', {
    enabled: params.enabled,
    includeAccounts: params.selection.includeAccounts,
    includeConfig: params.selection.includeConfig,
    retentionDays: params.retentionDays,
  });
  dispatchAutoBackupStateChanged();
  return next;
}

export async function updateAutoBackupLastRun(lastBackupAt: string | null): Promise<AutoBackupSettings> {
  const next = await updateAutoBackupLastRunInternal(lastBackupAt);
  dispatchAutoBackupStateChanged();
  return next;
}

export async function listAutoBackupFiles(): Promise<AutoBackupFileEntry[]> {
  return invoke<AutoBackupFileEntry[]>('list_auto_backup_files');
}

// A failed file list or usage scan must not discard successfully loaded settings.
export async function getAutoBackupState() {
  const [settings, files, usage] = await Promise.allSettled([
    boundedBackupRead('settings', getAutoBackupSettings),
    boundedBackupRead('files', listAutoBackupFiles),
    boundedBackupRead('usage', getBackupUsage),
  ]);
  return { settings, files, usage };
}

function boundedBackupRead<T>(key: string, read: () => Promise<T>): Promise<T> {
  let pending = pendingBackupReads.get(key) as Promise<T> | undefined;
  if (!pending) {
    pending = read();
    pendingBackupReads.set(key, pending);
    const release = () => {
      if (pendingBackupReads.get(key) === pending) pendingBackupReads.delete(key);
    };
    void pending.then(release, release);
  }
  // Keep the underlying operation single-flight even after the UI times out.
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error('backup_load_timeout')), BACKUP_LOAD_TIMEOUT_MS);
    pending.then(
      (value) => { clearTimeout(timer); resolve(value); },
      (error) => { clearTimeout(timer); reject(error); },
    );
  });
}

export async function readAutoBackupFile(fileName: string): Promise<string> {
  return invoke<string>('read_auto_backup_file', {
    fileName,
  });
}

export async function copyAutoBackupFile(fileName: string, targetPath: string): Promise<string> {
  return invoke<string>('copy_auto_backup_file', {
    fileName,
    targetPath,
  });
}

export async function deleteAutoBackupFile(fileName: string): Promise<void> {
  await invoke('delete_auto_backup_file', {
    fileName,
  });
  dispatchAutoBackupStateChanged();
}

export async function cleanupAutoBackupFiles(retentionDays: number): Promise<string[]> {
  const deleted = await cleanupAutoBackupFilesInternal(retentionDays);
  if (deleted.length > 0) {
    dispatchAutoBackupStateChanged();
  }
  return deleted;
}

export async function openAutoBackupDir(): Promise<void> {
  await invoke('open_auto_backup_dir');
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function resolveBackupPlatformPayload(jsonContent: string, platform: PlatformId): unknown {
  const parsed = JSON.parse(jsonContent) as unknown;
  if (!isRecord(parsed)) {
    throw new Error('invalid_backup_json');
  }
  const accountBundle = isRecord(parsed.accounts) ? parsed.accounts : parsed;
  if (!isRecord(accountBundle.platforms)) {
    throw new Error('backup_accounts_missing');
  }
  const payload = accountBundle.platforms[platform];
  if (!isRecord(payload)) {
    throw new Error('backup_platform_missing');
  }
  return payload.exported_data ?? payload.data ?? payload.accounts ?? [];
}

export function extractAutoBackupPlatformJson(jsonContent: string, platform: PlatformId): string {
  const payload = resolveBackupPlatformPayload(jsonContent, platform);
  return JSON.stringify(payload, null, 2);
}

export function normalizeAutoBackupPlatforms(
  platforms: AutoBackupPlatformEntry[] | undefined,
): AutoBackupPlatformEntry[] {
  const countByPlatform = new Map<PlatformId, number>();
  for (const item of platforms ?? []) {
    if (!ALL_PLATFORM_IDS.includes(item.platform)) continue;
    const count = Number.isFinite(item.account_count)
      ? Math.max(0, Math.floor(item.account_count))
      : 0;
    if (count <= 0) continue;
    countByPlatform.set(item.platform, (countByPlatform.get(item.platform) ?? 0) + count);
  }
  return ALL_PLATFORM_IDS
    .filter((platform) => countByPlatform.has(platform))
    .map((platform) => ({
      platform,
      account_count: countByPlatform.get(platform) ?? 0,
    }));
}

export function isAutoBackupDue(settings: AutoBackupSettings, now = new Date()): boolean {
  if (!settings.enabled) return false;
  const selection = getSelectionFromAutoBackupSettings(settings);
  if (!hasSelection(selection)) return false;
  const lastBackupAt = normalizeDate(settings.last_backup_at);
  if (!lastBackupAt) return true;
  return now.getTime() - lastBackupAt.getTime() >= AUTO_BACKUP_INTERVAL_MS;
}

export async function createManagedBackup(params: {
  trigger: AutoBackupTrigger;
  selection: DataTransferSelection;
  retentionDays: number;
  markAsLastRun?: boolean;
  refreshedCodexAccount?: CodexAccount;
}): Promise<ManagedBackupResult> {
  if (!hasSelection(params.selection)) {
    throw new Error('transfer_selection_required');
  }

  const executedAt = new Date();
  const bundle = await exportDataTransferBundle(params.selection, 'backup');
  const fresh = params.refreshedCodexAccount;
  if (fresh) {
    const codexAccounts = bundle.accounts?.platforms.codex?.exported_data;
    const containsFreshToken = Array.isArray(codexAccounts) && codexAccounts.some((item: unknown) => {
      if (!isRecord(item) || item.id !== fresh.id || !isRecord(item.tokens)) return false;
      const refreshToken = item.tokens.refresh_token;
      return typeof refreshToken === 'string' && refreshToken.length > 0 && (
        refreshToken === fresh.tokens.refresh_token
        || (typeof item.token_generation === 'number' && item.token_generation > (fresh.token_generation ?? 0))
      );
    });
    if (!containsFreshToken) throw new Error('codex_backup_missing_refreshed_token');
  }
  const savedMfaPending = params.selection.includeConfig && bundle.config?.verification_records === undefined;
  const fileName = buildManagedBackupFileName(
    params.selection, params.trigger, executedAt, savedMfaPending, fresh ? crypto.randomUUID() : undefined,
  );
  const path = await invoke<string>('write_auto_backup_file', {
    fileName,
    content: JSON.stringify(bundle, null, 2),
  });
  // Both backup files are committed. Housekeeping cannot invalidate the copy
  // or prevent the caller from uploading it.
  const [cleanup, lastRun] = await Promise.allSettled([
    cleanupAutoBackupFilesInternal(params.retentionDays),
    params.markAsLastRun === false ? undefined : updateAutoBackupLastRunInternal(executedAt.toISOString()),
  ]);
  if (cleanup.status === 'rejected') console.warn('[Backup] Expired file cleanup failed', cleanup.reason);
  if (lastRun.status === 'rejected') console.warn('[Backup] Could not record backup time', lastRun.reason);

  dispatchAutoBackupStateChanged();

  return {
    file_name: fileName,
    path,
    executed_at: executedAt.toISOString(),
    deleted_files: cleanup.status === 'fulfilled' ? cleanup.value : [],
    cleanup_error: cleanup.status === 'rejected' ? String(cleanup.reason) : undefined,
    last_run_error: lastRun.status === 'rejected' ? String(lastRun.reason) : undefined,
    selection: params.selection,
    trigger: params.trigger,
  };
}

// Every refresh backup exports all platforms. Keep at most one running export
// and one waiting snapshot per account. A failed write still reaches its caller.
let refreshExport = Promise.resolve();
const waitingRefreshes = new Map<string, {
  account: CodexAccount;
  result: Promise<ManagedBackupResult | null>;
}>();

export function backUpRefreshedCodexAccount(account: CodexAccount): Promise<ManagedBackupResult | null> {
  const waiting = waitingRefreshes.get(account.id);
  if (waiting) {
    if ((account.token_generation ?? 0) >= (waiting.account.token_generation ?? 0)) {
      waiting.account = account;
    }
    return waiting.result;
  }
  const result = refreshExport.then(() => {
    const target = waitingRefreshes.get(account.id)!.account;
    waitingRefreshes.delete(account.id);
    return saveRefreshedAccountBackup(target);
  });
  waitingRefreshes.set(account.id, { account, result });
  refreshExport = result.then(() => undefined, () => undefined);
  return result;
}

async function saveRefreshedAccountBackup(account: CodexAccount): Promise<ManagedBackupResult | null> {
  const settings = await getAutoBackupSettings();
  if (!settings.enabled || !settings.include_accounts) return null;
  return createManagedBackup({
    trigger: 'auto',
    selection: getSelectionFromAutoBackupSettings(settings),
    retentionDays: settings.retention_days,
    markAsLastRun: false,
    refreshedCodexAccount: account,
  });
}

export async function runAutoBackupCycle(): Promise<ManagedBackupResult | null> {
  const settings = await getAutoBackupSettings();
  const selection = getSelectionFromAutoBackupSettings(settings);

  if (!settings.enabled || !hasSelection(selection) || !isAutoBackupDue(settings)) {
    return null;
  }

  const result = await createManagedBackup({
    trigger: 'auto',
    selection,
    retentionDays: settings.retention_days,
    markAsLastRun: true,
  });

  try {
    const webdavSettings = await getWebdavSyncSettings();
    if (webdavSettings.enabled && webdavSettings.username.trim() && webdavSettings.has_password) {
      await uploadAutoBackupToWebdav(result.file_name);
    }
  } catch (error) {
    console.warn('[WebDAV] Auto backup upload failed', error);
  }

  return result;
}
