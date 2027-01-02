import { accountExporter } from './accountExport';
import { invokeProviderJsonImport, type ProviderImportProgress } from './providerJsonImport';
import { invoke } from '@tauri-apps/api/core';
import i18n from '../i18n';
import type { CodebuddyAccount, CheckinStatusResponse, CheckinResponse } from '../types/codebuddy';
import type { InjectOutcome } from './injectOutcome';

export interface CodebuddyCnOAuthLoginStartResponse {
  loginId: string;
  verificationUri: string;
  verificationUriComplete?: string | null;
  expiresIn: number;
  intervalSeconds: number;
}

export async function listCodebuddyCnAccounts(): Promise<CodebuddyAccount[]> {
  return await invoke('list_codebuddy_cn_accounts');
}

export async function deleteCodebuddyCnAccount(accountId: string): Promise<void> {
  return await invoke('delete_codebuddy_cn_account', { accountId });
}

export async function deleteCodebuddyCnAccounts(accountIds: string[]): Promise<void> {
  return await invoke('delete_codebuddy_cn_accounts', { accountIds });
}

export async function importCodebuddyCnFromJson(
  jsonContent: string,
  onProgress?: ProviderImportProgress,
): Promise<CodebuddyAccount[]> {
  return invokeProviderJsonImport('import_codebuddy_cn_from_json', jsonContent, onProgress);
}

export async function importCodebuddyCnFromLocal(): Promise<CodebuddyAccount[]> {
  return await invoke('import_codebuddy_cn_from_local');
}

export const exportCodebuddyCnAccounts = accountExporter('export_codebuddy_cn_accounts');

export async function refreshCodebuddyCnToken(accountId: string): Promise<CodebuddyAccount> {
  return await invoke('refresh_codebuddy_cn_token', { accountId });
}

export async function refreshAllCodebuddyCnTokens(): Promise<number> {
  return await invoke('refresh_all_codebuddy_cn_tokens');
}

export async function startCodebuddyCnOAuthLogin(): Promise<CodebuddyCnOAuthLoginStartResponse> {
  return await invoke('codebuddy_cn_oauth_login_start');
}

export async function completeCodebuddyCnOAuthLogin(
  loginId: string,
  reauthAccountId?: string | null,
): Promise<CodebuddyAccount> {
  try {
    return await invoke('codebuddy_cn_oauth_login_complete', {
      loginId,
      reauthAccountId: reauthAccountId ?? null,
    });
  } catch (error) {
    if (String(error) === 'CODEBUDDY_CN_REAUTH_ACCOUNT_MISMATCH') {
      throw new Error(i18n.t('common.shared.oauth.reauthorizationAccountMismatch'));
    }
    throw error;
  }
}

export async function cancelCodebuddyCnOAuthLogin(loginId?: string): Promise<void> {
  return await invoke('codebuddy_cn_oauth_login_cancel', { loginId: loginId ?? null });
}

export interface CodebuddyCnWebviewSessionInfo {
  id: string;
  accountId: string;
  email: string;
  webviewLabel: string;
  consoleUrl: string;
  startedAt: number;
}

export async function openCodebuddyCnWebview(accountId: string): Promise<CodebuddyCnWebviewSessionInfo> {
  return await invoke('open_codebuddy_cn_webview', { accountId });
}

// 微信开发者工具（WXIDE）匿名号作为 CodeBuddy CN 的第二授权渠道。
// 扫码完成后后端直接把账号写入 CodeBuddy CN 账号池。
export async function startCodebuddyCnWxideOAuthLogin(): Promise<CodebuddyCnOAuthLoginStartResponse> {
  return await invoke('codebuddy_cn_wxide_login_start');
}

export async function completeCodebuddyCnWxideOAuthLogin(loginId: string): Promise<CodebuddyAccount> {
  return await invoke('codebuddy_cn_wxide_login_complete', { loginId });
}

export async function cancelCodebuddyCnWxideOAuthLogin(loginId: string): Promise<void> {
  return await invoke('codebuddy_cn_wxide_login_cancel', { loginId });
}

export async function addCodebuddyCnAccountWithToken(accessToken: string): Promise<CodebuddyAccount> {
  return await invoke('add_codebuddy_cn_account_with_token', { accessToken });
}

export async function updateCodebuddyCnAccountTags(accountId: string, tags: string[]): Promise<CodebuddyAccount> {
  return await invoke('update_codebuddy_cn_account_tags', { accountId, tags });
}

export async function getCodebuddyCnAccountsIndexPath(): Promise<string> {
  return await invoke('get_codebuddy_cn_accounts_index_path');
}

export async function injectCodebuddyCnToVSCode(accountId: string, requireLaunch = false, inlinePathRecovery = false): Promise<string> {
  return await invoke('inject_codebuddy_cn_to_vscode', { accountId, requireLaunch, inlinePathRecovery });
}

// 向 VS Code 内 CodeBuddy 扩展注入账号登录态（写入 state.vscdb）。
// 与 injectCodebuddyCnToVSCode（CN 桌面 IDE 实例）不同，本命令写 VSCode 插件。
// 不关闭 VS Code：写盘后由返回文案提示用户执行 Developer: Reload Window。
// 注入前先申请一次性令牌（后端要求，单次消费 + 120s TTL），避免调用方自报 confirm。
export async function issueInjectConfirmToken(target: 'vscode_ext' | 'jetbrains' | 'cli'): Promise<string> {
  return await invoke('issue_inject_confirm_token', { target });
}

export async function injectCodebuddyCnToVSCodeExt(accountId: string, userDataDir?: string): Promise<InjectOutcome> {
  const confirmToken = await issueInjectConfirmToken('vscode_ext');
  return await invoke('inject_codebuddy_cn_to_vscode_ext', {
    accountId,
    userDataDir: userDataDir ?? null,
    confirmToken,
  });
}

// 向 CodeBuddy CLI（cbc）注入账号登录态（写 <CodeBuddyExtension>/Data/Public/auth/*.info）。
// 该文件是全局的：本机所有 cbc 进程共用，写入后正在运行的 cbc 需要退出重启，
// 否则它刷新 token 时会把原账号写回去。与「以指定账号启动 CLI」的环境变量隔离方案不同。
export async function injectCodebuddyCnToCli(accountId: string): Promise<InjectOutcome> {
  const confirmToken = await issueInjectConfirmToken('cli');
  return await invoke('inject_codebuddy_cn_to_cli', { accountId, confirmToken });
}

export async function syncCodebuddyCnToWorkbuddy(): Promise<number> {
  return await invoke('sync_codebuddy_cn_to_workbuddy');
}

export async function syncWorkbuddyToCodebuddyCn(): Promise<number> {
  return await invoke('sync_workbuddy_to_codebuddy_cn');
}

// ==================== WorkBuddy 签到 API 函数 ====================

/**
 * 执行 WorkBuddy 签到
 * @param accountId 账号 ID
 * @returns 签到结果
 */
export async function checkinWorkbuddy(accountId: string): Promise<CheckinResponse> {
  return await invoke('checkin_workbuddy', { accountId });
}

/**
 * 获取 WorkBuddy 签到状态
 * @param accountId 账号 ID
 * @returns 签到状态信息
 */
export async function getCheckinStatusWorkbuddy(accountId: string): Promise<CheckinStatusResponse> {
  return await invoke('get_checkin_status_workbuddy', { accountId });
}
