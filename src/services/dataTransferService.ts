import { exportDurableUiSettings, hydrateDurableUiSettings, importDurableUiSettings, readDurableUiSetting, saveDurableUiSetting } from '../utils/durableUiSettings';
import { invoke } from '@tauri-apps/api/core';
import { normalizeMfaRecords } from '../utils/mfaVault';
import {
  readMfaHistoryRecordsForBackup,
  readSavedMfaRecordsForBackup,
  replaceMfaHistoryRecords,
  replaceSavedMfaRecords,
} from './mfaRecoveryService';
import { loadCodexTopLayoutPreference, normalizeCodexTopLayout, writeCodexTopLayoutPreference, type CodexTopLayoutPreference } from '../utils/codexTopLayoutPreferences';
import { readCodexCustomSortActive, readCodexCustomSortOrder, restoreCodexCustomSortOrder } from '../utils/codexAccountOverview';
import { hydrateUserMemory, mergeIdLists } from '../utils/userMemory';
import { exportPlatformLayout, restorePlatformLayout, validateImportedPlatformLayout } from '../utils/uiPreferences';
import {
  ACCOUNT_TRANSFER_SCHEMA,
  AccountTransferBundle,
  AccountTransferImportProgress,
  AccountTransferImportResult,
  buildAccountTransferBundle,
  importAllAccountsFromTransferJson,
  importAccountTransferPlatform,
} from './accountTransferService';
import { ALL_PLATFORM_IDS, isAccountPlatform, isPlatformAvailable, PlatformId } from '../types/platform';
import * as claudeService from './claudeService';
import { getGroupSettings, GroupSettings, saveGroupSettings } from './groupService';
import {
  AccountGroup,
  getAccountGroups,
  invalidateCache as invalidateAccountGroupCache,
} from './accountGroupService';
import {
  CodexAccountGroup,
  getCodexAccountGroups,
  invalidateCodexGroupCache,
} from './codexAccountGroupService';
import {
  getPlatformGroups,
  invalidatePlatformGroupCache,
} from './platformGroupService';
import {
  CodexModelProvider,
  invalidateCodexModelProviderCache,
  listCodexModelProviders,
} from './codexModelProviderService';
import {
  getCodexWakeupCliStatus,
  getCodexWakeupState,
  saveCodexWakeupState,
  updateCodexWakeupRuntimeConfig,
} from './codexWakeupService';
import { CodexWakeupModelPreset, CodexWakeupTask } from '../types/codexWakeup';
import {
  loadAntigravityWakeupState,
  WAKEUP_TASKS_UPDATED,
  type AntigravityWakeupState,
} from './antigravityWakeupStateService';
import {
  CURRENT_ACCOUNT_REFRESH_STORAGE_KEY,
  CurrentAccountRefreshMinutesMap,
  loadCurrentAccountRefreshMinutesMap,
  persistCurrentAccountRefreshMinutesMap,
} from '../utils/currentAccountRefresh';
import * as accountService from './accountService';
import * as codexService from './codexService';
import * as geminiService from './geminiDesktopService';
import * as zedService from './zedService';
import * as githubCopilotService from './githubCopilotService';
import * as windsurfService from './windsurfService';
import * as kiroService from './kiroService';
import * as cursorService from './cursorService';
import * as grokService from './grokService';
import * as codebuddyService from './codebuddyService';
import * as codebuddyCnService from './codebuddyCnService';
import * as qoderCnService from './qoderCnService';
import * as qoderService from './qoderService';
import * as zcodeService from './zcodeService';
import * as t3codeService from './t3codeService';
import * as traeService from './traeService';
import * as workbuddyService from './workbuddyService';
import * as workbuddyAiService from './workbuddyAiService';
import * as minimaxCodeService from './minimaxCodeService';
import type { InstanceLaunchMode } from '../types/instance';
import { isClaudeDesktopOAuthAccount, normalizeClaudeAuthMode, type ClaudeAccount } from '../types/claude';

const DATA_TRANSFER_SCHEMA = 'cockpit-tools.data-transfer';
const DATA_TRANSFER_VERSION = 1;

const INSTANCE_PLATFORMS = [
  'antigravity',
  'codex',
  'github-copilot',
  'windsurf',
  'kiro',
  'cursor',
  'grok',
  'codebuddy',
  'codebuddy_cn',
  'qoder',
  'zcode',
  't3code',
  'trae',
  'workbuddy',
  'minimaxcode',
] as const;

type InstancePlatform = (typeof INSTANCE_PLATFORMS)[number];
type TransferAccountRecord = Record<string, unknown> & { id: string };
type AccountLoader = () => Promise<TransferAccountRecord[]>;
type LegacyFormat = 'data_bundle' | 'account_bundle' | 'legacy_account_json';
type DataTransferWarningCode = 'accounts_section_missing' | 'config_section_missing';

async function listClaudeManagerTransferAccounts(): Promise<TransferAccountRecord[]> {
  const accounts = await claudeService.listClaudeAccounts();
  const seen = new Set<string>();
  return accounts.filter((account: ClaudeAccount) => {
    if (!account.id || seen.has(account.id)) {
      return false;
    }
    seen.add(account.id);
    return true;
  }) as unknown as TransferAccountRecord[];
}

interface RawUserConfig extends Record<string, unknown> {
  language?: string;
  auto_switch_selected_account_ids?: string[];
  codex_auto_switch_selected_account_ids?: string[];
  webdav_sync_password?: string;
  backup_directory?: string;
}

interface ExportedUserConfig extends Omit<
  RawUserConfig,
  | 'auto_switch_selected_account_ids'
  | 'codex_auto_switch_selected_account_ids'
  | 'webdav_sync_password'
  | 'backup_directory'
> {
  auto_switch_selected_account_refs: DataTransferAccountRef[];
  codex_auto_switch_selected_account_refs: DataTransferAccountRef[];
}

interface RawInstanceProfile {
  id: string;
  name: string;
  userDataDir: string;
  workingDir?: string | null;
  extraArgs: string;
  bindAccountId?: string | null;
  launchMode?: InstanceLaunchMode;
  createdAt: number;
  lastLaunchedAt?: number | null;
  lastPid?: number | null;
}

interface RawDefaultInstanceSettings {
  bindAccountId?: string | null;
  extraArgs: string;
  launchMode?: InstanceLaunchMode;
  followLocalAccount?: boolean;
  lastPid?: number | null;
}

interface RawInstanceStore {
  instances: RawInstanceProfile[];
  defaultSettings: RawDefaultInstanceSettings;
}

interface ExportedInstanceProfile {
  id: string;
  name: string;
  userDataDir: string;
  workingDir?: string | null;
  extraArgs: string;
  bindAccountRef: DataTransferAccountRef | null;
  launchMode?: InstanceLaunchMode;
  createdAt: number;
}

interface ExportedDefaultInstanceSettings {
  bindAccountRef: DataTransferAccountRef | null;
  extraArgs: string;
  launchMode?: InstanceLaunchMode;
  followLocalAccount: boolean;
}

interface ExportedInstanceStore {
  defaultSettings: ExportedDefaultInstanceSettings;
  instances: ExportedInstanceProfile[];
}

type GenericRecord = Record<string, unknown>;
type WakeupTaskRecord = GenericRecord & { enabled?: boolean; schedule?: GenericRecord };

interface ExportedAntigravityWakeupState {
  enabled: boolean;
  tasks: WakeupTaskRecord[];
}

interface ExportedCodexWakeupTask extends Omit<CodexWakeupTask, 'account_ids'> {
  account_refs: DataTransferAccountRef[];
}

interface ExportedCodexWakeupState {
  enabled: boolean;
  tasks: ExportedCodexWakeupTask[];
  model_presets: CodexWakeupModelPreset[];
  runtime: {
    codex_cli_path?: string;
    node_path?: string;
  };
}

interface ExportedAccountGroup extends Omit<AccountGroup, 'accountIds'> {
  accountRefs: DataTransferAccountRef[];
}

interface ExportedCodexAccountGroup extends Omit<CodexAccountGroup, 'accountIds'> {
  accountRefs: DataTransferAccountRef[];
}

export interface DataTransferAccountRef {
  platform: PlatformId;
  email?: string;
  userId?: string;
  accountId?: string;
  authId?: string;
  githubLogin?: string;
  githubId?: number;
  uid?: string;
  organizationId?: string;
  loginProvider?: string;
  apiBaseUrl?: string;
  apiProviderId?: string;
  apiProviderName?: string;
  domain?: string;
}

export interface DataTransferSelection {
  includeAccounts: boolean;
  includeConfig: boolean;
}

interface ExportedCodexAccountSort {
  active: boolean;
  account_refs: DataTransferAccountRef[];
}

export interface DataTransferConfigBundle {
  user_config: ExportedUserConfig;
  group_settings: GroupSettings;
  account_groups: ExportedAccountGroup[];
  codex_account_groups: ExportedCodexAccountGroup[];
  platform_account_groups?: Record<string, ExportedAccountGroup[]>;
  codex_model_providers: CodexModelProvider[];
  instance_stores: Partial<Record<InstancePlatform, ExportedInstanceStore>>;
  antigravity_wakeup: ExportedAntigravityWakeupState;
  codex_wakeup: ExportedCodexWakeupState;
  current_account_refresh_minutes: CurrentAccountRefreshMinutesMap;
  verification_records?: unknown;
  verification_history?: unknown;
  platform_layout_config?: unknown;
  codex_top_layout?: CodexTopLayoutPreference;
  ui_preferences?: Record<string, string>;
  codex_account_sort?: ExportedCodexAccountSort;
  platform_layout_custom_icons?: unknown;
  compact_group_order?: unknown;
  compact_group_colors?: unknown;
  compact_hidden_groups?: unknown;
  app_language?: string;
}

export interface DataTransferBundle {
  schema: typeof DATA_TRANSFER_SCHEMA;
  version: typeof DATA_TRANSFER_VERSION;
  exported_at: string;
  sections: {
    accounts: boolean;
    config: boolean;
  };
  accounts?: AccountTransferBundle;
  config?: DataTransferConfigBundle;
}

export interface DataTransferConfigImportResult {
  applied: boolean;
  unresolved_account_ref_count: number;
  disabled_task_count: number;
  needs_restart: boolean;
}

export interface DataTransferImportResult {
  detected_format: LegacyFormat;
  legacy_account_platform?: PlatformId | null;
  imported_account_count: number;
  account_result: AccountTransferImportResult | null;
  config_result: DataTransferConfigImportResult | null;
  warnings: DataTransferWarningCode[];
}

export interface DataTransferImportOptions extends DataTransferSelection {
  onAccountProgress?: (progress: AccountTransferImportProgress) => void;
}

interface AccountRegistry {
  byPlatform: Record<PlatformId, TransferAccountRecord[]>;
  byId: Record<PlatformId, Map<string, TransferAccountRecord>>;
}

const ACCOUNT_LOADERS: Record<PlatformId, AccountLoader | null> = {
  antigravity: async () => (await accountService.listAccounts()) as unknown as TransferAccountRecord[],
  antigravity_ide: async () =>
    (await accountService.listAccounts()) as unknown as TransferAccountRecord[],
  gemini_desktop: async () => (await geminiService.listGeminiDesktopAccounts()) as unknown as TransferAccountRecord[],
  codex: async () => (await codexService.listCodexAccounts()) as unknown as TransferAccountRecord[],
  codex_api_service: async () => [],
  claude_manager: listClaudeManagerTransferAccounts,
  zed: async () => (await zedService.listZedAccounts()) as unknown as TransferAccountRecord[],
  'github-copilot': async () =>
    (await githubCopilotService.listGitHubCopilotAccounts()) as unknown as TransferAccountRecord[],
  windsurf: async () => (await windsurfService.listWindsurfAccounts()) as unknown as TransferAccountRecord[],
  kiro: async () => (await kiroService.listKiroAccounts()) as unknown as TransferAccountRecord[],
  cursor: async () => (await cursorService.listCursorAccounts()) as unknown as TransferAccountRecord[],
  grok: async () => (await grokService.listGrokAccounts()) as unknown as TransferAccountRecord[],
  codebuddy: async () => (await codebuddyService.listCodebuddyAccounts()) as unknown as TransferAccountRecord[],
  codebuddy_cli: null, // Independent CLI homes are not part of desktop account transfers.
  codebuddy_cn: async () =>
    (await codebuddyCnService.listCodebuddyCnAccounts()) as unknown as TransferAccountRecord[],
  qoder: async () => (await qoderService.listQoderAccounts()) as unknown as TransferAccountRecord[],
  qoder_cn: async () => (await qoderCnService.listQoderAccounts()) as unknown as TransferAccountRecord[],
  zcode: async () => (await zcodeService.listZcodeAccounts()) as unknown as TransferAccountRecord[],
  t3code: async () => (await t3codeService.listT3codeAccounts()) as unknown as TransferAccountRecord[],
  orca: async () => [],
  trae: async () => (await traeService.listTraeAccounts()) as unknown as TransferAccountRecord[],
  trae_solo: async () => (await traeService.listTraeAccounts()) as unknown as TransferAccountRecord[],
  trae_cn: async () => (await traeService.listTraeAccounts()) as unknown as TransferAccountRecord[],
  trae_solo_cn: async () => (await traeService.listTraeAccounts()) as unknown as TransferAccountRecord[],
  workbuddy_ai: async () => (await workbuddyAiService.listAccounts()) as unknown as TransferAccountRecord[],
  workbuddy: async () => (await workbuddyService.listWorkbuddyAccounts()) as unknown as TransferAccountRecord[],
  minimaxcode: async () =>
    (await minimaxCodeService.listMinimaxCodeAccounts()) as unknown as TransferAccountRecord[],
};

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function normalizeString(value: unknown): string | null {
  if (typeof value !== 'string') return null;
  const trimmed = value.trim();
  return trimmed ? trimmed : null;
}

function normalizeNumber(value: unknown): number | null {
  if (typeof value === 'number' && Number.isFinite(value)) {
    return value;
  }
  if (typeof value === 'string') {
    const parsed = Number(value.trim());
    return Number.isFinite(parsed) ? parsed : null;
  }
  return null;
}

function normalizeBoolean(value: unknown): boolean | null {
  if (typeof value === 'boolean') return value;
  return null;
}

function stringEquals(left: unknown, right: unknown): boolean {
  const normalizedLeft = normalizeString(left)?.toLowerCase();
  const normalizedRight = normalizeString(right)?.toLowerCase();
  return Boolean(normalizedLeft && normalizedRight && normalizedLeft === normalizedRight);
}

function stringContains(value: unknown, keyword: string): boolean {
  const normalized = normalizeString(value)?.toLowerCase();
  return Boolean(normalized && normalized.includes(keyword.toLowerCase()));
}

function parseJsonOrThrow(jsonContent: string, errorCode: string): unknown {
  try {
    return JSON.parse(jsonContent) as unknown;
  } catch {
    throw new Error(errorCode);
  }
}

type LegacyLayoutSetting = 'agtools.platform_layout.custom_icons.v1'
  | 'compactGroupOrder' | 'compactGroupColors' | 'compactHiddenGroups';

function exportLegacyLayoutSetting(key: LegacyLayoutSetting): unknown {
  const value = readDurableUiSetting(key);
  return value === null ? undefined : JSON.parse(value);
}

function ensureSelection(selection: DataTransferSelection): void {
  if (!selection.includeAccounts && !selection.includeConfig) {
    throw new Error('transfer_selection_required');
  }
}

function firstLegacySample(value: unknown): Record<string, unknown> | null {
  if (Array.isArray(value)) {
    return value.find((item) => isRecord(item)) ?? null;
  }
  if (isRecord(value) && Array.isArray(value.accounts)) {
    return value.accounts.find((item) => isRecord(item)) ?? null;
  }
  return isRecord(value) ? value : null;
}

function isDataTransferBundle(value: unknown): value is DataTransferBundle {
  return isRecord(value) && value.schema === DATA_TRANSFER_SCHEMA;
}

function isAccountTransferBundleLike(value: unknown): boolean {
  return isRecord(value) && value.schema === ACCOUNT_TRANSFER_SCHEMA;
}

function buildAccountRegistry(
  entries: Array<readonly [PlatformId, TransferAccountRecord[]]>,
): AccountRegistry {
  const byPlatform = {} as Record<PlatformId, TransferAccountRecord[]>;
  const byId = {} as Record<PlatformId, Map<string, TransferAccountRecord>>;

  for (const platform of ALL_PLATFORM_IDS) {
    byPlatform[platform] = [];
    byId[platform] = new Map<string, TransferAccountRecord>();
  }

  for (const [platform, accounts] of entries) {
    byPlatform[platform] = accounts;
    byId[platform] = new Map(accounts.map((account) => [String(account.id), account]));
  }

  return {
    byPlatform,
    byId,
  };
}

async function loadAccountRegistry(): Promise<AccountRegistry> {
  const entries: Array<readonly [PlatformId, TransferAccountRecord[]]> = [];
  for (const platform of ALL_PLATFORM_IDS) {
    const load = ACCOUNT_LOADERS[platform];
    if (!load) continue;
    const accounts = await load();
    entries.push([platform, accounts] as const);
  }

  return buildAccountRegistry(entries);
}

function claudeIdentityKind(account: TransferAccountRecord) {
  if (isClaudeDesktopOAuthAccount(account as unknown as ClaudeAccount)) return 'desktop_oauth';
  const mode = normalizeClaudeAuthMode(normalizeString(account.auth_mode));
  return mode === 'setup_token' ? 'oauth' : mode;
}

function buildAccountRef(platform: PlatformId, account: TransferAccountRecord): DataTransferAccountRef | null {
  const ref: DataTransferAccountRef = { platform };

  switch (platform) {
    case 'antigravity':
      ref.email = normalizeString(account.email) ?? undefined;
      break;
    case 'gemini_desktop':
      ref.accountId = account.id;
      if (typeof account.gaia_id === 'string' && account.gaia_id) ref.userId = account.gaia_id;
      if (typeof account.email === 'string' && account.email) ref.email = account.email;
      if (typeof account.source_antigravity_account_id === 'string' && account.source_antigravity_account_id) {
        ref.uid = account.source_antigravity_account_id;
      }
      if (account.has_local_snapshot && typeof account.user_alias === 'string' && account.user_alias) {
        ref.authId = account.user_alias;
      }
      break;
    case 'codex':
      ref.email = normalizeString(account.email) ?? undefined;
      ref.userId = normalizeString(account.user_id) ?? undefined;
      ref.accountId = normalizeString(account.account_id) ?? undefined;
      ref.organizationId = normalizeString(account.organization_id) ?? undefined;
      ref.apiBaseUrl = normalizeString(account.api_base_url) ?? undefined;
      ref.apiProviderId = normalizeString(account.api_provider_id) ?? undefined;
      ref.apiProviderName = normalizeString(account.api_provider_name) ?? undefined;
      break;
    case 'claude_manager':
      ref.loginProvider = claudeIdentityKind(account);
      if (ref.loginProvider === 'api_key' || ref.loginProvider === 'desktop_gateway') {
        // These IDs are derived from the credential and endpoint by the store.
        ref.authId = account.id;
      }
      ref.email = normalizeString(account.email) ?? undefined;
      ref.accountId = normalizeString(account.account_uuid) ?? undefined;
      ref.organizationId = normalizeString(account.organization_uuid) ?? undefined;
      ref.apiProviderId = normalizeString(account.api_provider_id) ?? undefined;
      ref.apiBaseUrl = normalizeString(account.api_base_url) ?? undefined;
      break;
    case 'zed':
      ref.email = normalizeString(account.email) ?? undefined;
      ref.userId = normalizeString(account.user_id) ?? undefined;
      ref.githubLogin = normalizeString(account.github_login) ?? undefined;
      break;
    case 'github-copilot':
    case 'windsurf':
      ref.email = normalizeString(account.github_email) ?? normalizeString(account.email) ?? undefined;
      ref.githubLogin = normalizeString(account.github_login) ?? undefined;
      ref.githubId = normalizeNumber(account.github_id) ?? undefined;
      break;
    case 'kiro':
      ref.email = normalizeString(account.email) ?? undefined;
      ref.userId = normalizeString(account.user_id) ?? undefined;
      ref.loginProvider = normalizeString(account.login_provider) ?? undefined;
      break;
    case 'cursor':
      ref.email = normalizeString(account.email) ?? undefined;
      ref.authId = normalizeString(account.auth_id) ?? undefined;
      break;
    case 'grok':
      ref.email = normalizeString(account.email) ?? undefined;
      ref.userId =
        normalizeString(account.user_id) ?? normalizeString(account.principal_id) ?? undefined;
      break;
    case 'qoder':
    case 'qoder_cn':
    case 'trae':
    case 'trae_solo':
    case 'trae_cn':
    case 'trae_solo_cn':
      ref.email = normalizeString(account.email) ?? undefined;
      ref.userId = normalizeString(account.user_id) ?? undefined;
      break;
    case 'zcode':
    case 't3code':
      ref.email = normalizeString(account.email) ?? undefined;
      ref.userId = normalizeString(account.user_id) ?? undefined;
      ref.loginProvider = normalizeString(account.provider) ?? undefined;
      break;
    case 'codebuddy':
    case 'codebuddy_cn':
    case 'workbuddy':
    case 'workbuddy_ai':
    case 'minimaxcode':
      ref.email = normalizeString(account.email) ?? undefined;
      ref.uid = normalizeString(account.uid) ?? undefined;
      ref.domain = normalizeString(account.domain) ?? undefined;
      break;
  }

  const hintKeys = Object.keys(ref).filter((key) => key !== 'platform');
  return hintKeys.length > 0 ? ref : null;
}

function scoreAccountRef(ref: DataTransferAccountRef, account: TransferAccountRecord): number {
  let score = 0;

  const addStringScore = (expected: string | undefined, actual: unknown, weight: number) => {
    if (!expected) return;
    if (stringEquals(expected, actual)) {
      score += weight;
    }
  };

  const addNumberScore = (expected: number | undefined, actual: unknown, weight: number) => {
    if (expected == null) return;
    const normalized = normalizeNumber(actual);
    if (normalized != null && normalized === expected) {
      score += weight;
    }
  };

  switch (ref.platform) {
    case 'antigravity':
      addStringScore(ref.email, account.email, 10);
      break;
    case 'gemini_desktop':
      if (ref.userId && account.gaia_id) return ref.userId === account.gaia_id ? 32 : 0;
      if (ref.uid && account.source_antigravity_account_id) {
        return ref.uid === account.source_antigravity_account_id ? 24 : 0;
      }
      if (ref.accountId === account.id) return 20;
      if (ref.authId && account.has_local_snapshot && ref.authId === account.user_alias) return 16;
      addStringScore(ref.email, account.email, 10);
      break;
    case 'codex':
      addStringScore(ref.accountId, account.account_id, 24);
      addStringScore(ref.userId, account.user_id, 20);
      addStringScore(ref.organizationId, account.organization_id, 12);
      addStringScore(ref.email, account.email, 10);
      addStringScore(ref.apiProviderId, account.api_provider_id, 8);
      addStringScore(ref.apiBaseUrl, account.api_base_url, 6);
      break;
    case 'claude_manager':
      if (ref.loginProvider && ref.loginProvider !== claudeIdentityKind(account)) return 0;
      if (ref.authId) return ref.authId === account.id ? 32 : 0;
      if (ref.accountId && account.account_uuid && !stringEquals(ref.accountId, account.account_uuid)) {
        return 0;
      }
      if (
        ref.organizationId &&
        account.organization_uuid &&
        !stringEquals(ref.organizationId, account.organization_uuid)
      ) {
        return 0;
      }
      if (ref.email && account.email && !stringEquals(ref.email, account.email)) {
        return 0;
      }
      // Provider metadata is shared by many users. Require a member match first.
      addStringScore(ref.accountId, account.account_uuid, 24);
      addStringScore(ref.email, account.email, 10);
      if (score <= 0) return 0;
      addStringScore(ref.apiProviderId, account.api_provider_id, 8);
      addStringScore(ref.apiBaseUrl, account.api_base_url, 6);
      addStringScore(ref.organizationId, account.organization_uuid, 12);
      break;
    case 'zed':
      addStringScore(ref.userId, account.user_id, 24);
      addStringScore(ref.githubLogin, account.github_login, 14);
      addStringScore(ref.email, account.email, 8);
      break;
    case 'github-copilot':
    case 'windsurf':
      addNumberScore(ref.githubId, account.github_id, 24);
      addStringScore(ref.githubLogin, account.github_login, 14);
      addStringScore(ref.email, account.github_email ?? account.email, 8);
      break;
    case 'kiro':
      addStringScore(ref.userId, account.user_id, 24);
      addStringScore(ref.email, account.email, 10);
      addStringScore(ref.loginProvider, account.login_provider, 4);
      break;
    case 'cursor':
      addStringScore(ref.authId, account.auth_id, 24);
      addStringScore(ref.email, account.email, 10);
      break;
    case 'grok':
      addStringScore(ref.userId, account.user_id ?? account.principal_id, 24);
      addStringScore(ref.email, account.email, 10);
      break;
    case 'qoder':
    case 'qoder_cn':
    case 'trae':
    case 'trae_solo':
    case 'trae_cn':
    case 'trae_solo_cn':
      addStringScore(ref.userId, account.user_id, 24);
      addStringScore(ref.email, account.email, 10);
      break;
    case 'zcode':
    case 't3code':
      if (ref.loginProvider && !stringEquals(ref.loginProvider, account.provider)) return 0;
      if (ref.userId && !stringEquals(ref.userId, account.user_id)) return 0;
      if (ref.email && !stringEquals(ref.email, account.email)) return 0;
      if (!ref.userId && !ref.email) return 0;
      addStringScore(ref.userId, account.user_id, 24);
      addStringScore(ref.email, account.email, 10);
      addStringScore(ref.loginProvider, account.provider, 4);
      break;
    case 'codebuddy':
    case 'codebuddy_cn':
    case 'workbuddy':
    case 'workbuddy_ai':
    case 'minimaxcode':
      addStringScore(ref.uid, account.uid, 24);
      addStringScore(ref.email, account.email, 10);
      addStringScore(ref.domain, account.domain, 4);
      break;
  }

  return score;
}

function resolveAccountRef(
  ref: DataTransferAccountRef | null | undefined,
  registry: AccountRegistry,
): string | null {
  if (!ref) return null;
  const candidates = registry.byPlatform[ref.platform] ?? [];
  let bestScore = 0;
  let bestId: string | null = null;
  let tied = false;

  for (const candidate of candidates) {
    const score = scoreAccountRef(ref, candidate);
    if (score <= 0) continue;
    if (score > bestScore) {
      bestScore = score;
      bestId = String(candidate.id);
      tied = false;
      continue;
    }
    if (score === bestScore && bestId !== String(candidate.id)) {
      tied = true;
    }
  }

  if (bestScore <= 0 || tied) {
    return null;
  }

  return bestId;
}

export { buildAccountRef, scoreAccountRef, resolveAccountRef, buildAccountRegistry };

function mapAccountIdsToRefs(
  platform: PlatformId,
  accountIds: string[] | undefined,
  registry: AccountRegistry,
): DataTransferAccountRef[] {
  if (!Array.isArray(accountIds)) {
    return [];
  }

  const result: DataTransferAccountRef[] = [];
  const seen = new Set<string>();
  const accountMap = registry.byId[platform];

  for (const rawId of accountIds) {
    const accountId = normalizeString(rawId);
    if (!accountId || seen.has(accountId)) continue;
    seen.add(accountId);
    const account = accountMap.get(accountId);
    if (!account) continue;
    const ref = buildAccountRef(platform, account);
    if (ref) {
      result.push(ref);
    }
  }

  return result;
}

function resolveAccountRefsToIds(
  refs: DataTransferAccountRef[] | undefined,
  registry: AccountRegistry,
): { ids: string[]; unresolved: number } {
  if (!Array.isArray(refs)) {
    return { ids: [], unresolved: 0 };
  }

  const ids: string[] = [];
  const seen = new Set<string>();
  let unresolved = 0;

  for (const ref of refs) {
    const id = resolveAccountRef(ref, registry);
    if (!id) {
      unresolved += 1;
      continue;
    }
    if (seen.has(id)) continue;
    seen.add(id);
    ids.push(id);
  }

  return { ids, unresolved };
}

function exportUserConfig(config: RawUserConfig, registry: AccountRegistry): ExportedUserConfig {
  const {
    auto_switch_selected_account_ids,
    codex_auto_switch_selected_account_ids,
    webdav_sync_password: _webdavSyncPassword,
    backup_directory: _backupDirectory,
    ...rest
  } = config;

  return {
    ...rest,
    auto_switch_selected_account_refs: mapAccountIdsToRefs(
      'antigravity',
      auto_switch_selected_account_ids,
      registry,
    ),
    codex_auto_switch_selected_account_refs: mapAccountIdsToRefs(
      'codex',
      codex_auto_switch_selected_account_ids,
      registry,
    ),
  };
}

function importUserConfig(
  config: ExportedUserConfig,
  registry: AccountRegistry,
): { config: RawUserConfig; unresolved: number } {
  const {
    auto_switch_selected_account_refs,
    codex_auto_switch_selected_account_refs,
    ...rest
  } = config;

  const antigravityResolved = resolveAccountRefsToIds(auto_switch_selected_account_refs, registry);
  const codexResolved = resolveAccountRefsToIds(codex_auto_switch_selected_account_refs, registry);

  return {
    config: {
      ...rest,
      auto_switch_selected_account_ids: antigravityResolved.ids,
      codex_auto_switch_selected_account_ids: codexResolved.ids,
    },
    unresolved: antigravityResolved.unresolved + codexResolved.unresolved,
  };
}

function exportAccountGroups(groups: AccountGroup[], registry: AccountRegistry): ExportedAccountGroup[] {
  return groups.map((group) => ({
    id: group.id,
    name: group.name,
    createdAt: group.createdAt,
    accountRefs: mapAccountIdsToRefs('antigravity', group.accountIds, registry),
  }));
}

function importAccountGroups(
  groups: ExportedAccountGroup[],
  registry: AccountRegistry,
): { groups: AccountGroup[]; unresolved: number } {
  let unresolved = 0;
  const restored = groups.map((group) => {
    const resolved = resolveAccountRefsToIds(group.accountRefs, registry);
    unresolved += resolved.unresolved;
    return {
      id: group.id,
      name: group.name,
      createdAt: group.createdAt,
      accountIds: resolved.ids,
    };
  });

  return { groups: restored, unresolved };
}

function exportCodexAccountGroups(
  groups: CodexAccountGroup[],
  registry: AccountRegistry,
): ExportedCodexAccountGroup[] {
  return groups.map((group) => ({
    id: group.id,
    name: group.name,
    sortOrder: group.sortOrder,
    createdAt: group.createdAt,
    quotaAutoRefreshMinutes: group.quotaAutoRefreshMinutes ?? null,
    accountRefs: mapAccountIdsToRefs('codex', group.accountIds, registry),
  }));
}

function importCodexAccountGroups(
  groups: ExportedCodexAccountGroup[],
  registry: AccountRegistry,
): { groups: CodexAccountGroup[]; unresolved: number } {
  let unresolved = 0;
  const restored = groups.map((group) => {
    const resolved = resolveAccountRefsToIds(group.accountRefs, registry);
    unresolved += resolved.unresolved;
    return {
      id: group.id,
      name: group.name,
      sortOrder: group.sortOrder,
      createdAt: group.createdAt,
      // 兼容旧导出里的 boolean；新字段优先
      quotaAutoRefreshMinutes:
        (group as { quotaAutoRefreshMinutes?: number | null }).quotaAutoRefreshMinutes !== undefined
          ? (group as { quotaAutoRefreshMinutes?: number | null }).quotaAutoRefreshMinutes ?? null
          : (group as { quotaRefreshEnabled?: boolean }).quotaRefreshEnabled === false
            ? -1
            : null,
      accountIds: resolved.ids,
    };
  });

  return { groups: restored, unresolved };
}

function exportInstanceStore(
  platform: InstancePlatform,
  store: RawInstanceStore,
  registry: AccountRegistry,
): ExportedInstanceStore {
  return {
    defaultSettings: {
      bindAccountRef:
        store.defaultSettings.bindAccountId != null
          ? mapAccountIdsToRefs(platform, [store.defaultSettings.bindAccountId], registry)[0] ?? null
          : null,
      extraArgs: normalizeString(store.defaultSettings.extraArgs) ?? '',
      launchMode: store.defaultSettings.launchMode,
      followLocalAccount: normalizeBoolean(store.defaultSettings.followLocalAccount) ?? false,
    },
    instances: Array.isArray(store.instances)
      ? store.instances.map((instance) => ({
          id: instance.id,
          name: instance.name,
          userDataDir: instance.userDataDir,
          workingDir: instance.workingDir ?? null,
          extraArgs: normalizeString(instance.extraArgs) ?? '',
          bindAccountRef:
            instance.bindAccountId != null
              ? mapAccountIdsToRefs(platform, [instance.bindAccountId], registry)[0] ?? null
              : null,
          launchMode: instance.launchMode,
          createdAt: instance.createdAt,
        }))
      : [],
  };
}

function importInstanceStore(
  _platform: InstancePlatform,
  store: ExportedInstanceStore,
  registry: AccountRegistry,
): { store: RawInstanceStore; unresolved: number } {
  let unresolved = 0;

  const defaultResolved = resolveAccountRef(store.defaultSettings.bindAccountRef, registry);
  if (store.defaultSettings.bindAccountRef && !defaultResolved) {
    unresolved += 1;
  }

  const restoredInstances = Array.isArray(store.instances)
    ? store.instances.map((instance) => {
        const resolvedId = resolveAccountRef(instance.bindAccountRef, registry);
        if (instance.bindAccountRef && !resolvedId) {
          unresolved += 1;
        }
        return {
          id: instance.id,
          name: instance.name,
          userDataDir: instance.userDataDir,
          workingDir: instance.workingDir ?? null,
          extraArgs: normalizeString(instance.extraArgs) ?? '',
          bindAccountId: resolvedId,
          launchMode: instance.launchMode,
          createdAt: instance.createdAt,
          lastLaunchedAt: null,
          lastPid: null,
        } as RawInstanceProfile;
      })
    : [];

  return {
    store: {
      defaultSettings: {
        bindAccountId: defaultResolved,
        extraArgs: normalizeString(store.defaultSettings.extraArgs) ?? '',
        launchMode: store.defaultSettings.launchMode,
        followLocalAccount: normalizeBoolean(store.defaultSettings.followLocalAccount) ?? false,
        lastPid: null,
      },
      instances: restoredInstances,
    },
    unresolved,
  };
}

function exportAntigravityWakeupState(
  rawState: AntigravityWakeupState,
  registry: AccountRegistry,
): ExportedAntigravityWakeupState {
  return {
    enabled: rawState.enabled,
    tasks: rawState.tasks.map(({ executionMode, confirmTimeoutMinutes, ...task }) => {
      const rawSchedule: GenericRecord = { ...task.schedule };
      const nextTask: WakeupTaskRecord = {
        ...task,
        schedule: rawSchedule,
        execution_mode: executionMode ?? task.execution_mode,
        confirm_timeout_minutes: confirmTimeoutMinutes ?? task.confirm_timeout_minutes,
      };
      const refs = mapAccountIdsToRefs(
        'antigravity',
        Array.isArray(rawSchedule.selectedAccounts)
          ? (rawSchedule.selectedAccounts as string[])
          : undefined,
        registry,
      );
      delete rawSchedule.selectedAccounts;
      rawSchedule.selectedAccountRefs = refs;
      nextTask.schedule = rawSchedule;
      return nextTask;
    }),
  };
}

function importAntigravityWakeupState(
  state: ExportedAntigravityWakeupState,
  registry: AccountRegistry,
): { state: ExportedAntigravityWakeupState; unresolved: number; disabledTasks: number } {
  let unresolved = 0;
  let disabledTasks = 0;

  const tasks = state.tasks.map((task) => {
    const nextTask: WakeupTaskRecord = { ...task };
    const rawSchedule = isRecord(task.schedule) ? { ...task.schedule } : {};
    const resolved = resolveAccountRefsToIds(
      Array.isArray(rawSchedule.selectedAccountRefs)
        ? (rawSchedule.selectedAccountRefs as DataTransferAccountRef[])
        : undefined,
      registry,
    );
    unresolved += resolved.unresolved;
    delete rawSchedule.selectedAccountRefs;
    rawSchedule.selectedAccounts = resolved.ids;
    nextTask.schedule = rawSchedule;
    if (resolved.ids.length === 0 && normalizeBoolean(task.enabled) === true) {
      nextTask.enabled = false;
      disabledTasks += 1;
    }
    return nextTask;
  });

  return {
    state: {
      enabled: state.enabled,
      tasks,
    },
    unresolved,
    disabledTasks,
  };
}

function exportCodexWakeupState(
  state: Awaited<ReturnType<typeof getCodexWakeupState>>,
  registry: AccountRegistry,
  runtime: { codex_cli_path?: string; node_path?: string },
): ExportedCodexWakeupState {
  return {
    enabled: state.enabled,
    model_presets: state.model_presets,
    runtime,
    tasks: state.tasks.map((task) => ({
      ...task,
      account_refs: mapAccountIdsToRefs('codex', task.account_ids, registry),
    })),
  };
}

function importCodexWakeupState(
  state: ExportedCodexWakeupState,
  registry: AccountRegistry,
): {
  state: {
    enabled: boolean;
    tasks: CodexWakeupTask[];
    model_presets: CodexWakeupModelPreset[];
    runtime: { codex_cli_path?: string; node_path?: string };
  };
  unresolved: number;
  disabledTasks: number;
} {
  let unresolved = 0;
  let disabledTasks = 0;

  const tasks = state.tasks.map((task) => {
    const resolved = resolveAccountRefsToIds(task.account_refs, registry);
    unresolved += resolved.unresolved;
    const restoredTask: CodexWakeupTask = {
      ...task,
      account_ids: resolved.ids,
    };
    delete (restoredTask as unknown as Record<string, unknown>).account_refs;
    if (resolved.ids.length === 0 && !restoredTask.use_api_service_pool && restoredTask.enabled) {
      restoredTask.enabled = false;
      disabledTasks += 1;
    }
    return restoredTask;
  });

  return {
    state: {
      enabled: state.enabled,
      tasks,
      model_presets: state.model_presets,
      runtime: state.runtime ?? {},
    },
    unresolved,
    disabledTasks,
  };
}

async function exportMfaRecords(read: typeof readSavedMfaRecordsForBackup) {
  try {
    return await read();
  } catch {
    // An unreadable vault must not turn into an empty backup.
    return undefined;
  }
}

async function exportConfigBundle(registry: AccountRegistry): Promise<DataTransferConfigBundle> {
  await hydrateUserMemory();
  invalidatePlatformGroupCache();
  let codexTopLayout: CodexTopLayoutPreference;
  try {
    await hydrateDurableUiSettings();
    codexTopLayout = loadCodexTopLayoutPreference();
  } catch {
    throw new Error('codex_top_layout_read_failed');
  }
  const [
    rawUserConfig,
    groupSettings,
    accountGroups,
    codexAccountGroups,
    platformAccountGroups,
    codexModelProviders,
    antigravityWakeupState,
    codexWakeupState,
    codexWakeupCliStatus,
    instanceStoreEntries,
    platformLayout,
  ] = await Promise.all([
    invoke<RawUserConfig>('data_transfer_get_user_config'),
    getGroupSettings(),
    getAccountGroups(),
    getCodexAccountGroups(),
    (async () => {
      const entries: Array<[string, ExportedAccountGroup[]]> = [];
      for (const platform of ALL_PLATFORM_IDS) {
        if (platform === 'antigravity' || platform === 'antigravity_ide' || platform === 'codex' || !isAccountPlatform(platform) || !ACCOUNT_LOADERS[platform]) {
          continue;
        }
        const groups = await getPlatformGroups(platform);
        if (groups.length > 0) {
          entries.push([
            platform,
            groups.map((g) => ({
              id: g.id,
              name: g.name,
              createdAt: g.createdAt,
              accountRefs: mapAccountIdsToRefs(platform, g.accountIds, registry),
            })),
          ]);
        }
      }
      return Object.fromEntries(entries);
    })(),
    listCodexModelProviders(),
    loadAntigravityWakeupState(),
    getCodexWakeupState(),
    getCodexWakeupCliStatus(),
    (async () => {
      const entries: Array<readonly [InstancePlatform, ExportedInstanceStore]> = [];
      for (const platform of INSTANCE_PLATFORMS) {
        const store = await invoke<RawInstanceStore>('data_transfer_get_instance_store', { platform });
        entries.push([platform, exportInstanceStore(platform, store, registry)] as const);
      }
      return entries;
    })(),
    exportPlatformLayout(),
  ]);

  return {
    user_config: exportUserConfig(rawUserConfig, registry),
    group_settings: groupSettings,
    account_groups: exportAccountGroups(accountGroups, registry),
    codex_account_groups: exportCodexAccountGroups(codexAccountGroups, registry),
    platform_account_groups: platformAccountGroups,
    codex_model_providers: codexModelProviders,
    instance_stores: Object.fromEntries(instanceStoreEntries) as Partial<
      Record<InstancePlatform, ExportedInstanceStore>
    >,
    antigravity_wakeup: exportAntigravityWakeupState(antigravityWakeupState, registry),
    codex_wakeup: exportCodexWakeupState(
      codexWakeupState,
      registry,
      {
        codex_cli_path: normalizeString(codexWakeupCliStatus.configured_codex_cli_path) ?? undefined,
        node_path: normalizeString(codexWakeupCliStatus.configured_node_path) ?? undefined,
      },
    ),
    current_account_refresh_minutes: loadCurrentAccountRefreshMinutesMap(),
    verification_records: await exportMfaRecords(readSavedMfaRecordsForBackup),
    verification_history: await exportMfaRecords(readMfaHistoryRecordsForBackup),
    platform_layout_config: platformLayout,
    codex_top_layout: codexTopLayout,
    ui_preferences: await exportDurableUiSettings(),
    codex_account_sort: {
      active: readCodexCustomSortActive(),
      account_refs: mapAccountIdsToRefs('codex', mergeIdLists(
        readCodexCustomSortOrder(), registry.byPlatform.codex.map(account => account.id),
      ), registry).filter(ref => CODEX_SORT_IDENTITY_FIELDS.some(key => normalizeString(ref[key]))),
    },
    platform_layout_custom_icons: exportLegacyLayoutSetting('agtools.platform_layout.custom_icons.v1'),
    compact_group_order: exportLegacyLayoutSetting('compactGroupOrder'),
    compact_group_colors: exportLegacyLayoutSetting('compactGroupColors'),
    compact_hidden_groups: exportLegacyLayoutSetting('compactHiddenGroups'),
    app_language: rawUserConfig.language,
  };
}

function validateImportedCodexTopLayout(value: unknown): CodexTopLayoutPreference {
  if (!isRecord(value) || !Array.isArray(value.order) || !value.order.every(tab => typeof tab === 'string')) {
    throw new Error('codex_top_layout_invalid');
  }
  return normalizeCodexTopLayout(value);
}

const CODEX_SORT_IDENTITY_FIELDS = [
  'email', 'userId', 'accountId', 'organizationId', 'apiProviderId', 'apiBaseUrl',
] as const;

function validateImportedCodexAccountSort(value: unknown): ExportedCodexAccountSort {
  if (!isRecord(value) || typeof value.active !== 'boolean' || !Array.isArray(value.account_refs)
    || !value.account_refs.every(ref => isRecord(ref) && ref.platform === 'codex'
      && CODEX_SORT_IDENTITY_FIELDS.every(key => ref[key] === undefined || typeof ref[key] === 'string')
      && CODEX_SORT_IDENTITY_FIELDS.some(key => normalizeString(ref[key])))) {
    throw new Error('codex_account_sort_invalid');
  }
  return value as unknown as ExportedCodexAccountSort;
}

function resolveCodexSortOrder(sort: ExportedCodexAccountSort, registry: AccountRegistry) {
  const ids: string[] = [];
  let unresolved = 0;
  const candidates = registry.byPlatform.codex.map(account => ({
    id: account.id, ref: buildAccountRef('codex', account),
  }));
  for (const ref of sort.account_refs) {
    // Require all exported identity hints to agree. A shared email/user must not
    // make a missing team account resolve to the personal account instead.
    const matches = candidates.filter(({ ref: candidateRef }) => candidateRef && CODEX_SORT_IDENTITY_FIELDS.every(key =>
      !normalizeString(ref[key]) || stringEquals(ref[key], candidateRef[key]),
    ));
    if (matches.length !== 1) {
      unresolved += 1;
    } else {
      ids.push(matches[0].id);
    }
  }
  const localIds = new Set(registry.byPlatform.codex.map(account => account.id));
  const localOrder = readCodexCustomSortOrder().filter(id => localIds.has(id));
  return { ids: mergeIdLists(ids, mergeIdLists(localOrder, [...localIds])), unresolved };
}

function validateMfaBackupRecords(value: unknown, errorCode: string) {
  if (value === undefined) return undefined;
  if (value !== null && !Array.isArray(value)) throw new Error(errorCode);
  const records = normalizeMfaRecords(value ?? []);
  if (value?.length && !records.length) throw new Error(errorCode);
  return records;
}

async function importConfigBundle(bundle: DataTransferConfigBundle): Promise<DataTransferConfigImportResult> {
  // Validate before any writes. Older bundles intentionally retain the current layout.
  const platformLayout = bundle.platform_layout_config === undefined ? undefined
    : validateImportedPlatformLayout(bundle.platform_layout_config);
  const codexTopLayout = bundle.codex_top_layout === undefined ? undefined
    : validateImportedCodexTopLayout(bundle.codex_top_layout);
  const codexAccountSort = bundle.codex_account_sort === undefined ? undefined
    : validateImportedCodexAccountSort(bundle.codex_account_sort);
  const rawVerificationRecords: unknown = bundle.verification_records === undefined
    ? Reflect.get(bundle, ['mfa', 'vault', 'records'].join('_'))
    : bundle.verification_records;
  const rawVerificationHistory: unknown = bundle.verification_history === undefined
    ? Reflect.get(bundle, ['mfa', 'vault', 'history'].join('_'))
    : bundle.verification_history;
  const verificationRecords = validateMfaBackupRecords(rawVerificationRecords, 'mfa_saved_records_invalid');
  const verificationHistory = validateMfaBackupRecords(rawVerificationHistory, 'mfa_history_invalid');
  const registry = await loadAccountRegistry();
  let unresolvedAccountRefs = 0;
  let disabledTaskCount = 0;

  const userConfigImport = importUserConfig(bundle.user_config, registry);
  if (userConfigImport.config.language === undefined && typeof bundle.app_language === 'string') {
    userConfigImport.config.language = bundle.app_language;
  }
  unresolvedAccountRefs += userConfigImport.unresolved;

  const needsRestart = await invoke<boolean>('data_transfer_apply_user_config', {
    config: userConfigImport.config,
  });

  await saveGroupSettings(
    bundle.group_settings.groupMappings,
    bundle.group_settings.groupNames,
    bundle.group_settings.groupOrder,
  );

  const accountGroupsImport = importAccountGroups(bundle.account_groups, registry);
  unresolvedAccountRefs += accountGroupsImport.unresolved;
  await invoke('save_account_groups', {
    data: JSON.stringify(accountGroupsImport.groups, null, 2),
  });
  invalidateAccountGroupCache();

  const codexAccountGroupsImport = importCodexAccountGroups(bundle.codex_account_groups, registry);
  unresolvedAccountRefs += codexAccountGroupsImport.unresolved;
  await invoke('save_codex_account_groups', {
    data: JSON.stringify(codexAccountGroupsImport.groups, null, 2),
  });
  invalidateCodexGroupCache();

  if (bundle.platform_account_groups) {
    for (const [platform, exportedGroups] of Object.entries(bundle.platform_account_groups)) {
      if (platform === 'gemini_desktop' && !isPlatformAvailable(platform)) continue;
      if (!Array.isArray(exportedGroups)) continue;
      const restored = exportedGroups.map((group) => {
        const resolved = resolveAccountRefsToIds(group.accountRefs, registry);
        unresolvedAccountRefs += resolved.unresolved;
        return {
          id: group.id,
          name: group.name,
          createdAt: group.createdAt,
          accountIds: resolved.ids,
        };
      });
      await invoke('save_platform_account_groups', {
        platform,
        data: JSON.stringify(restored, null, 2),
      });
      invalidatePlatformGroupCache(platform);
    }
  }

  await invoke('save_codex_model_providers', {
    data: JSON.stringify(bundle.codex_model_providers, null, 2),
  });
  invalidateCodexModelProviderCache();

  for (const platform of INSTANCE_PLATFORMS) {
    const store = bundle.instance_stores[platform];
    if (!store) continue;
    const imported = importInstanceStore(platform, store, registry);
    unresolvedAccountRefs += imported.unresolved;
    await invoke('data_transfer_replace_instance_store', {
      platform,
      store: imported.store,
    });
  }

  const antigravityWakeupImport = importAntigravityWakeupState(bundle.antigravity_wakeup, registry);
  unresolvedAccountRefs += antigravityWakeupImport.unresolved;
  disabledTaskCount += antigravityWakeupImport.disabledTasks;
  await invoke('wakeup_sync_state', {
    enabled: antigravityWakeupImport.state.enabled,
    tasks: antigravityWakeupImport.state.tasks,
    runStartupTasks: false,
  });

  const codexWakeupImport = importCodexWakeupState(bundle.codex_wakeup, registry);
  unresolvedAccountRefs += codexWakeupImport.unresolved;
  disabledTaskCount += codexWakeupImport.disabledTasks;
  await saveCodexWakeupState(
    codexWakeupImport.state.enabled,
    codexWakeupImport.state.tasks,
    codexWakeupImport.state.model_presets,
  );
  await updateCodexWakeupRuntimeConfig(
    normalizeString(codexWakeupImport.state.runtime.codex_cli_path) ?? undefined,
    normalizeString(codexWakeupImport.state.runtime.node_path) ?? undefined,
  );

  if (verificationRecords !== undefined) await replaceSavedMfaRecords(verificationRecords);
  if (verificationHistory !== undefined) await replaceMfaHistoryRecords(verificationHistory);
  if (platformLayout !== undefined) {
    try {
      await restorePlatformLayout(platformLayout);
    } catch {
      throw new Error('platform_layout_import_failed');
    }
  }
  if (bundle.platform_layout_custom_icons !== undefined) await saveDurableUiSetting('agtools.platform_layout.custom_icons.v1', JSON.stringify(bundle.platform_layout_custom_icons));
  if (bundle.compact_group_order !== undefined) await saveDurableUiSetting('compactGroupOrder', JSON.stringify(bundle.compact_group_order));
  if (bundle.compact_group_colors !== undefined) await saveDurableUiSetting('compactGroupColors', JSON.stringify(bundle.compact_group_colors));
  if (bundle.compact_hidden_groups !== undefined) await saveDurableUiSetting('compactHiddenGroups', JSON.stringify(bundle.compact_hidden_groups));
  await persistCurrentAccountRefreshMinutesMap(bundle.current_account_refresh_minutes);
  window.dispatchEvent(new Event('config-updated'));
  window.dispatchEvent(new Event(WAKEUP_TASKS_UPDATED));
  if (bundle.ui_preferences !== undefined) {
    await importDurableUiSettings(bundle.ui_preferences);
  }
  if (codexTopLayout !== undefined) {
    try {
      await writeCodexTopLayoutPreference(codexTopLayout);
    } catch {
      // Other settings have already been applied; do not report a complete import.
      throw new Error('codex_top_layout_import_failed');
    }
  }
  if (codexAccountSort !== undefined) {
    try {
      await hydrateUserMemory();
      const restored = resolveCodexSortOrder(codexAccountSort, registry);
      unresolvedAccountRefs += restored.unresolved;
      await restoreCodexCustomSortOrder(restored.ids, codexAccountSort.active);
    } catch {
      throw new Error('codex_account_sort_import_failed');
    }
  }

  return {
    applied: true,
    unresolved_account_ref_count: unresolvedAccountRefs,
    disabled_task_count: disabledTaskCount,
    needs_restart: needsRestart,
  };
}

function detectLegacyPlatform(value: unknown): PlatformId | null {
  const sample = firstLegacySample(value);
  if (!sample) return null;

  const id = normalizeString(sample.id);
  if (id?.startsWith('claude_')) return 'claude_manager';
  if (id?.startsWith('codebuddy_cn_')) return 'codebuddy_cn';
  if (id?.startsWith('workbuddy_ai_')) return 'workbuddy_ai';
  if (id?.startsWith('workbuddy_')) return 'workbuddy';
  if (id?.startsWith('minimax_code_')) return 'minimaxcode';
  if (id?.startsWith('codebuddy_')) return 'codebuddy';
  if (
    id?.startsWith('t3code_') ||
    'clerk_client_jwt' in sample ||
    'clerk_session_token' in sample
  ) {
    return 't3code';
  }
  if (
    id?.startsWith('zcode_') ||
    'zcode_jwt_token' in sample ||
    (sample.auth_mode === 'api_key' && 'api_key' in sample && 'provider' in sample)
  ) {
    return 'zcode';
  }

  if ('tokens' in sample || 'OPENAI_API_KEY' in sample || 'auth_mode' in sample || 'authMode' in sample) {
    return 'codex';
  }
  if ('windsurf_api_key' in sample || 'windsurf_auth_token' in sample || 'windsurf_plan_status' in sample) {
    return 'windsurf';
  }
  if ('copilot_token' in sample) {
    return 'github-copilot';
  }
  if ('zed' in sample) {
    return 'zed';
  }
  if ('user_raw' in sample || 'subscription_raw' in sample || 'plan_raw' in sample) {
    return 'zed';
  }
  if ('kiro_auth_token_raw' in sample || 'kiro_usage_raw' in sample || 'login_provider' in sample) {
    return 'kiro';
  }
  if ('cursor_auth_raw' in sample || 'cursor_usage_raw' in sample || 'membership_type' in sample) {
    return 'cursor';
  }
  if ('trae_auth_raw' in sample || 'trae_profile_raw' in sample || 'trae_server_raw' in sample) {
    return 'trae';
  }
  if ('auth_user_info_raw' in sample || 'auth_credit_usage_raw' in sample || 'credits_usage_percent' in sample) {
    // CN 会话的 login_source 是 "qoder_cn"（旧版本写过 "qodercn"），否则两个平台的账号在下发时会撞在一起。
    const loginSource = (sample.auth_user_info_raw as Record<string, unknown> | undefined)?.login_source;
    return loginSource === 'qoder_cn' || loginSource === 'qodercn' ? 'qoder_cn' : 'qoder';
  }
  if ('zcode_jwt_token' in sample || ('quota_raw' in sample && 'provider' in sample)) {
    return 'zcode';
  }
  if ('uid' in sample || 'enterprise_id' in sample || 'dosage_notify_code' in sample) {
    if (stringContains(sample.domain, 'workbuddy.ai')) return 'workbuddy_ai';
    if (stringContains(sample.domain, 'workbuddy')) return 'workbuddy';
    if (stringContains(sample.domain, 'minimax')) return 'minimaxcode';
    if (stringContains(sample.domain, 'codebuddy.cn')) return 'codebuddy_cn';
    if (stringContains(sample.domain, 'codebuddy')) return 'codebuddy';
    return id?.startsWith('workbuddy_')
      ? 'workbuddy'
      : id?.startsWith('minimax_code_')
        ? 'minimaxcode'
      : id?.startsWith('codebuddy_cn_')
        ? 'codebuddy_cn'
        : 'codebuddy';
  }
  if ('github_login' in sample && 'user_id' in sample && ('plan_raw' in sample || 'usage_raw' in sample)) {
    return 'zed';
  }
  if ('github_login' in sample || 'github_id' in sample) {
    return 'github-copilot';
  }
  if ('token' in sample || ('refresh_token' in sample && 'email' in sample)) {
    return 'antigravity';
  }

  return null;
}

async function importLegacyAccountJson(
  platform: PlatformId,
  jsonContent: string,
): Promise<AccountTransferImportResult> {
  const detail = await importAccountTransferPlatform(platform, jsonContent);
  const complete = detail.imported_count > 0 && !detail.error;
  return {
    imported_count: detail.imported_count,
    platform_success_count: complete ? 1 : 0,
    platform_failed_count: complete ? 0 : 1,
    platform_skipped_count: 0,
    details: [detail],
  };
}

export function getDataTransferFileNameBase(selection: DataTransferSelection): string {
  if (selection.includeAccounts && selection.includeConfig) {
    return 'cockpit_data_backup';
  }
  if (selection.includeAccounts) {
    return 'cockpit_accounts_backup';
  }
  return 'cockpit_config_backup';
}

export async function exportDataTransferBundle(
  selection: DataTransferSelection,
  purpose: 'transfer' | 'backup' = 'transfer',
): Promise<DataTransferBundle> {
  ensureSelection(selection);
  const bundle: DataTransferBundle = {
    schema: DATA_TRANSFER_SCHEMA,
    version: DATA_TRANSFER_VERSION,
    exported_at: new Date().toISOString(),
    sections: {
      accounts: selection.includeAccounts,
      config: selection.includeConfig,
    },
  };

  if (selection.includeAccounts) {
    bundle.accounts = await buildAccountTransferBundle(purpose);
  }

  if (selection.includeConfig) {
    const registry = await loadAccountRegistry();
    bundle.config = await exportConfigBundle(registry);
  }

  return bundle;
}

export async function exportDataTransferJson(selection: DataTransferSelection): Promise<string> {
  return JSON.stringify(await exportDataTransferBundle(selection), null, 2);
}

export async function importDataTransferJson(
  jsonContent: string,
  options: DataTransferImportOptions,
): Promise<DataTransferImportResult> {
  ensureSelection(options);
  const parsed = parseJsonOrThrow(jsonContent, 'invalid_json');

  if (isDataTransferBundle(parsed)) {
    if (parsed.version !== DATA_TRANSFER_VERSION) {
      throw new Error('invalid_bundle_version');
    }

    const warnings: DataTransferWarningCode[] = [];
    let accountResult: AccountTransferImportResult | null = null;
    let configResult: DataTransferConfigImportResult | null = null;

    if (options.includeAccounts) {
      if (parsed.accounts) {
        accountResult = await importAllAccountsFromTransferJson(JSON.stringify(parsed.accounts), {
          onProgress: options.onAccountProgress,
        });
      } else {
        warnings.push('accounts_section_missing');
      }
    }

    if (options.includeConfig) {
      if (parsed.config) {
        configResult = await importConfigBundle(parsed.config);
      } else {
        warnings.push('config_section_missing');
      }
    }

    if (!accountResult && !configResult) {
      throw new Error('selected_sections_missing');
    }

    return {
      detected_format: 'data_bundle',
      imported_account_count: accountResult?.imported_count ?? 0,
      account_result: accountResult,
      config_result: configResult,
      warnings,
    };
  }

  if (isAccountTransferBundleLike(parsed)) {
    if (!options.includeAccounts) {
      throw new Error('accounts_section_required');
    }

    const accountResult = await importAllAccountsFromTransferJson(jsonContent, {
      onProgress: options.onAccountProgress,
    });

    return {
      detected_format: 'account_bundle',
      imported_account_count: accountResult.imported_count,
      account_result: accountResult,
      config_result: null,
      warnings: options.includeConfig ? ['config_section_missing'] : [],
    };
  }

  const legacyPlatform = detectLegacyPlatform(parsed);
  if (!legacyPlatform) {
    throw new Error('unsupported_legacy_account_json');
  }
  if (!options.includeAccounts) {
    throw new Error('accounts_section_required');
  }

  const accountResult = await importLegacyAccountJson(legacyPlatform, jsonContent);
  return {
    detected_format: 'legacy_account_json',
    legacy_account_platform: legacyPlatform,
    imported_account_count: accountResult.imported_count,
    account_result: accountResult,
    config_result: null,
    warnings: options.includeConfig ? ['config_section_missing'] : [],
  };
}

export { DATA_TRANSFER_SCHEMA, DATA_TRANSFER_VERSION, CURRENT_ACCOUNT_REFRESH_STORAGE_KEY };
