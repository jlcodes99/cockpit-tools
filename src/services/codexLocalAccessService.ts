import { invoke } from "@tauri-apps/api/core";
import { emitAccountsChanged } from "../utils/accountSyncEvents";
import { parseCodexSwitchAuthFailure } from "../utils/codexSwitchAuthFailure";
import { CODEX_PATH_RECOVERY_CANCELLED, codexPathRecoveryKey, withCodexPathRecovery } from "../stores/useCodexPathRecoveryStore";
import type {
  CodexLocalAccessChatMessage,
  CodexLocalAccessChatResult,
  CodexLocalAccessCustomRoutingRule,
  CodexLocalAccessAccountModelRule,
  CodexLocalAccessAppendAccountsResult,
  CodexLocalAccessClientBaseUrlHost,
  CodexLocalAccessModelAlias,
  CodexLocalAccessAccountWindowQuery,
  CodexLocalAccessAccountWindowStats,
  CodexLocalAccessModelPricing,
  CodexLocalAccessOAuthQuotaReserve,
  CodexLocalAccessQuotaFloors,
  CodexLocalAccessPortCleanupResult,
  CodexLocalAccessRequestLogQuery,
  CodexLocalAccessRequestDetail,
  CodexLocalAccessRoutingStrategy,
  CodexLocalAccessScope,
  CodexLocalAccessState,
  CodexLocalAccessMemberSaveResult,
  CodexLocalAccessStatsWindow,
  CodexLocalAccessTestResult,
  CodexLocalAccessTimeoutPreset,
  CodexLocalAccessTimeouts,
  CodexLocalAccessUsageEventPage,
  CodexLocalAccessImageGenerationPolicy,
  CodexInstanceGatewayView,
} from "../types/codexLocalAccess";

export interface CodexClaudeCodeSettingsPreview {
  path: string;
  revision: string;
  changes: Record<string, string | null>;
  changed: boolean;
}

export function previewCodexClaudeCodeSettings(keyId: string): Promise<CodexClaudeCodeSettingsPreview> {
  return invoke("codex_local_access_preview_claude_code_settings", { keyId });
}

export function applyCodexClaudeCodeSettings(keyId: string, revision: string): Promise<void> {
  return invoke("codex_local_access_apply_claude_code_settings", { keyId, revision });
}

export function restoreCodexClaudeCodeSettings(): Promise<void> {
  return invoke("codex_local_access_restore_claude_code_settings");
}

export interface CodexServiceOverview {
  accessScope: CodexLocalAccessScope;
  configured: boolean;
  enabled: boolean;
  running: boolean;
  memberCount: number;
}

export function getCodexServiceOverview(): Promise<CodexServiceOverview> {
  return invoke("codex_local_access_get_overview");
}

export function isCodexApiServiceCurrent(): Promise<boolean> {
  return invoke("codex_local_access_is_current");
}

export async function getCodexLocalAccessState(): Promise<CodexLocalAccessState> {
  return await invoke("codex_local_access_get_state");
}

interface CodexModelDataRefreshReport {
  modelsUpdated: boolean;
  pricesUpdated: boolean;
  modelError: string | null;
  priceError: string | null;
  workbuddyError?: string | null;
}

export async function refreshCodexModelData(): Promise<CodexModelDataRefreshReport> {
  const result = await invoke<CodexModelDataRefreshReport>("codex_local_access_refresh_model_data");
  // Some providers can succeed even when another fails. Reload the saved
  // directories in either case instead of leaving the account editor stale.
  await emitAccountsChanged({ platformId: "codex", reason: "model-catalog-refresh" });
  return result;
}

export async function saveCodexLocalAccessAccounts(
  accountIds: string[],
  backupAccountIds?: string[],
  preferredAccountIds?: string[],
  sessionAffinity?: boolean,
  sessionAffinityTtlMs?: number,
  imageGenerationAccountPolicies?: Record<string, CodexLocalAccessImageGenerationPolicy>,
  officialAccountBindings?: Record<string, string>,
  sessionIdentityMappingEnabled?: boolean,
  switchNoticeMode?: import("../types/codexLocalAccess").SwitchNoticeMode,
  chatClientToolSearch?: boolean,
  chatSkipOldReasoning?: boolean,
): Promise<CodexLocalAccessMemberSaveResult> {
  return await invoke("codex_local_access_save_accounts", {
    accountIds,
    backupAccountIds: backupAccountIds ?? null,
    preferredAccountIds: preferredAccountIds ?? null,
    sessionAffinity: sessionAffinity ?? null,
    sessionAffinityTtlMs: sessionAffinityTtlMs ?? null,
    imageGenerationAccountPolicies: imageGenerationAccountPolicies ?? null,
    officialAccountBindings: officialAccountBindings ?? null,
    sessionIdentityMappingEnabled: sessionIdentityMappingEnabled ?? null,
    switchNoticeMode: switchNoticeMode ?? null,
    chatClientToolSearch: chatClientToolSearch ?? null,
    chatSkipOldReasoning: chatSkipOldReasoning ?? null,
  });
}

export async function appendCodexLocalAccessAccounts(
  accountIds: string[],
): Promise<CodexLocalAccessAppendAccountsResult> {
  return await invoke("codex_local_access_append_accounts", { accountIds });
}

export async function removeCodexLocalAccessAccount(
  accountId: string,
): Promise<CodexLocalAccessState> {
  return await invoke("codex_local_access_remove_account", { accountId });
}

/** Atomically remove one or more endpoints from the API service pool and named pools without deleting account records. */
export async function removeCodexLocalAccessAccounts(accountIds: string[]): Promise<CodexLocalAccessState> {
  const uniqueIds = Array.from(new Set(accountIds.map((id) => id.trim()).filter(Boolean)));
  if (uniqueIds.length === 0) return getCodexLocalAccessState();
  return await invoke("codex_local_access_remove_accounts", { accountIds: uniqueIds });
}

export async function updateCodexLocalAccessAutoRemoveReauthAccounts(
  enabled: boolean,
): Promise<CodexLocalAccessState> {
  return await invoke("codex_local_access_update_auto_remove_reauth_accounts", { enabled });
}

export async function recoverCodexLocalAccessAccounts(
  accountIds: string[],
): Promise<CodexLocalAccessState> {
  return await invoke("codex_local_access_recover_accounts", { accountIds });
}

/** Remove only this diagnostic; false means a newer failure must remain visible. */
export async function clearCodexLocalAccessPoolFailure(
  apiKeyId: string,
  lastFailureAt: number,
): Promise<boolean> {
  return await invoke("codex_local_access_clear_pool_failure", {
    apiKeyId,
    lastFailureAt,
  });
}

export async function rotateCodexLocalAccessApiKey(): Promise<CodexLocalAccessState> {
  return await invoke("codex_local_access_rotate_api_key");
}

export async function updateCodexLocalAccessBoundOAuthAccount(
  boundOauthAccountId: string | null,
  boundOauthQuotaReserve: CodexLocalAccessOAuthQuotaReserve | null = null,
): Promise<CodexLocalAccessState> {
  return await invoke("codex_local_access_update_bound_oauth_account", {
    boundOauthAccountId,
    boundOauthQuotaReserve,
  });
}

export async function clearCodexLocalAccessStats(): Promise<CodexLocalAccessState> {
  return await invoke("codex_local_access_clear_stats");
}

export async function listCodexInstanceGateways(): Promise<
  CodexInstanceGatewayView[]
> {
  return await invoke("codex_list_instance_gateways");
}

/** 停止某个实例网关；混合模型路由网关会同时关闭该实例的路由（渠道配置保留）。 */
export async function stopCodexInstanceGateway(
  instanceId: string,
  kind: string,
): Promise<void> {
  await invoke("codex_stop_instance_gateway", { instanceId, kind });
}

/** 重新启动某个实例网关。 */
export async function restartCodexInstanceGateway(
  instanceId: string,
  kind: string,
): Promise<void> {
  await invoke("codex_restart_instance_gateway", { instanceId, kind });
}

export async function queryCodexLocalAccessRequestLogs(
  query: CodexLocalAccessRequestLogQuery,
): Promise<CodexLocalAccessUsageEventPage> {
  return await invoke("codex_local_access_query_request_logs", {
    page: query.page,
    pageSize: query.pageSize,
    statsRange: query.statsRange ?? null,
    startAt: query.startAt ?? null,
    endAt: query.endAt ?? null,
    modelQuery: query.modelQuery ?? null,
    accountQuery: query.accountQuery ?? null,
    accountNameMatches: query.accountNameMatches ?? null,
    accountId: query.accountId ?? null,
    accountIds: query.accountIds ?? null,
    apiKeyId: query.apiKeyId ?? null,
    apiKeyQuery: query.apiKeyQuery ?? null,
    instanceQuery: query.instanceQuery ?? null,
    sourceKind: query.sourceKind ?? null,
    peerIp: query.peerIp?.trim() || null,
    sessionQuery: query.sessionQuery?.trim() || null,
    gatewayMode: query.gatewayMode ?? null,
    requestKind: query.requestKind ?? null,
    success: query.success ?? null,
    errorCategory: query.errorCategory ?? null,
    minTotalTokens: query.minTotalTokens ?? null,
  });
}

export interface CodexMonthlyTokenAlertStatus {
  threshold: number | null;
  used: number;
}

export function getCodexMonthlyTokenAlert(keyId: string, threshold?: number): Promise<CodexMonthlyTokenAlertStatus> {
  return invoke("codex_local_access_monthly_token_alert", { keyId, threshold: threshold ?? null });
}

export async function queryCodexLocalAccessStats(
  startAt: number,
  endAt: number,
): Promise<CodexLocalAccessStatsWindow> {
  return await invoke("codex_local_access_query_stats", { startAt, endAt });
}

export async function getCodexLocalAccessRequestDetail(
  requestId: string,
): Promise<CodexLocalAccessRequestDetail | null> {
  return await invoke("codex_local_access_get_request_detail", { requestId });
}

export async function clearCodexLocalAccessRequestAffinity(requestId: string, sequence: number): Promise<void> {
  return await invoke("codex_local_access_clear_request_affinity", { requestId, sequence });
}

export async function getCodexLocalAccessRequestPayloadLogging(): Promise<boolean> {
  return await invoke("codex_local_access_get_request_payload_logging");
}

export async function getCodexLocalAccessRequestPayloadLoggingStatus(): Promise<{ pending: boolean; error?: string | null }> {
  return await invoke("codex_local_access_get_request_payload_logging_status");
}

export async function updateCodexLocalAccessRequestPayloadLogging(
  enabled: boolean,
): Promise<CodexLocalAccessState> {
  return await invoke("codex_local_access_update_request_payload_logging", { enabled });
}

export async function clearCodexLocalAccessRequestPayloads(): Promise<number> {
  return await invoke("codex_local_access_clear_request_payloads");
}

export async function queryCodexLocalAccessAccountWindowStats(
  queries: CodexLocalAccessAccountWindowQuery[],
): Promise<CodexLocalAccessAccountWindowStats[]> {
  return await invoke("codex_local_access_query_account_window_stats", {
    queries,
  });
}

export async function prepareCodexLocalAccessForRestart(): Promise<CodexLocalAccessState> {
  return await invoke("codex_local_access_prepare_restart");
}

export async function restartCodexLocalAccessSidecar(): Promise<CodexLocalAccessState> {
  const state = await invoke<CodexLocalAccessState>("codex_local_access_restart_sidecar");
  return state;
}

export async function killCodexLocalAccessPort(): Promise<CodexLocalAccessPortCleanupResult> {
  return await invoke("codex_local_access_kill_port");
}

export async function changeCodexLocalAccessToRandomPort(): Promise<CodexLocalAccessState> {
  return await invoke("codex_local_access_change_random_port");
}

export async function updateCodexLocalAccessPort(
  port: number,
): Promise<CodexLocalAccessState> {
  return await invoke("codex_local_access_update_port", { port });
}

export async function updateCodexLocalAccessRoutingStrategy(
  strategy: CodexLocalAccessRoutingStrategy,
): Promise<CodexLocalAccessState> {
  return await invoke("codex_local_access_update_routing_strategy", {
    strategy,
  });
}

export async function updateCodexLocalAccessCustomRouting(
  rules: CodexLocalAccessCustomRoutingRule[],
): Promise<CodexLocalAccessState> {
  return await invoke("codex_local_access_update_custom_routing", { rules });
}

export async function updateCodexLocalAccessAccountModelRules(
  rules: CodexLocalAccessAccountModelRule[],
): Promise<CodexLocalAccessState> {
  return await invoke("codex_local_access_update_account_model_rules", {
    rules,
  });
}

export function updateCodexLocalAccessAccountQuotaFloor(
  accountId: string,
  floors: CodexLocalAccessQuotaFloors,
): Promise<CodexLocalAccessState> {
  return invoke("codex_local_access_update_account_quota_floor", { accountId, floors });
}

export function updateCodexLocalAccessAccountSpeed(
  accountId: string,
  speed: 'standard' | 'fast' | 'ultrafast' | null,
): Promise<CodexLocalAccessState> {
  return invoke("codex_local_access_update_account_speed", { accountId, speed });
}

export function updateCodexLocalAccessAccountConcurrencyLimit(
  accountId: string,
  maxConcurrency: number | null,
): Promise<CodexLocalAccessState> {
  return invoke("codex_local_access_update_account_concurrency_limit", { accountId, maxConcurrency });
}

export interface CodexModelRulesPatch {
  modelAliases?: CodexLocalAccessModelAlias[];
  excludedModels?: string[];
  /** Omit to keep the existing choice, or send "" to follow the conversation. */
  compactionModel?: string;
}

export function updateCodexLocalAccessModelRules(
  patch: CodexModelRulesPatch,
): Promise<CodexLocalAccessState> {
  return invoke("codex_local_access_update_model_rules", { ...patch });
}

export async function updateCodexLocalAccessModelPricings(
  modelPricings: CodexLocalAccessModelPricing[],
): Promise<CodexLocalAccessState> {
  return await invoke("codex_local_access_update_model_pricings", {
    modelPricings,
  });
}

export async function repriceCodexLocalAccessRequestLogs(): Promise<CodexLocalAccessState> {
  return await invoke("codex_local_access_reprice_request_logs");
}

export async function updateCodexLocalAccessRoutingOptions(payload: {
  sessionIdentityMappingEnabled: boolean;
  sessionAffinity: boolean;
  sessionAffinityTtlMs: number;
  responsesWebsocketsEnabled: boolean;
  chatClientToolSearch: boolean;
  chatSkipOldReasoning: boolean;
  switchNoticeMode?: import("../types/codexLocalAccess").SwitchNoticeMode;
  maxRetryCredentials: number;
  maxRetryIntervalMs: number;
  disableCooling: boolean;
  immediateSseResponse: boolean;
  maxConcurrentImageRequests: number;
  maxAccountConcurrency: number;
  accountConcurrencyWaitMs: number;
}): Promise<CodexLocalAccessState> {
  return await invoke("codex_local_access_update_routing_options", payload);
}

export async function updateCodexLocalAccessTimeouts(
  timeouts: CodexLocalAccessTimeouts,
  activeTimeoutPresetId?: string,
): Promise<CodexLocalAccessState> {
  return await invoke("codex_local_access_update_timeouts", {
    timeouts,
    activeTimeoutPresetId: activeTimeoutPresetId ?? null,
  });
}

export async function updateCodexLocalAccessTimeoutPresets(
  timeoutPresets: CodexLocalAccessTimeoutPreset[],
  activeTimeoutPresetId?: string,
): Promise<CodexLocalAccessState> {
  return await invoke("codex_local_access_update_timeout_presets", {
    timeoutPresets,
    activeTimeoutPresetId: activeTimeoutPresetId ?? null,
  });
}

export async function updateCodexLocalAccessUpstreamProxyConfig(
  upstreamProxyUrl: string | null,
): Promise<CodexLocalAccessState> {
  return await invoke("codex_local_access_update_upstream_proxy_config", {
    upstreamProxyUrl,
  });
}


export async function updateCodexLocalAccessDebugLogs(
  debugLogs: boolean,
): Promise<CodexLocalAccessState> {
  return await invoke("codex_local_access_update_debug_logs", {
    debugLogs,
  });
}

export async function updateCodexLocalAccessImageGenerationMainModel(
  imageGenerationMainModel: string | null,
): Promise<CodexLocalAccessState> {
  return await invoke("codex_local_access_update_image_generation_main_model", {
    imageGenerationMainModel,
  });
}

export async function updateCodexLocalAccessImageGenerationModel(
  imageGenerationModel: string,
): Promise<CodexLocalAccessState> {
  return await invoke("codex_local_access_update_image_generation_model", {
    imageGenerationModel,
  });
}

/** 累积发现、手动新增或删除持久化的图片模型目录；不会启动服务。 */
export async function updateCodexLocalAccessImageGenerationModelCatalog(
  discoveredModels?: string[],
  addModel?: string,
  removeModel?: string,
): Promise<CodexLocalAccessState> {
  return await invoke("codex_local_access_update_image_generation_model_catalog", {
    discoveredModels: discoveredModels ?? null,
    addModel: addModel ?? null,
    removeModel: removeModel ?? null,
  });
}

export async function updateCodexLocalAccessImageGenerationAccounts(
  accountIds: string[],
  imageGenerationAccountModels?: Record<string, string> | null,
): Promise<CodexLocalAccessState> {
  return await invoke("codex_local_access_update_image_generation_accounts", {
    accountIds,
    imageGenerationAccountModels: imageGenerationAccountModels ?? null,
  });
}

export async function updateCodexLocalAccessAccessScope(
  accessScope: CodexLocalAccessScope,
): Promise<CodexLocalAccessState> {
  return await invoke("codex_local_access_update_access_scope", {
    accessScope,
  });
}

export async function updateCodexLocalAccessClientBaseUrlHost(
  clientBaseUrlHost: CodexLocalAccessClientBaseUrlHost,
): Promise<CodexLocalAccessState> {
  return await invoke("codex_local_access_update_client_base_url_host", {
    clientBaseUrlHost,
  });
}

export async function createCodexLocalAccessApiKey(
  label?: string | null,
  accountPoolId?: string,
): Promise<CodexLocalAccessState> {
  return await invoke("codex_local_access_create_api_key", {
    label: label ?? null,
    accountPoolId: accountPoolId ?? null,
  });
}

export function saveCodexLocalAccessAccountPool(
  poolId: string | null, label: string, accountIds: string[],
): Promise<CodexLocalAccessState> {
  return invoke("codex_local_access_save_account_pool", { poolId, label, accountIds });
}

export function deleteCodexLocalAccessAccountPool(poolId: string): Promise<CodexLocalAccessState> {
  return invoke("codex_local_access_delete_account_pool", { poolId });
}

export function detachCodexLocalAccessApiKeyFromPool(keyId: string): Promise<CodexLocalAccessState> {
  return invoke("codex_local_access_detach_api_key_from_pool", { keyId });
}
export async function updateCodexLocalAccessApiKey(
  apiKeyId: string,
  payload: {
    label?: string | null;
    enabled?: boolean | null;
    modelPrefix?: string | null;
    allowedModels?: string[] | null;
    excludedModels?: string[] | null;
    switchNoticeMode?: import("../types/codexLocalAccess").SwitchNoticeMode | "inherit";
    maxReasoningEffort?: import("../types/codexLocalAccess").CodexApiKeyReasoningCeiling | "";
    tokenLimit?: number | null;
    budget?: import('../types/codexRemoteService').CodexApiKeyBudget;
    accountIds?: string[] | null;
    inheritAccountPool?: boolean | null;
  },
): Promise<CodexLocalAccessState> {
  return await invoke("codex_local_access_update_api_key", {
    apiKeyId,
    label: payload.label ?? null,
    enabled: payload.enabled ?? null,
    modelPrefix: payload.modelPrefix ?? null,
    allowedModels: payload.allowedModels ?? null,
    excludedModels: payload.excludedModels ?? null,
    switchNoticeMode: payload.switchNoticeMode ?? null,
    maxReasoningEffort: payload.maxReasoningEffort ?? null,
    tokenLimit: payload.tokenLimit ?? null,
    budget: payload.budget ?? null,
    accountIds: payload.accountIds ?? null,
    inheritAccountPool: payload.inheritAccountPool ?? null,
  });
}

export async function setCodexLocalAccessApiKeyAccountPriority(
  apiKeyId: string,
  accountId: string,
  pinned: boolean,
): Promise<CodexLocalAccessState> {
  return await invoke("codex_local_access_set_api_key_account_priority", {
    apiKeyId,
    accountId,
    pinned,
  });
}

export async function rotateCodexLocalAccessNamedApiKey(
  apiKeyId: string,
): Promise<CodexLocalAccessState> {
  return await invoke("codex_local_access_rotate_named_api_key", { apiKeyId });
}

export async function deleteCodexLocalAccessApiKey(
  apiKeyId: string,
): Promise<CodexLocalAccessState> {
  return await invoke("codex_local_access_delete_api_key", { apiKeyId });
}

export async function setCodexLocalAccessEnabled(
  enabled: boolean,
): Promise<CodexLocalAccessState> {
  return await invoke<CodexLocalAccessState>("codex_local_access_set_enabled", { enabled });
}

export async function activateCodexLocalAccess(
  instanceId?: string | null,
  launchAfterSwitch?: boolean,
): Promise<CodexLocalAccessState> {
  const startedAt = performance.now();
  console.info("[Codex API Service Switch][Service] invoke codex_local_access_activate started");
  let attempted = false;
  let continuedWithoutDesktop = false;
  const cancelLaunchProgress = () => {
    const targetId = instanceId?.trim() || "__default__";
    window.dispatchEvent(new CustomEvent("codex:instance-launch-progress", { detail: {
      type: "cancelled", cancelled: true, instanceId: targetId,
      isDefault: targetId === "__default__", operation: "instance-launch", canRetry: false,
    } }));
  };
  try {
    const args = {
      autoRepairMode: null,
      pathRecoveryManaged: true,
      instanceId: instanceId ?? null,
      launchAfterSwitch: launchAfterSwitch ?? null,
    };
    const state = await withCodexPathRecovery(
      () => {
        attempted = true;
        return invoke<CodexLocalAccessState>("codex_local_access_activate", args);
      },
      {
        key: codexPathRecoveryKey("codex_local_access_activate", args),
        withoutDesktop: launchAfterSwitch === false ? undefined : async () => {
          const result = await invoke<CodexLocalAccessState>(
            "codex_local_access_activate", { ...args, launchAfterSwitch: false },
          );
          continuedWithoutDesktop = true;
          return result;
        },
      },
    );
    if (continuedWithoutDesktop) cancelLaunchProgress();
    return state;
  } catch (error) {
    if (attempted && String(error).replace(/^Error:\s*/, "") === CODEX_PATH_RECOVERY_CANCELLED) {
      cancelLaunchProgress();
    }
    const authFailure = parseCodexSwitchAuthFailure(error);
    if (authFailure) throw new Error(authFailure.message);
    throw error;
  } finally {
    console.info(
      "[Codex API Service Switch][Service] invoke codex_local_access_activate finished",
      { elapsedMs: Math.round(performance.now() - startedAt) },
    );
  }
}

export function listCodexLocalAccessTestModels(): Promise<string[]> {
  return invoke("codex_local_access_test_models");
}

export async function testCodexLocalAccess(): Promise<CodexLocalAccessTestResult> {
  return await invoke("codex_local_access_test");
}

export async function sendCodexLocalAccessChatTest(
  modelId: string,
  messages: CodexLocalAccessChatMessage[],
): Promise<CodexLocalAccessChatResult> {
  return await invoke("codex_local_access_chat_test", { modelId, messages });
}

export async function streamCodexLocalAccessChatTest(
  sessionId: string,
  modelId: string,
  messages: CodexLocalAccessChatMessage[],
): Promise<void> {
  return await invoke("codex_local_access_chat_test_stream", {
    sessionId,
    modelId,
    messages,
  });
}

export interface CodexOverloadAttempt {
  id: number;
  requestId: string;
  accountId: string;
  model: string;
  sequence: number;
  timestamp: number;
  outcome?: 'recovered' | 'cancelled' | 'failed';
  finalAccountId?: string;
}

export function queryCodexOverloadCounts(startAt: number, endAt: number): Promise<Record<string, number>> {
  return invoke('codex_local_access_query_overload_counts', { startAt, endAt });
}

export function queryCodexOverloadAttempts(accountId: string, startAt: number, endAt: number, before?: CodexOverloadAttempt): Promise<CodexOverloadAttempt[]> {
  return invoke('codex_local_access_query_overload_attempts', {
    accountId, startAt, endAt, beforeTimestamp: before?.timestamp ?? null, beforeId: before?.id ?? null,
  });
}
