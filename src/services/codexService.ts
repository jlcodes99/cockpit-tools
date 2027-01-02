import { accountExporter } from './accountExport';
import { invoke } from '@tauri-apps/api/core';
import { discoverCodexRemoteServices } from './codexRemoteServiceDiscovery';
import { codexPathRecoveryKey, withCodexPathRecovery } from '../stores/useCodexPathRecoveryStore';
import { presentProxyEnginePrerequisite, withProxyEnginePrerequisite } from '../utils/codexProxyEnginePrerequisite';
import {
  CodexAccount,
  CodexAccountNoteUpdate,
  CodexApiModelMapping,
  CodexApiProviderMode,
  CodexAppSpeed,
  CodexAppSpeedConfig,
  CodexBatchDeleteJobStatus,
  CodexProviderWireApi,
  CodexQuickConfig,
  CodexExperimentalModelDefinition,
  CodexModelConfigImportPreview,
  CodexReasoningEffort,
  CodexQuota,
  CodexResetCreditsSnapshot,
  CodexResetCreditConfirmation,
  CodexResetRedemptionOutcome,
} from '../types/codex';
import { normalizeCodexSwitchError } from '../utils/codexSwitchAuthFailure';
import type { CodexInstanceModelRouting, InstanceLaunchMode } from '../types/instance';
import type { CodexOAuthProxyUse } from '../utils/codexOAuthReauthProxy';
import { getCachedCodexLaunchPreviewConfig, invalidatePreviewCache, rememberCodexLaunchPreviewConfig } from './codexLaunchPreviewConfigService';

export interface CodexOAuthLoginStartResponse {
  loginId: string;
  authUrl: string;
  /** 本次登录实际使用的出口；缺席表示走默认出口。 */
  proxy?: CodexOAuthProxyUse;
}

export interface CodexDeviceAuthStartResponse {
  loginId: string;
  userCode: string;
  verificationUrl: string;
  pollIntervalSeconds: number;
  proxy?: CodexOAuthProxyUse;
}

/** 列出所有 Codex 账号 */
export async function listCodexAccounts(): Promise<CodexAccount[]> {
  const accounts = await invoke<CodexAccount[]>('list_codex_accounts');
  discoverCodexRemoteServices(accounts);
  return accounts;
}

export async function getCodexAccount(accountId: string): Promise<CodexAccount | null> {
  return invoke('get_codex_account', { accountId });
}

/** 获取当前激活的 Codex 账号 */
export async function getCurrentCodexAccount(): Promise<CodexAccount | null> {
  return await invoke('get_current_codex_account');
}

export async function getCodexProfileLifetimeTokens(accountId: string): Promise<number | null> {
  return invoke('get_codex_profile_lifetime_tokens', { accountId });
}

/** 获取当前 Codex config.toml 路径 */
export async function getCodexConfigTomlPath(): Promise<string> {
  return await invoke('get_codex_config_toml_path');
}

export interface CodexStoragePaths {
  providerStorePath: string;
  configPath: string;
  authPath: string;
}

export async function getCodexStoragePaths(): Promise<CodexStoragePaths> {
  return await invoke('get_codex_storage_paths');
}

/** 打开当前 Codex config.toml */
export async function openCodexConfigToml(): Promise<void> {
  return await invoke('open_codex_config_toml');
}

/** 获取 Codex config.toml 快捷配置 */
export async function getCodexQuickConfig(): Promise<CodexQuickConfig> {
  return await invoke('get_codex_quick_config');
}

interface CodexModelInstructionsSetting {
  path: string | null;
  deferred: boolean;
}

export function getCodexModelInstructions(): Promise<CodexModelInstructionsSetting> {
  return invoke('get_codex_model_instructions');
}

export function setCodexModelInstructions(path: string | null): Promise<CodexModelInstructionsSetting> {
  return invoke('set_codex_model_instructions', { path });
}

export interface CodexSubagentDefaults {
  model: string | null;
  reasoningEffort: string | null;
}

export function getCodexSubagentDefaults(): Promise<CodexSubagentDefaults> {
  return invoke('get_codex_subagent_defaults');
}

export function setCodexSubagentDefaults(defaults: CodexSubagentDefaults): Promise<CodexSubagentDefaults> {
  return invoke('set_codex_subagent_defaults', { defaults });
}

/** 保存官方 Codex 实验性上下文管理开关。 */
export async function saveCodexContextManagement(
  experimentalMode: boolean,
): Promise<CodexQuickConfig> {
  return await invoke('save_codex_context_management', { experimentalMode });
}

/** 保存 Codex config.toml 快捷配置 */
export async function saveCodexQuickConfig(
  modelContextWindow?: number,
  autoCompactTokenLimit?: number,
  experimentalModelCatalogEnabled?: boolean,
  experimentalModelCatalogModels?: CodexExperimentalModelDefinition[],
  experimentalModelCatalogDefaultModelId?: string | null,
): Promise<CodexQuickConfig> {
  const saved = await invoke<CodexQuickConfig>('save_codex_quick_config', {
    modelContextWindow: modelContextWindow ?? null,
    autoCompactTokenLimit: autoCompactTokenLimit ?? null,
    experimentalModelCatalogEnabled: experimentalModelCatalogEnabled ?? null,
    experimentalModelCatalogModels: experimentalModelCatalogModels ?? null,
    experimentalModelCatalogDefaultModelId: experimentalModelCatalogDefaultModelId ?? null,
  });
  invalidatePreviewCache('__default__');
  return saved;
}

/** 保存 Codex 可见模型，不修改当前上下文窗口配置。 */
export async function saveCodexModelCatalog(
  experimentalModelCatalogEnabled: boolean,
  experimentalModelCatalogModels: CodexExperimentalModelDefinition[],
  experimentalModelCatalogDefaultModelId?: string | null,
): Promise<CodexQuickConfig> {
  const saved = await invoke<CodexQuickConfig>('save_codex_model_catalog', {
    experimentalModelCatalogEnabled,
    experimentalModelCatalogModels,
    experimentalModelCatalogDefaultModelId: experimentalModelCatalogDefaultModelId ?? null,
  });
  invalidatePreviewCache('__default__');
  return saved;
}

export async function getCodexBaseCatalogSource(): Promise<'downloaded' | 'cache' | 'embedded'> {
  return invoke('get_codex_base_catalog_source');
}

export async function getCodexModelReasoningEfforts(
  models: CodexExperimentalModelDefinition[],
  instanceId = '__default__',
): Promise<Record<string, CodexReasoningEffort[]>> {
  return await invoke('get_codex_model_reasoning_efforts', { models, instanceId });
}

export async function previewCodexModelConfigImport(input: {
  instanceId: string;
  jsonContent: string;
  conflictStrategy?: 'keep_existing' | 'replace';
}): Promise<CodexModelConfigImportPreview> {
  return await invoke('preview_codex_model_config_import', {
    ...input, conflictStrategy: input.conflictStrategy ?? 'keep_existing',
  });
}

export async function importCodexModelConfig(input: {
  instanceId: string;
  jsonContent: string;
  conflictStrategy?: 'keep_existing' | 'replace';
  expectedRevision: string;
}): Promise<CodexModelConfigImportPreview> {
  const result = await invoke<CodexModelConfigImportPreview>('import_codex_model_config', {
    ...input, conflictStrategy: input.conflictStrategy ?? 'keep_existing',
  });
  // A confirmed transaction can finish after its dialog closes. Update only its target cache.
  const cached = getCachedCodexLaunchPreviewConfig(input.instanceId);
  if (result.committed > 0) invalidatePreviewCache(input.instanceId);
  if (cached && result.committed > 0) {
    rememberCodexLaunchPreviewConfig(input.instanceId, {
      ...cached,
      experimental_model_catalog_models: result.models,
      experimental_model_catalog_default_model_id: result.defaultModelId,
    });
  }
  return result;
}

export async function exportCodexModelConfig(instanceId: string): Promise<string> {
  return await invoke('export_codex_model_config', { instanceId });
}

/** 获取 Codex 官方 App 速度配置 */
export async function getCodexAppSpeedConfig(): Promise<CodexAppSpeedConfig> {
  return await invoke('get_codex_app_speed_config');
}

/** 保存 Codex 官方 App 速度配置 */
export async function saveCodexAppSpeed(speed: CodexAppSpeed): Promise<CodexAppSpeedConfig> {
  return await invoke('save_codex_app_speed', { speed });
}

export async function getCodexApiServiceAppSpeedConfig(): Promise<CodexAppSpeedConfig> {
  return await invoke('get_codex_api_service_app_speed_config');
}

export async function saveCodexApiServiceAppSpeed(
  speed: CodexAppSpeed,
): Promise<CodexAppSpeedConfig> {
  return await invoke('save_codex_api_service_app_speed', { speed });
}

export async function updateCodexAccountAppSpeed(
  accountId: string,
  speed: CodexAppSpeed,
): Promise<CodexAccount> {
  return await invoke('update_codex_account_app_speed', { accountId, speed });
}

/** 刷新 Codex 账号资料（团队名/结构） */
export async function refreshCodexAccountProfile(accountId: string): Promise<CodexAccount> {
  return await invoke('refresh_codex_account_profile', { accountId });
}

/** 使用 OAuth refresh_token 手动强制获取新的 access_token/id_token。 */
export async function forceRefreshCodexTokens(accountId: string): Promise<CodexAccount> {
  return await invoke<CodexAccount>('force_refresh_codex_tokens', { accountId });
}

/** 切换 Codex 账号 */
export async function switchCodexAccount(
  accountId: string,
  options?: {
    reauthTokenGeneration?: number;
    launchAfterSwitch?: boolean;
    launchMode?: InstanceLaunchMode;
    modelRouting?: CodexInstanceModelRouting;
  },
): Promise<CodexAccount> {
  const startedAt = performance.now();
  console.info('[Codex Switch][Service] invoke switch_codex_account started', {
    accountId,
  });
  let attempted = false;
  try {
    const reportStart = (launchAfterSwitch?: boolean) => {
      window.dispatchEvent(
        new CustomEvent('codex-switch-progress', {
          detail: {
            type: 'start',
            accountId,
            stage: 'preparing',
            progress: 4,
            launchAfterSwitch,
            launchMode: options?.launchMode,
            modelRouting: options?.modelRouting,
          },
        }),
      );
      if (launchAfterSwitch === true) {
        window.dispatchEvent(
          new CustomEvent('codex:instance-launch-progress', {
            detail: {
              type: 'start',
              instanceId: '__default__',
              instanceName: '',
              isDefault: true,
              accountId,
              operation: 'switch-and-start',
              launchMode: options?.launchMode,
              modelRouting: options?.modelRouting,
              source: 'switch-service',
              progress: 4,
            },
          }),
        );
      }
    };
    const args = {
      accountId,
      autoRepairMode: null,
      pathRecoveryManaged: true,
      ...(options?.launchMode && { launchMode: options.launchMode }),
      ...(options?.modelRouting && { modelRouting: options.modelRouting }),
      reauthTokenGeneration:
        typeof options?.reauthTokenGeneration === 'number' ? options.reauthTokenGeneration : null,
      launchAfterSwitch:
        typeof options?.launchAfterSwitch === 'boolean' ? options.launchAfterSwitch : null,
    };
    let continuedWithoutDesktop = false;
    const account = await withCodexPathRecovery(
      () => {
        attempted = true;
        reportStart(options?.launchAfterSwitch);
        return invoke<CodexAccount>('switch_codex_account', args);
      },
      {
        key: codexPathRecoveryKey('switch_codex_account', args),
        withoutDesktop: options?.launchAfterSwitch === false ? undefined : async () => {
          attempted = true;
          reportStart(false);
          const result = await invoke<CodexAccount>('switch_codex_account', { ...args, launchAfterSwitch: false });
          continuedWithoutDesktop = true;
          return result;
        },
      },
    );
    if (attempted) {
      window.dispatchEvent(
        new CustomEvent('codex-switch-progress', {
          detail: {
            type: 'complete',
            accountId,
            stage: 'completed',
            progress: 100,
          },
        }),
      );
      if (options?.launchAfterSwitch === true) {
        window.dispatchEvent(
          new CustomEvent('codex:instance-launch-progress', {
            detail: {
              type: continuedWithoutDesktop ? 'cancelled' : 'complete',
              instanceId: '__default__',
              instanceName: '',
              isDefault: true,
              accountId,
              operation: 'switch-and-start',
              progress: 100,
            },
          }),
        );
      }
    }
    return account;
  } catch (error) {
    presentProxyEnginePrerequisite(error);
    if (String(error).includes('CODEX_START_CANCELLED')) {
      if (!attempted) throw error;
      const cancelledPayload = {
        type: 'cancelled' as const,
        accountId,
        error: 'CODEX_START_CANCELLED',
        cancelled: true,
      };
      window.dispatchEvent(new CustomEvent('codex-switch-progress', { detail: cancelledPayload }));
      if (options?.launchAfterSwitch === true) {
        window.dispatchEvent(
          new CustomEvent('codex:instance-launch-progress', {
            detail: {
              ...cancelledPayload,
              instanceId: '__default__',
              instanceName: '',
              isDefault: true,
              operation: 'switch-and-start',
            },
          }),
        );
      }
      throw error;
    }
    const normalizedError = normalizeCodexSwitchError(error);
    if (!attempted) throw normalizedError;
    window.dispatchEvent(
      new CustomEvent('codex-switch-progress', {
        detail: {
          type: 'error',
          accountId,
          error: normalizedError.message,
          authFailure: normalizedError.authFailure,
        },
      }),
    );
    if (options?.launchAfterSwitch === true) {
      window.dispatchEvent(
        new CustomEvent('codex:instance-launch-progress', {
          detail: {
            type: 'error',
            instanceId: '__default__',
            instanceName: '',
            isDefault: true,
            accountId,
            operation: 'switch-and-start',
            launchMode: options?.launchMode,
            modelRouting: options?.modelRouting,
            error: normalizedError.message,
            authFailure: normalizedError.authFailure,
            canRetry: true,
          },
        }),
      );
    }
    throw normalizedError;
  } finally {
    console.info('[Codex Switch][Service] invoke switch_codex_account finished', {
      accountId,
      elapsedMs: Math.round(performance.now() - startedAt),
    });
  }
}

/** 删除 Codex 账号 */
export async function deleteCodexAccount(accountId: string): Promise<void> {
  return await invoke('delete_codex_account', { accountId });
}

/** 批量删除 Codex 账号 */
export async function deleteCodexAccounts(accountIds: string[]): Promise<void> {
  return await invoke('delete_codex_accounts', { accountIds });
}

export async function startCodexBatchDelete(
  accountIds: string[],
): Promise<CodexBatchDeleteJobStatus> {
  return await invoke('start_codex_batch_delete', { accountIds });
}

export async function getCodexBatchDelete(jobId: string): Promise<CodexBatchDeleteJobStatus> {
  return await invoke('get_codex_batch_delete', { jobId });
}

export async function resumeCodexBatchDelete(jobId: string): Promise<CodexBatchDeleteJobStatus> {
  return await invoke('resume_codex_batch_delete', { jobId });
}

export async function pauseCodexBatchDelete(jobId: string): Promise<CodexBatchDeleteJobStatus> {
  return await invoke('pause_codex_batch_delete', { jobId });
}

export async function retryFailedCodexBatchDelete(
  jobId: string,
): Promise<CodexBatchDeleteJobStatus> {
  return await invoke('retry_failed_codex_batch_delete', { jobId });
}

export async function clearCodexBatchDelete(jobId: string): Promise<void> {
  return await invoke('clear_codex_batch_delete', { jobId });
}

/** A resource selection contains IDs only. Its binding is built in the host. */
export type CodexImportProxy = string | {
  sourceId: string;
  itemId: string;
  groupId: string | null;
  selections: Record<string, string>;
};

/** 导入 named Codex access token（personal access token / at-*）账号 */
export async function importCodexAccessTokenAccount(
  name: string,
  accessToken: string,
  proxyUrl?: CodexImportProxy | null,
): Promise<CodexAccount> {
  return await invoke('import_codex_access_token_account', {
    name,
    accessToken,
    proxyUrl: proxyUrl ?? null,
  });
}

/**
 * 从官方 Codex 本机凭据存储导入账号。
 *
 * `instanceId` 省略或为 `null` 时读取默认实例；传入多开实例 ID 时读取该实例的
 * profile 目录（官方客户端按 `CODEX_HOME` 分别落盘凭据）。
 */
export async function importCodexFromLocal(
  instanceId?: string | null,
  proxyUrl?: CodexImportProxy | null,
): Promise<CodexAccount> {
  return await invoke('import_codex_from_local', { instanceId: instanceId ?? null, proxyUrl: proxyUrl ?? null });
}

/** 从 JSON 字符串导入账号 */
export async function importCodexFromJson(
  jsonContent: string,
  proxyUrl?: CodexImportProxy | null,
): Promise<CodexAccount[]> {
  return await invoke('import_codex_from_json', { jsonContent, proxyUrl: proxyUrl ?? null });
}

/** 导出 Codex 账号 */
export const exportCodexAccounts = accountExporter('export_codex_accounts');

export interface CodexFileImportResult {
  imported: CodexAccount[];
  failed: { email: string; error: string }[];
}

/** 从本地文件导入 Codex 账号 */
export async function importCodexFromFiles(filePaths: string[]): Promise<CodexFileImportResult> {
  return await invoke('import_codex_from_files', { filePaths });
}

export interface CodexBatchImportStartResult {
  sessionId: string;
}

export interface CodexBatchImportProgress {
  sessionId: string;
  phase: string;
  checkQuota: boolean;
  current: number;
  total: number;
  success: number;
  failed: number;
  quotaFailed: number;
  existing: number;
  currentLabel?: string | null;
}

export interface CodexBatchImportItem {
  itemId: string;
  source: string;
  label: string;
  accountId?: string | null;
  email?: string | null;
  accountType: string;
  provider?: string | null;
  quotaStatus: string;
  quotaError?: string | null;
  quotaWindows?: Array<{
    kind: "hourly" | "weekly" | "relay";
    percentage: number;
    windowMinutes?: number | null;
  }>;
  status: string;
  error?: string | null;
  defaultSelected: boolean;
  selectable: boolean;
  existing: boolean;
}

export interface CodexBatchImportPreview {
  sessionId: string;
  status: string;
  checkQuota: boolean;
  total: number;
  items: CodexBatchImportItem[];
}

export interface CodexBatchImportConfirmResult {
  imported: CodexAccount[];
  failed: { email: string; error: string }[];
  tagFailures: { email: string; error: string }[];
  cancelled: boolean;
  processed: number;
  total: number;
}

export async function startCodexBatchImportFromFiles(
  filePaths: string[],
  checkQuota = false,
): Promise<CodexBatchImportStartResult> {
  return await invoke('start_codex_batch_import_from_files', {
    filePaths,
    checkQuota,
  });
}

export async function cancelCodexBatchImport(sessionId: string): Promise<void> {
  return await invoke('cancel_codex_batch_import', { sessionId });
}

export async function resumeCodexBatchImport(sessionId: string): Promise<void> {
  return await invoke('resume_codex_batch_import', { sessionId });
}

export async function getCodexBatchImportPreview(
  sessionId: string,
): Promise<CodexBatchImportPreview> {
  return await invoke('get_codex_batch_import_preview', { sessionId });
}

export async function confirmCodexBatchImport(
  sessionId: string,
  itemIds: string[],
  tags: string[],
): Promise<CodexBatchImportConfirmResult> {
  return await invoke('confirm_codex_batch_import', { sessionId, itemIds, tags });
}

/** 刷新单个账号配额 */
export async function refreshCodexQuota(accountId: string): Promise<CodexQuota> {
  return await invoke('refresh_codex_quota', { accountId });
}

/** 获取 Codex 主动重置次数明细 */
export async function getCodexResetCredits(accountId: string): Promise<CodexResetCreditsSnapshot> {
  return await invoke('get_codex_reset_credits', { accountId });
}

/** 消耗一次 Codex 主动重置次数 */
export async function getCodexResetCreditConfirmation(accountId: string): Promise<CodexResetCreditConfirmation> {
  return await invoke('get_codex_reset_credit_confirmation', { accountId });
}

export async function consumeCodexResetCredit(accountId: string, creditId: string): Promise<CodexResetRedemptionOutcome> {
  return await invoke('consume_codex_reset_credit', { accountId, creditId });
}

/** 强制刷新单个账号的订阅信息 */
export async function refreshCodexSubscriptionInfo(accountId: string): Promise<CodexAccount> {
  return await invoke('refresh_codex_subscription_info', { accountId });
}

/** 刷新所有账号配额 */
export async function refreshAllCodexQuotas(): Promise<number> {
  return await invoke('refresh_all_codex_quotas');
}

/** 按 ID 列表限流并发刷新配额（分组/本地访问批量）；后端统一限流并只做一次 tray 更新 */
export async function refreshCodexQuotasBatch(
  accountIds: string[],
  options?: { respectGroupQuotaRefresh?: boolean; background?: boolean },
): Promise<number> {
  return await invoke('refresh_codex_quotas_batch', {
    accountIds,
    // 缺省 true：遵守分组「额度刷新」开关；显式刷新分组时传 false
    respectGroupQuotaRefresh: options?.respectGroupQuotaRefresh ?? true,
    background: options?.background ?? false,
  });
}

export function supportsCodexOAuthBrowserProxy(): Promise<boolean> {
  return invoke('codex_oauth_browser_proxy_supported');
}

/** 新 OAuth 流程：开始登录 */
/** `reauthAccountId` 仅在未显式提供 `proxyUrl` 时用于解析该账号的生效出口。 */
export async function startCodexOAuthLogin(
  proxyUrl?: string,
  reauthAccountId?: string,
  queued = false,
): Promise<CodexOAuthLoginStartResponse> {
  return await invoke('codex_oauth_login_start', {
    queued,
    proxyUrl: proxyUrl ?? null,
    reauthAccountId: reauthAccountId ?? null,
  });
}

export function openCodexOAuthBrowser(loginId: string, browserId: string): Promise<void> {
  return invoke('codex_oauth_open_browser', { loginId, browserId });
}

/** 官方 Codex device-auth 流程：返回设备码并在后端轮询授权结果 */
export async function startCodexDeviceAuth(
  proxyUrl?: string,
  reauthAccountId?: string,
): Promise<CodexDeviceAuthStartResponse> {
  return await invoke('codex_oauth_device_auth_start', {
    proxyUrl: proxyUrl ?? null,
    reauthAccountId: reauthAccountId ?? null,
  });
}

/** 在内置无痕 WebView 中打开当前 Codex OAuth 授权地址 */
export async function openCodexOAuthIncognitoWindow(authUrl: string): Promise<void> {
  await invoke('codex_oauth_open_incognito_window', { authUrl });
}

/** 使用系统浏览器无痕模式打开 Codex OAuth 授权地址 */
export async function openCodexOAuthIncognitoBrowser(authUrl: string): Promise<void> {
  await invoke('codex_oauth_open_incognito_browser', { authUrl });
}

/** 新 OAuth 流程：完成登录 */
export async function completeCodexOAuthLogin(
  loginId: string,
  reauthAccountId?: string | null,
): Promise<CodexAccount> {
  return await invoke('codex_oauth_login_completed', {
    loginId,
    reauthAccountId: reauthAccountId ?? null,
  });
}

/** 新 OAuth 流程：取消登录 */
export type OAuthCancelSource = 'modal_closed' | 'tab_changed' | 'proxy_changed' | 'stale_start'
  | 'unmount' | 'device_start' | 'stale_device' | 'device_cancel' | 'queue';

export async function cancelCodexOAuthLogin(loginId?: string, source?: OAuthCancelSource): Promise<void> {
  return await invoke('codex_oauth_login_cancel', { loginId: loginId ?? null, source });
}

/** 新 OAuth 流程：手动提交回调链接 */
export async function submitCodexOAuthCallbackUrl(
  loginId: string,
  callbackUrl: string,
): Promise<void> {
  return await invoke('codex_oauth_submit_callback_url', {
    loginId,
    callbackUrl,
  });
}

/** 通过 Token 添加账号 */
export async function addCodexAccountWithToken(
  idToken: string,
  accessToken: string,
  refreshToken?: string,
): Promise<CodexAccount> {
  return await invoke('add_codex_account_with_token', {
    idToken,
    accessToken,
    refreshToken: refreshToken ?? null,
  });
}

/** 通过 API Key 添加账号 */
export async function addCodexAccountWithApiKey(
  apiKey: string,
  apiBaseUrl?: string,
  apiProviderMode?: CodexApiProviderMode,
  apiProviderId?: string,
  apiProviderName?: string,
  apiModelCatalog?: string[],
  apiSupportsVision?: boolean,
  apiModelVisionSupport?: Record<string, boolean>,
  apiVisionRoutingModel?: string,
  accountName?: string,
  apiWireApi?: CodexProviderWireApi,
  apiSupportsWebsockets?: boolean,
  apiSyncModelCatalogToCodex?: boolean,
  apiModelContextWindows?: Record<string, number>,
  apiAuthScheme?: "x-api-key" | "bearer",
  apiResponsesTools?: CodexAccount["api_responses_tools"],
  apiModelAudioSupport?: Record<string, boolean>,
): Promise<CodexAccount> {
  return await invoke('add_codex_account_with_api_key', {
    apiKey,
    apiBaseUrl: apiBaseUrl ?? null,
    apiProviderMode: apiProviderMode ?? null,
    apiProviderId: apiProviderId ?? null,
    apiProviderName: apiProviderName ?? null,
    apiModelCatalog: apiModelCatalog ?? null,
    apiSyncModelCatalogToCodex: apiSyncModelCatalogToCodex ?? null,
    apiWireApi: apiWireApi ?? null,
    apiAuthScheme: apiAuthScheme ?? null,
    apiResponsesTools: apiResponsesTools ?? null,
    apiModelAudioSupport: apiModelAudioSupport ?? null,
    apiSupportsWebsockets: apiSupportsWebsockets ?? false,
    apiSupportsVision: apiSupportsVision ?? false,
    apiModelVisionSupport: apiModelVisionSupport ?? {},
    apiVisionRoutingModel: apiVisionRoutingModel ?? null,
    accountName: accountName ?? null,
    apiModelContextWindows: apiModelContextWindows ?? null,
  });
}

export async function updateCodexAccountName(
  accountId: string,
  name: string,
): Promise<CodexAccount> {
  return await invoke('update_codex_account_name', { accountId, name });
}

/**
 * 通过 Grok 平台账号添加 Codex 供应商账号。
 *
 * 账号本身不保存上游 API Key：运行态使用绑定的 Grok 账号 OAuth 令牌，
 * 并由 Grok 账号的模型目录决定客户端可见模型。
 */
export async function addCodexAccountFromGrok(
  grokAccountId: string,
  options?: {
    apiModelCatalog?: string[] | null;
    accountName?: string | null;
  },
): Promise<CodexAccount> {
  return await invoke('add_codex_account_from_grok', {
    grokAccountId,
    apiModelCatalog: options?.apiModelCatalog ?? null,
    accountName: options?.accountName ?? null,
  });
}

export async function addCodexAccountFromZcode(
  zcodeAccountId: string,
  accountName?: string | null,
): Promise<CodexAccount> {
  return await invoke('add_codex_account_from_zcode', {
    zcodeAccountId,
    accountName: accountName ?? null,
  });
}

export async function updateCodexApiKeyCredentials(
  accountId: string,
  apiKey: string,
  apiBaseUrl?: string,
  apiProviderMode?: CodexApiProviderMode,
  apiProviderId?: string,
  apiProviderName?: string,
  apiModelCatalog?: string[],
  apiSupportsVision?: boolean,
  apiModelVisionSupport?: Record<string, boolean>,
  apiVisionRoutingModel?: string,
  apiWireApi?: CodexProviderWireApi,
  apiSupportsWebsockets?: boolean,
  apiSyncModelCatalogToCodex?: boolean,
  accountName?: string,
  apiModelContextWindows?: Record<string, number>,
  apiAuthScheme?: "x-api-key" | "bearer",
  apiResponsesTools?: CodexAccount["api_responses_tools"],
  apiModelAudioSupport?: Record<string, boolean>,
): Promise<CodexAccount> {
  return await invoke('update_codex_api_key_credentials', {
    accountId,
    apiKey,
    apiBaseUrl: apiBaseUrl ?? null,
    apiProviderMode: apiProviderMode ?? null,
    apiProviderId: apiProviderId ?? null,
    apiProviderName: apiProviderName ?? null,
    apiModelCatalog: apiModelCatalog ?? null,
    apiSyncModelCatalogToCodex: apiSyncModelCatalogToCodex ?? null,
    apiWireApi: apiWireApi ?? null,
    apiAuthScheme: apiAuthScheme ?? null,
    apiResponsesTools: apiResponsesTools ?? null,
    apiModelAudioSupport: apiModelAudioSupport ?? null,
    apiSupportsWebsockets: apiSupportsWebsockets ?? false,
    apiSupportsVision: apiSupportsVision ?? false,
    apiModelVisionSupport: apiModelVisionSupport ?? {},
    apiVisionRoutingModel: apiVisionRoutingModel ?? null,
    accountName: accountName ?? null,
    apiModelContextWindows: apiModelContextWindows ?? null,
  });
}

export async function syncCodexApiKeyProviderAccounts(input: {
  accountIds: string[];
  apiBaseUrl: string;
  apiProviderMode: CodexApiProviderMode;
  apiProviderId: string;
  apiProviderName: string;
  apiModelCatalog?: string[];
  apiModelContextWindows?: Record<string, number>;
  apiWireApi: CodexProviderWireApi;
  apiAuthScheme?: "x-api-key" | "bearer";
  apiResponsesTools?: CodexAccount["api_responses_tools"];
  apiSupportsWebsockets: boolean;
  apiSupportsVision: boolean;
  apiModelVisionSupport: Record<string, boolean>;
  apiModelAudioSupport?: Record<string, boolean>;
  apiVisionRoutingModel?: string;
}): Promise<number> {
  return await invoke('sync_codex_api_key_provider_accounts', {
    accountIds: input.accountIds,
    apiBaseUrl: input.apiBaseUrl,
    apiProviderMode: input.apiProviderMode,
    apiProviderId: input.apiProviderId,
    apiProviderName: input.apiProviderName,
    apiModelCatalog: input.apiModelCatalog ?? null,
    apiModelContextWindows: input.apiModelContextWindows ?? null,
    apiWireApi: input.apiWireApi,
    apiAuthScheme: input.apiAuthScheme ?? null,
    apiResponsesTools: input.apiResponsesTools ?? null,
    apiSupportsWebsockets: input.apiSupportsWebsockets,
    apiSupportsVision: input.apiSupportsVision,
    apiModelVisionSupport: input.apiModelVisionSupport,
    apiModelAudioSupport: input.apiModelAudioSupport ?? null,
    apiVisionRoutingModel: input.apiVisionRoutingModel ?? null,
  });
}

export async function updateCodexApiKeyBoundOAuthAccount(
  accountId: string,
  boundOauthAccountId: string | null,
): Promise<CodexAccount> {
  return await invoke('update_codex_api_key_bound_oauth_account', {
    accountId,
    boundOauthAccountId,
  });
}

/** 检查 Codex OAuth 端口是否被占用 */
export async function isCodexOAuthPortInUse(): Promise<boolean> {
  return await invoke('is_codex_oauth_port_in_use');
}

/** 关闭占用 Codex OAuth 端口的进程 */
export async function closeCodexOAuthPort(): Promise<number> {
  return await invoke('close_codex_oauth_port');
}

export async function updateCodexAccountTags(
  accountId: string,
  tags: string[],
): Promise<CodexAccount> {
  return await invoke('update_codex_account_tags', { accountId, tags });
}

export async function updateCodexAccountPinned(
  accountId: string,
  pinned: boolean,
): Promise<CodexAccount> {
  return await invoke('update_codex_account_pinned', { accountId, pinned });
}

export async function updateCodexAccountFrozen(
  accountId: string,
  frozen: boolean,
): Promise<CodexAccount> {
  return await invoke('update_codex_account_frozen', { accountId, frozen });
}

export async function updateCodexAccountEgressProxy(
  accountId: string,
  egressProxyUrl: string | null,
  disabled = false,
): Promise<CodexAccount> {
  const request = invoke<CodexAccount>('update_codex_account_egress_proxy', {
    accountId,
    egressProxyUrl,
    disabled,
  });
  return egressProxyUrl ? withProxyEnginePrerequisite(request) : request;
}


export async function updateCodexAccountInstanceAccess(
  accountId: string,
  accessMode?: string | null,
  startupModel?: string | null,
  imageGenerationAccountIds?: string[] | null,
  imageGenerationAccountModels?: Record<string, string> | null,
): Promise<CodexAccount> {
  return await invoke('update_codex_account_instance_access', {
    accountId,
    accessMode: accessMode ?? null,
    startupModel: startupModel ?? null,
    imageGenerationAccountIds: imageGenerationAccountIds ?? null,
    imageGenerationAccountModels: imageGenerationAccountModels ?? null,
  });
}

export async function updateCodexAccountApiModelMappings(
  accountId: string,
  mappings: CodexApiModelMapping[],
  apiModelContextWindows?: Record<string, number>,
): Promise<CodexAccount> {
  return await invoke('update_codex_account_api_model_mappings', {
    accountId,
    mappings,
    apiModelContextWindows: apiModelContextWindows ?? null,
  });
}

export async function updateCodexAccountNote(
  accountId: string,
  update: string | CodexAccountNoteUpdate,
): Promise<CodexAccount> {
  const payload = typeof update === 'string' ? { note: update } : update;
  return await invoke('update_codex_account_note', { accountId, ...payload });
}

export async function createPendingCodexOAuthAccount(
  email: string,
  update: CodexAccountNoteUpdate,
): Promise<CodexAccount> {
  return await invoke('create_pending_codex_oauth_account', {
    email,
    ...update,
  });
}

export interface CodexMailPreviewFetchResult {
  status: number;
  contentType?: string | null;
  body: string;
  truncated: boolean;
}

export async function fetchCodexAccountNoteMailUrl(
  mailUrl: string,
): Promise<CodexMailPreviewFetchResult> {
  return await invoke('fetch_codex_account_note_mail_url', { mailUrl });
}

export async function restoreCodexActiveTakeoverIfEnabled(): Promise<boolean> {
  try {
    return await invoke<boolean>('restore_codex_active_takeover_if_enabled');
  } catch (e) {
    console.warn('[Codex Auto-Restore] 恢复代理接管失败:', e);
    return false;
  }
}
