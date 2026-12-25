import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

/**
 * Codex 批量自动登录：输入逐行 `邮箱----密码----2FA密钥`（可选第 4 列邮件地址）。
 * 后端逐行打开无痕 WebView 自动填表、完成授权、保存账号并刷新额度。
 */

export interface AutoLoginCredential {
  line: number;
  email: string;
  password: string;
  twoFactorSecret: string;
  mailUrl?: string | null;
}

export interface AutoLoginPreview {
  entries: AutoLoginCredential[];
  invalidLines: number[];
  repeatedLines: number[];
}

export interface AutoLoginItemResult {
  line: number;
  email: string;
  ok: boolean;
  error?: string | null;
}

export interface AutoLoginProgress {
  sessionId: string;
  status: string;
  done: number;
  total: number;
  currentEmail: string;
  results: AutoLoginItemResult[];
}

export interface AutoLoginFinish {
  sessionId: string;
  status: string;
  results: AutoLoginItemResult[];
}

export const AUTO_LOGIN_PROGRESS_EVENT = 'codex-auto-login-progress';
export const AUTO_LOGIN_FINISH_EVENT = 'codex-auto-login-finish';

export function previewCodexAutoLogin(text: string): Promise<AutoLoginPreview> {
  return invoke<AutoLoginPreview>('codex_auto_login_preview', { text });
}

export function startCodexAutoLogin(text: string): Promise<string> {
  return invoke<string>('codex_auto_login_start', { text });
}

export function cancelCodexAutoLogin(): Promise<boolean> {
  return invoke<boolean>('codex_auto_login_cancel');
}

export function codexAutoLoginStatus(): Promise<{ status: string }> {
  return invoke<{ status: string }>('codex_auto_login_status');
}

export function listenCodexAutoLoginProgress(
  handler: (payload: AutoLoginProgress) => void,
): Promise<UnlistenFn> {
  return listen<AutoLoginProgress>(AUTO_LOGIN_PROGRESS_EVENT, (event) => handler(event.payload));
}

export function listenCodexAutoLoginFinish(
  handler: (payload: AutoLoginFinish) => void,
): Promise<UnlistenFn> {
  return listen<AutoLoginFinish>(AUTO_LOGIN_FINISH_EVENT, (event) => handler(event.payload));
}
