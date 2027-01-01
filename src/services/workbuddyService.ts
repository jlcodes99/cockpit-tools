import { accountExporter } from './accountExport';
import { invokeProviderJsonImport, type ProviderImportProgress } from './providerJsonImport';
import { invoke } from '@tauri-apps/api/core';
import i18n from '../i18n';
import type { WorkbuddyAccount } from '../types/workbuddy';
import type { CheckinResponse, CheckinStatusResponse } from '../types/codebuddy';
import { isWorkbuddyAuthError } from '../utils/workbuddyAuth';

export function workbuddyAuthError(error: unknown): never {
  if (isWorkbuddyAuthError(error)) throw new Error(i18n.t('common.shared.quota.authExpired'));
  switch (String(error)) {
    case 'WORKBUDDY_REAUTH_ACCOUNT_MISMATCH':
      throw new Error(i18n.t('common.shared.oauth.reauthorizationAccountMismatch'));
    default:
      throw error;
  }
}

export interface WorkbuddyOAuthLoginStartResponse {
  loginId: string;
  verificationUri: string;
  verificationUriComplete?: string | null;
  expiresIn: number;
  intervalSeconds: number;
}

export async function listWorkbuddyAccounts(): Promise<WorkbuddyAccount[]> {
  return await invoke('list_workbuddy_accounts');
}

type WorkbuddyCreditPage = { items: Record<string, unknown>[]; hasMore: boolean };
const pendingCreditPages = new Map<string, Promise<WorkbuddyCreditPage>>();

export function getWorkbuddyCreditPackages(
  accountId: string,
  packageCodes: readonly string[],
  expired: boolean,
  page: number,
  locale: string,
): Promise<WorkbuddyCreditPage> {
  const key = JSON.stringify([accountId, packageCodes, expired, page, locale]);
  const pending = pendingCreditPages.get(key);
  if (pending) return pending;
  const request = invoke<WorkbuddyCreditPage>('get_workbuddy_credit_packages', {
    accountId, packageCodes, expired, page, locale,
  }).finally(() => pendingCreditPages.delete(key));
  pendingCreditPages.set(key, request);
  return request;
}

export interface WorkbuddyCreditUsageRow {
  requestId: string | null;
  requestTime: string | null;
  inputTrunc: string | null;
  input: string | null;
  credit: number | string | null;
  model: string | null;
}

const pendingCreditUsage = new Map<string, Promise<WorkbuddyCreditUsageRow[]>>();

export function getWorkbuddyRecentCreditUsage(accountId: string): Promise<WorkbuddyCreditUsageRow[]> {
  const pending = pendingCreditUsage.get(accountId);
  if (pending) return pending;
  const request = invoke<WorkbuddyCreditUsageRow[]>('get_workbuddy_recent_credit_usage', { accountId })
    .finally(() => pendingCreditUsage.delete(accountId));
  pendingCreditUsage.set(accountId, request);
  return request;
}

export async function deleteWorkbuddyAccount(accountId: string): Promise<void> {
  return await invoke('delete_workbuddy_account', { accountId });
}

export async function deleteWorkbuddyAccounts(accountIds: string[]): Promise<void> {
  return await invoke('delete_workbuddy_accounts', { accountIds });
}

export async function importWorkbuddyFromJson(
  jsonContent: string,
  onProgress?: ProviderImportProgress,
): Promise<WorkbuddyAccount[]> {
  return invokeProviderJsonImport('import_workbuddy_from_json', jsonContent, onProgress);
}

export async function importWorkbuddyFromLocal(): Promise<WorkbuddyAccount[]> {
  return await invoke('import_workbuddy_from_local');
}

export const exportWorkbuddyAccounts = accountExporter('export_workbuddy_accounts');

export async function refreshWorkbuddyToken(accountId: string): Promise<WorkbuddyAccount> {
  const account = await invoke<WorkbuddyAccount>('refresh_workbuddy_token', { accountId });
  const quotaError = account.quota_query_last_error?.trim();
  if (quotaError) {
    throw new Error(quotaError);
  }
  return account;
}

export async function refreshAllWorkbuddyTokens(): Promise<number> {
  return await invoke('refresh_all_workbuddy_tokens');
}

export async function startWorkbuddyOAuthLogin(): Promise<WorkbuddyOAuthLoginStartResponse> {
  return await invoke('workbuddy_oauth_login_start');
}

export async function completeWorkbuddyOAuthLogin(loginId: string, reauthAccountId?: string): Promise<WorkbuddyAccount> {
  return invoke<WorkbuddyAccount>('workbuddy_oauth_login_complete', { loginId, reauthAccountId }).catch(workbuddyAuthError);
}

export async function cancelWorkbuddyOAuthLogin(loginId?: string): Promise<void> {
  return await invoke('workbuddy_oauth_login_cancel', { loginId: loginId ?? null });
}

export async function addWorkbuddyAccountWithToken(accessToken: string): Promise<WorkbuddyAccount> {
  return await invoke('add_workbuddy_account_with_token', { accessToken });
}

export async function updateWorkbuddyAccountTags(accountId: string, tags: string[]): Promise<WorkbuddyAccount> {
  return await invoke('update_workbuddy_account_tags', { accountId, tags });
}

export async function getWorkbuddyAccountsIndexPath(): Promise<string> {
  return await invoke('get_workbuddy_accounts_index_path');
}

export async function injectWorkbuddyToVSCode(accountId: string): Promise<string> {
  return invoke<string>('inject_workbuddy_to_vscode', { accountId }).catch(workbuddyAuthError);
}

export async function checkinWorkbuddy(accountId: string): Promise<CheckinResponse> {
  return await invoke('checkin_workbuddy', { accountId });
}

export async function getCheckinStatusWorkbuddy(accountId: string): Promise<CheckinStatusResponse> {
  return await invoke('get_checkin_status_workbuddy', { accountId });
}

export interface WorkviewSessionInfo {
  id: string;
  accountId: string;
  email: string;
  webviewLabel: string;
  consoleUrl: string;
  startedAt: number;
}

export async function isWorkbuddyWebviewSupported(): Promise<boolean> {
  return await invoke('is_workbuddy_webview_supported');
}

export async function openWorkbuddyWebview(accountId: string): Promise<WorkviewSessionInfo> {
  return await invoke('open_workbuddy_webview', { accountId });
}

export async function closeWorkbuddyWebview(accountId: string): Promise<void> {
  return await invoke('close_workbuddy_webview', { accountId });
}

export async function listWorkbuddyWebviewSessions(): Promise<WorkviewSessionInfo[]> {
  return await invoke('list_workbuddy_webview_sessions');
}

export type WorkbuddyModelProbeStatus = 'available' | 'rate_limited' | 'error' | 'unknown';

export interface ModelFreeQuota {
  remainPercent: number;
  resetAt: number | null;
}

const pendingQuota = new Map<string, Promise<ModelFreeQuota | null>>();
export function fetchBuddyModelFreeQuota(platform: 'workbuddy' | 'codebuddy_cn', accountId: string, model: string) {
  const key = JSON.stringify([platform, accountId, model]);
  const pending = pendingQuota.get(key);
  if (pending) return pending;
  const request = invoke<ModelFreeQuota | null>('fetch_buddy_model_free_quota', { platform, accountId, model })
    .finally(() => pendingQuota.delete(key));
  pendingQuota.set(key, request);
  return request;
}

export interface WorkbuddyModelProbeResult {
  status: WorkbuddyModelProbeStatus;
  httpStatus: number | null;
  conversationId: string | null;
  message: string;
  /** 模型实际回复内容（可用时会有值） */
  reply: string;
  keepConversation: boolean;
  conversationDeleted: boolean;
  cleanupError: string | null;
}

/**
 *  probing 某个 WorkBuddy 账号对指定模型的可用性：
 *  向对话接口发送一条最小对话，根据返回判定 available / rate_limited / error。
 *  keepConversation=false 时探针会尽量删除测试会话，避免留下垃圾会话。
 */
export async function probeWorkbuddyModel(
  accountId: string,
  model: string,
  keepConversation: boolean,
): Promise<WorkbuddyModelProbeResult> {
  return await invoke('probe_workbuddy_model', { accountId, model, keepConversation });
}

export interface WorkbuddyCloudModel {
  id: string;
  name: string | null;
  /** 计费倍率（如 "x0.15"），对应客户端 credits 字段 */
  credits: string | null;
  description: string | null;
  supportsImages: boolean;
  isDefault: boolean;
}

/**
 * 拉取对话选择器的实时模型列表（对齐客户端 ModelsService.getTeamsModels）。
 * 企业账号用真实 enterpriseId，个人账号服务端按字面量 `personal` 处理。
 */
export async function fetchWorkbuddyCloudModels(accountId: string): Promise<WorkbuddyCloudModel[]> {
  return await invoke('fetch_workbuddy_cloud_models', { accountId });
}

// CodeBuddy CN 与 WorkBuddy 同构（额度共享），探测/目录复用同一套后端逻辑。
export async function probeCodebuddyCnModel(
  accountId: string,
  model: string,
  keepConversation: boolean,
): Promise<WorkbuddyModelProbeResult> {
  return await invoke('probe_codebuddy_cn_model', { accountId, model, keepConversation });
}

export async function fetchCodebuddyCnCloudModels(
  accountId: string,
): Promise<WorkbuddyCloudModel[]> {
  return await invoke('fetch_codebuddy_cn_cloud_models', { accountId });
}

export interface WorkbuddyLogLimitRecord {
  accountId: string;
  uid: string;
  sessionId: string;
  model: string;
  resetAt: number;
  firstSeenAt: number;
  lastSeenAt: number;
  hitCount: number;
  message: string;
  source: string;
}

/**
 * 扫描本地 WorkBuddy 客户端日志中的 429 限流事件（被动来源）。
 * 后端带 5 分钟缓存节流；force=true 时绕过缓存立即重扫。
 */
export async function scanWorkbuddyLogLimits(
  force?: boolean,
): Promise<WorkbuddyLogLimitRecord[]> {
  return await invoke('scan_workbuddy_log_limits', { force: force ?? null });
}
