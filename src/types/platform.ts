import type { Page } from './navigation';
import { isPlatformRuntimeSupported } from '../utils/platformRuntimeSupport';

export type PlatformId =
  | 'antigravity'
  | 'antigravity_ide'
  | 'gemini_desktop'
  | 'codex'
  | 'codex_api_service'
  | 'claude_manager'
  | 'zed'
  | 'github-copilot'
  | 'windsurf'
  | 'kiro'
  | 'cursor'
  | 'grok'
  | 'codebuddy'
  | 'codebuddy_cn'
  | 'codebuddy_cli'
  | 'qoder'
  | 'qoder_cn'
  | 'zcode'
  | 't3code'
  | 'orca'
  | 'trae'
  | 'trae_solo'
  | 'trae_cn'
  | 'trae_solo_cn'
  | 'workbuddy'
  | 'workbuddy_ai'
  | 'minimaxcode';

export function isPlatformAvailable(platformId: PlatformId): boolean {
  return platformId !== 'gemini_desktop' || isPlatformRuntimeSupported('macos-only');
}

const PLATFORM_IDS: PlatformId[] = [
  'claude_manager',
  'codex',
  'codex_api_service',
  'antigravity',
  'antigravity_ide',
  't3code',
  'orca',
  'zed',
  'github-copilot',
  'windsurf',
  'kiro',
  'cursor',
  'grok',
  'codebuddy',
  'codebuddy_cn',
  'codebuddy_cli',
  'qoder',
  'qoder_cn',
  'zcode',
  'trae',
  'trae_solo',
  'trae_cn',
  'trae_solo_cn',
  'workbuddy',
  'workbuddy_ai',
  'minimaxcode',
  'gemini_desktop',
];

export const ALL_PLATFORM_IDS = PLATFORM_IDS.filter(isPlatformAvailable);

/** Platforms that do not own account lists (service / feature pages). */
export const ACCOUNTLESS_PLATFORM_IDS: readonly PlatformId[] = ['codex_api_service', 'orca'];

export function isAccountPlatform(platformId: PlatformId): boolean {
  return !ACCOUNTLESS_PLATFORM_IDS.includes(platformId);
}

export function isTrayPlatform(platformId: PlatformId): boolean {
  // CLI sessions are bound per consumer. They have no system-wide current account.
  return platformId !== 'codebuddy_cli' && isPlatformAvailable(platformId);
}

export const MENU_HIDDEN_PLATFORM_IDS: PlatformId[] = ['antigravity_ide'];

export const MENU_VISIBLE_PLATFORM_IDS = ALL_PLATFORM_IDS.filter(isMenuVisiblePlatform);

export function isMenuVisiblePlatform(platformId: PlatformId): boolean {
  return isPlatformAvailable(platformId) && !MENU_HIDDEN_PLATFORM_IDS.includes(platformId);
}

export const PLATFORM_PAGE_MAP: Record<PlatformId, Page> = {
  antigravity: 'overview',
  antigravity_ide: 'overview',
  gemini_desktop: 'gemini-desktop',
  codex: 'codex',
  codex_api_service: 'codex-api-service',
  claude_manager: 'claude',
  zed: 'zed',
  'github-copilot': 'github-copilot',
  windsurf: 'windsurf',
  kiro: 'kiro',
  cursor: 'cursor',
  grok: 'grok',
  codebuddy: 'codebuddy',
  codebuddy_cn: 'codebuddy-cn',
  codebuddy_cli: 'codebuddy-cli',
  qoder: 'qoder',
  qoder_cn: 'qoder-cn',
  zcode: 'zcode',
  t3code: 't3code',
  orca: 'orca',
  trae: 'trae',
  trae_solo: 'trae-solo',
  trae_cn: 'trae-cn',
  trae_solo_cn: 'trae-solo-cn',
  workbuddy: 'workbuddy',
  workbuddy_ai: 'workbuddy_ai',
  minimaxcode: 'minimaxcode',
};
