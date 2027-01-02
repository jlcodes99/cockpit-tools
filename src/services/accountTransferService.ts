import { ALL_PLATFORM_IDS, PlatformId } from '../types/platform';
import * as accountService from './accountService';
import * as claudeService from './claudeService';
import * as codexService from './codexService';
import { formatCodexProviderImportError, syncImportedCodexModelProviders } from './codexModelProviderService';
import type { CodexAccount } from '../types/codex';
import i18n from 'i18next';
import * as githubCopilotService from './githubCopilotService';
import * as windsurfService from './windsurfService';
import * as kiroService from './kiroService';
import * as cursorService from './cursorService';
import * as codebuddyService from './codebuddyService';
import * as codebuddyCnService from './codebuddyCnService';
import * as qoderService from './qoderService';
import * as qoderCnService from './qoderCnService';
import * as zcodeService from './zcodeService';
import * as t3codeService from './t3codeService';
import * as traeService from './traeService';
import * as workbuddyService from './workbuddyService';
import * as workbuddyAiService from './workbuddyAiService';
import * as minimaxCodeService from './minimaxCodeService';
import * as zedService from './zedService';
import type { ClaudeAccount } from '../types/claude';

type AccountWithId = { id: string };

async function listClaudeManagerTransferAccounts(): Promise<AccountWithId[]> {
  const accounts = await claudeService.listClaudeAccounts();
  const seen = new Set<string>();
  return accounts.filter((account: ClaudeAccount) => {
    if (!account.id || seen.has(account.id)) {
      return false;
    }
    seen.add(account.id);
    return true;
  });
}

interface TransferAdapter {
  listAccounts: () => Promise<AccountWithId[]>;
  exportAccounts: (accountIds: string[]) => Promise<string>;
  importFromJson: (jsonContent: string) => Promise<
    unknown[] | accountService.FileImportResult | claudeService.ClaudeJsonImportResult
  >;
}

// Grok and Gemini Desktop sessions are bound to the local device/client state
// and are excluded from the generic credential backup/import pipeline.
const PLATFORM_ADAPTERS: Partial<Record<PlatformId, TransferAdapter>> = {
  antigravity: {
    listAccounts: accountService.listAccounts,
    exportAccounts: accountService.exportAccounts,
    importFromJson: (content) => accountService.importFromJsonWithResults(content, false),
  },
  antigravity_ide: {
    listAccounts: accountService.listAccounts,
    exportAccounts: accountService.exportAccounts,
    importFromJson: (content) => accountService.importFromJsonWithResults(content, false),
  },
  codex: {
    listAccounts: codexService.listCodexAccounts,
    exportAccounts: codexService.exportCodexAccounts,
    importFromJson: codexService.importCodexFromJson,
  },
  claude_manager: {
    listAccounts: listClaudeManagerTransferAccounts,
    exportAccounts: claudeService.exportClaudeAccounts,
    importFromJson: claudeService.importClaudeFromJsonWithResults,
  },
  zed: {
    listAccounts: zedService.listZedAccounts,
    exportAccounts: zedService.exportZedAccounts,
    importFromJson: zedService.importZedFromJson,
  },
  'github-copilot': {
    listAccounts: githubCopilotService.listGitHubCopilotAccounts,
    exportAccounts: githubCopilotService.exportGitHubCopilotAccounts,
    importFromJson: githubCopilotService.importGitHubCopilotFromJson,
  },
  windsurf: {
    listAccounts: windsurfService.listWindsurfAccounts,
    exportAccounts: windsurfService.exportWindsurfAccounts,
    importFromJson: windsurfService.importWindsurfFromJson,
  },
  kiro: {
    listAccounts: kiroService.listKiroAccounts,
    exportAccounts: kiroService.exportKiroAccounts,
    importFromJson: kiroService.importKiroFromJson,
  },
  cursor: {
    listAccounts: cursorService.listCursorAccounts,
    exportAccounts: cursorService.exportCursorAccounts,
    importFromJson: cursorService.importCursorFromJson,
  },
  codebuddy: {
    listAccounts: codebuddyService.listCodebuddyAccounts,
    exportAccounts: codebuddyService.exportCodebuddyAccounts,
    importFromJson: codebuddyService.importCodebuddyFromJson,
  },
  codebuddy_cn: {
    listAccounts: codebuddyCnService.listCodebuddyCnAccounts,
    exportAccounts: codebuddyCnService.exportCodebuddyCnAccounts,
    importFromJson: codebuddyCnService.importCodebuddyCnFromJson,
  },
  qoder_cn: {
    listAccounts: qoderCnService.listQoderAccounts,
    exportAccounts: qoderCnService.exportQoderAccounts,
    importFromJson: qoderCnService.importQoderFromJson,
  },
  qoder: {
    listAccounts: qoderService.listQoderAccounts,
    exportAccounts: qoderService.exportQoderAccounts,
    importFromJson: qoderService.importQoderFromJson,
  },
  zcode: {
    listAccounts: zcodeService.listZcodeAccounts,
    exportAccounts: zcodeService.exportZcodeAccounts,
    importFromJson: zcodeService.importZcodeFromJson,
  },
  t3code: {
    listAccounts: t3codeService.listT3codeAccounts,
    exportAccounts: t3codeService.exportT3codeAccounts,
    importFromJson: t3codeService.importT3codeFromJson,
  },
  trae: {
    listAccounts: traeService.listTraeAccounts,
    exportAccounts: traeService.exportTraeAccounts,
    importFromJson: traeService.importTraeFromJson,
  },
  trae_solo: {
    listAccounts: traeService.listTraeAccounts,
    exportAccounts: traeService.exportTraeAccounts,
    importFromJson: traeService.importTraeFromJson,
  },
  trae_cn: {
    listAccounts: traeService.listTraeAccounts,
    exportAccounts: traeService.exportTraeAccounts,
    importFromJson: traeService.importTraeFromJson,
  },
  trae_solo_cn: {
    listAccounts: traeService.listTraeAccounts,
    exportAccounts: traeService.exportTraeAccounts,
    importFromJson: traeService.importTraeFromJson,
  },
  workbuddy_ai: workbuddyAiService,
  workbuddy: {
    listAccounts: workbuddyService.listWorkbuddyAccounts,
    exportAccounts: workbuddyService.exportWorkbuddyAccounts,
    importFromJson: workbuddyService.importWorkbuddyFromJson,
  },
  minimaxcode: {
    listAccounts: minimaxCodeService.listMinimaxCodeAccounts,
    exportAccounts: minimaxCodeService.exportMinimaxCodeAccounts,
    importFromJson: minimaxCodeService.importMinimaxCodeFromJson,
  },
};

export const ACCOUNT_TRANSFER_SCHEMA = 'cockpit-tools.account-transfer';
export const ACCOUNT_TRANSFER_VERSION = 1;

// These platform IDs share the same underlying account store and transfer adapter.
const TRANSFER_ALIAS_TO_CANONICAL: Partial<Record<PlatformId, PlatformId>> = {
  antigravity_ide: 'antigravity',
  trae_solo: 'trae',
  trae_cn: 'trae',
  trae_solo_cn: 'trae',
};

const CANONICAL_TRANSFER_PLATFORM_IDS: PlatformId[] = ALL_PLATFORM_IDS.filter(
  (platform) => platform !== 'codebuddy_cli' && !(platform in TRANSFER_ALIAS_TO_CANONICAL),
);

export interface AccountTransferPlatformPayload {
  account_count: number;
  exported_data: unknown;
}

export interface AccountTransferBundle {
  schema: typeof ACCOUNT_TRANSFER_SCHEMA;
  version: typeof ACCOUNT_TRANSFER_VERSION;
  exported_at: string;
  summary: {
    platform_count: number;
    account_count: number;
  };
  platforms: Record<PlatformId, AccountTransferPlatformPayload>;
}

export interface AccountTransferPlatformImportDetail {
  platform: PlatformId;
  imported_count: number;
  skipped: boolean;
  error?: string;
}

export interface AccountTransferImportResult {
  imported_count: number;
  platform_success_count: number;
  platform_failed_count: number;
  platform_skipped_count: number;
  details: AccountTransferPlatformImportDetail[];
}

export type AccountTransferImportPlatformStatus =
  | 'pending'
  | 'running'
  | 'success'
  | 'failed'
  | 'skipped';

export interface AccountTransferImportProgressDetail {
  platform: PlatformId;
  status: AccountTransferImportPlatformStatus;
  expected_count: number;
  imported_count: number;
  error?: string;
}

export interface AccountTransferImportProgress {
  total_platforms: number;
  completed_platforms: number;
  total_accounts: number;
  processed_accounts: number;
  imported_accounts: number;
  current_platform: PlatformId | null;
  details: AccountTransferImportProgressDetail[];
}

export interface AccountTransferImportOptions {
  onProgress?: (progress: AccountTransferImportProgress) => void;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function parseJsonOrThrow(json: string, errorCode: string): unknown {
  try {
    return JSON.parse(json) as unknown;
  } catch {
    throw new Error(errorCode);
  }
}

function normalizeAccountIds(accounts: AccountWithId[]): string[] {
  return accounts
    .map((account) => account.id)
    .filter((id): id is string => typeof id === 'string' && id.trim().length > 0);
}

function resolvePlatformPayload(rawSection: unknown): AccountTransferPlatformPayload | null {
  if (rawSection === undefined) return null;
  if (rawSection === null) {
    return {
      account_count: 0,
      exported_data: [],
    };
  }

  if (isRecord(rawSection)) {
    const isWrappedPayload = 'account_count' in rawSection || 'exported_data' in rawSection;
    if (isWrappedPayload) {
      const wrapped = rawSection as {
        account_count?: unknown;
        exported_data?: unknown;
        data?: unknown;
        accounts?: unknown;
      };
      const exportedData =
        wrapped.exported_data ?? wrapped.data ?? wrapped.accounts ?? [];
      const accountCount =
        typeof wrapped.account_count === 'number' && Number.isFinite(wrapped.account_count)
          ? Math.max(0, Math.floor(wrapped.account_count))
          : Array.isArray(exportedData)
            ? exportedData.length
            : 0;
      return {
        account_count: accountCount,
        exported_data: exportedData,
      };
    }
  }

  return {
    account_count: Array.isArray(rawSection) ? rawSection.length : 0,
    exported_data: rawSection,
  };
}

function estimatePayloadCount(payload: AccountTransferPlatformPayload): number {
  if (payload.account_count > 0) {
    return payload.account_count;
  }
  if (Array.isArray(payload.exported_data)) {
    return payload.exported_data.length;
  }
  if (payload.exported_data == null) {
    return 0;
  }
  return 1;
}

async function exportPlatformPayload(
  platform: PlatformId,
  _purpose: 'transfer' | 'backup',
): Promise<AccountTransferPlatformPayload> {
  const adapter = PLATFORM_ADAPTERS[platform];
  if (!adapter) {
    return {
      account_count: 0,
      exported_data: [],
    };
  }
  const accounts = await adapter.listAccounts();
  const accountIds = normalizeAccountIds(accounts);

  if (accountIds.length === 0) {
    return {
      account_count: 0,
      exported_data: [],
    };
  }

  const exportedJson = await adapter.exportAccounts(accountIds);
  const exportedData = parseJsonOrThrow(exportedJson, `invalid_export_json:${platform}`);
  const accountCount = Array.isArray(exportedData) ? exportedData.length : accountIds.length;

  return {
    account_count: accountCount,
    exported_data: exportedData,
  };
}

function transferRows(payload: AccountTransferPlatformPayload): unknown[] {
  const data = payload.exported_data;
  if (data == null) return [];
  if (Array.isArray(data)) return data;
  if (isRecord(data) && Array.isArray(data.accounts)) return data.accounts;
  return [data];
}

// Legacy sections may hold the same record with a different key order. Keep
// distinct records for the platform importer to resolve by its own identity rules.
function transferRowKey(row: unknown): string {
  return JSON.stringify(row, (_, value: unknown) =>
    isRecord(value)
      ? Object.fromEntries(Object.keys(value).sort().map(key => [key, value[key]]))
      : value,
  );
}

export async function buildAccountTransferBundle(purpose: 'transfer' | 'backup' = 'transfer'): Promise<AccountTransferBundle> {
  const entries: Array<readonly [PlatformId, AccountTransferPlatformPayload]> = [];
  for (const platform of CANONICAL_TRANSFER_PLATFORM_IDS) {
    const payload = await exportPlatformPayload(platform, purpose);
    entries.push([platform, payload] as const);
  }

  const platforms = entries.reduce<Record<PlatformId, AccountTransferPlatformPayload>>(
    (acc, [platform, payload]) => {
      acc[platform] = payload;
      return acc;
    },
    {} as Record<PlatformId, AccountTransferPlatformPayload>,
  );

  const accountCount = entries.reduce((sum, [, payload]) => sum + payload.account_count, 0);

  return {
    schema: ACCOUNT_TRANSFER_SCHEMA,
    version: ACCOUNT_TRANSFER_VERSION,
    exported_at: new Date().toISOString(),
    summary: {
      platform_count: CANONICAL_TRANSFER_PLATFORM_IDS.length,
      account_count: accountCount,
    },
    platforms,
  };
}

export async function exportAllAccountsTransferJson(): Promise<string> {
  const bundle = await buildAccountTransferBundle();
  return JSON.stringify(bundle, null, 2);
}

function parseAccountTransferBundle(jsonContent: string): Record<PlatformId, AccountTransferPlatformPayload> {
  const parsed = parseJsonOrThrow(jsonContent, 'invalid_json');
  if (!isRecord(parsed)) {
    throw new Error('invalid_bundle_root');
  }

  if (parsed.schema !== ACCOUNT_TRANSFER_SCHEMA) {
    throw new Error('invalid_bundle_schema');
  }

  if (parsed.version !== ACCOUNT_TRANSFER_VERSION) {
    throw new Error('invalid_bundle_version');
  }

  const rawPlatforms = parsed.platforms;
  if (!isRecord(rawPlatforms)) {
    throw new Error('invalid_bundle_platforms');
  }

  const platforms: Record<PlatformId, AccountTransferPlatformPayload> = {} as Record<
    PlatformId,
    AccountTransferPlatformPayload
  >;

  for (const platform of CANONICAL_TRANSFER_PLATFORM_IDS) {
    const resolved = resolvePlatformPayload(rawPlatforms[platform]);
    platforms[platform] =
      resolved ??
      ({
        account_count: 0,
        exported_data: [],
      } as AccountTransferPlatformPayload);
  }

  // Deduplicate legacy alias sections (e.g. antigravity_ide, trae_solo/cn/solo_cn)
  // into their canonical store slot instead of importing the same store multiple times.
  for (const [alias, canonical] of Object.entries(TRANSFER_ALIAS_TO_CANONICAL) as Array<
    [PlatformId, PlatformId]
  >) {
    const resolvedAlias = resolvePlatformPayload(rawPlatforms[alias]);
    if (!resolvedAlias) continue;
    const aliasRows = transferRows(resolvedAlias);
    if (!aliasRows.length) continue;
    const seen = new Set<string>();
    const merged = [...transferRows(platforms[canonical]), ...aliasRows].filter((row) => {
      const key = transferRowKey(row);
      if (seen.has(key)) return false;
      seen.add(key);
      return true;
    });
    platforms[canonical] = { account_count: merged.length, exported_data: merged };
  }

  return platforms;
}

// A platform can commit records on both sides of a bad row. Preserve those
// counts and the row errors for bundles and single-platform backups alike.
export async function importAccountTransferPlatform(
  platform: PlatformId,
  jsonContent: string,
): Promise<AccountTransferPlatformImportDetail> {
  const adapter = PLATFORM_ADAPTERS[platform];
  if (!adapter) throw new Error('unsupported_legacy_account_json');
  const result = await adapter.importFromJson(jsonContent);
  const accounts = Array.isArray(result) ? result : result.imported;
  let error = Array.isArray(result) ? undefined : result.failed.slice(0, 3).map((row) => {
    const label = 'index' in row ? '#' + (row.index + 1) : row.email.startsWith('#') ? row.email : '';
    return [label, row.error].filter(Boolean).join(' ');
  }).join('\n') || undefined;
  if (platform === 'codex' && Array.isArray(result)) {
    // Account-only backups do not include the provider store. Leave network
    // refresh to the account view after the selected settings are restored.
    try {
      await syncImportedCodexModelProviders(result as CodexAccount[]);
    } catch (cause) {
      error = formatCodexProviderImportError(cause, i18n.t);
    }
  }
  return { platform, imported_count: accounts.length, skipped: false, error };
}

export async function importAllAccountsFromTransferJson(
  jsonContent: string,
  options: AccountTransferImportOptions = {},
): Promise<AccountTransferImportResult> {
  const { onProgress } = options;
  const platforms = parseAccountTransferBundle(jsonContent);
  const progressDetails: AccountTransferImportProgressDetail[] = CANONICAL_TRANSFER_PLATFORM_IDS.map((platform) => {
    const payload = platforms[platform];
    return {
      platform,
      status: 'pending',
      expected_count: estimatePayloadCount(payload),
      imported_count: 0,
    };
  });

  const emitProgress = (currentPlatform: PlatformId | null) => {
    const completed = progressDetails.filter((item) =>
      item.status === 'success' || item.status === 'failed' || item.status === 'skipped',
    );
    const totalAccounts = progressDetails.reduce((sum, item) => sum + item.expected_count, 0);
    const processedAccounts = completed.reduce((sum, item) => sum + item.expected_count, 0);
    const importedAccounts = progressDetails.reduce((sum, item) => sum + item.imported_count, 0);

    onProgress?.({
      total_platforms: progressDetails.length,
      completed_platforms: completed.length,
      total_accounts: totalAccounts,
      processed_accounts: processedAccounts,
      imported_accounts: importedAccounts,
      current_platform: currentPlatform,
      details: progressDetails.map((item) => ({ ...item })),
    });
  };

  emitProgress(null);

  for (const platform of CANONICAL_TRANSFER_PLATFORM_IDS) {
    const adapter = PLATFORM_ADAPTERS[platform];
    const payload = platforms[platform];
    const data = payload.exported_data;
    const detailIndex = progressDetails.findIndex((item) => item.platform === platform);
    const detail = progressDetails[detailIndex];

    if (!adapter) {
      progressDetails[detailIndex] = {
        ...detail,
        status: 'skipped',
        imported_count: 0,
      };
      emitProgress(null);
      continue;
    }

    const isEmptyPayload =
      data == null || (Array.isArray(data) && data.length === 0);

    if (isEmptyPayload) {
      progressDetails[detailIndex] = {
        ...detail,
        status: 'skipped',
        imported_count: 0,
      };
      emitProgress(null);
      continue;
    }

    progressDetails[detailIndex] = {
      ...detail,
      status: 'running',
      error: undefined,
    };
    emitProgress(platform);

    try {
      const result = await importAccountTransferPlatform(platform, JSON.stringify(data));
      progressDetails[detailIndex] = {
        ...progressDetails[detailIndex],
        status: result.error ? 'failed' : 'success',
        imported_count: result.imported_count,
        error: result.error,
      };
      emitProgress(null);
    } catch (error) {
      progressDetails[detailIndex] = {
        ...progressDetails[detailIndex],
        status: 'failed',
        imported_count: 0,
        error: String(error).replace(/^Error:\s*/, ''),
      };
      emitProgress(null);
    }
  }

  const details: AccountTransferPlatformImportDetail[] = progressDetails.map((item) => ({
    platform: item.platform,
    imported_count: item.imported_count,
    skipped: item.status === 'skipped',
    error: item.status === 'failed' ? item.error : undefined,
  }));

  const importedCount = details.reduce((sum, item) => sum + item.imported_count, 0);
  const platformFailedCount = details.filter((item) => item.error).length;
  const platformSkippedCount = details.filter((item) => item.skipped).length;
  const platformSuccessCount = details.length - platformFailedCount - platformSkippedCount;

  return {
    imported_count: importedCount,
    platform_success_count: platformSuccessCount,
    platform_failed_count: platformFailedCount,
    platform_skipped_count: platformSkippedCount,
    details,
  };
}
