import { isPlatformAvailable } from './platform';

export type Page =
  | 'dashboard'
  | 'manual'
  | 'api-relay'
  | 'overview'
  | 'gemini-desktop'
  | 'antigravity-usage'
  | 'antigravity-forecast'
  | 'codex'
  | 'claude'
  | 'claude-cli'
  | 'codex-api-service'
  | 'zed'
  | 'github-copilot'
  | 'windsurf'
  | 'kiro'
  | 'cursor'
  | 'grok'
  | 'codebuddy'
  | 'codebuddy-cn'
  | 'codebuddy-cli'
  | 'qoder'
  | 'qoder-cn'
  | 'zcode'
  | 't3code'
  | 'orca'
  | 'trae'
  | 'trae-solo'
  | 'trae-cn'
  | 'trae-solo-cn'
  | 'workbuddy'
  | 'workbuddy_ai'
  | 'minimaxcode'
  | 'codex-instances'
  | 'instances'
  | 'accounts'
  | 'wakeup'
  | 'verification'
  | 'proxy-management'
  | 'mcp-manager'
  | 'skills-manager'
  | '2fa'
  | 'settings';

/** Pages that tray / floating-card restore may navigate to after main-window recreate. */
export const MAIN_WINDOW_NAVIGABLE_PAGES: readonly Page[] = [
  'dashboard',
  'manual',
  'api-relay',
  'overview',
  'gemini-desktop',
  'antigravity-usage',
  'antigravity-forecast',
  'codex',
  'claude',
  'claude-cli',
  'codex-api-service',
  'zed',
  'github-copilot',
  'windsurf',
  'kiro',
  'cursor',
  'grok',
  'codebuddy',
  'codebuddy-cn',
  'codebuddy-cli',
  'qoder',
  'qoder-cn',
  'zcode',
  't3code',
  'orca',
  'trae',
  'trae-solo',
  'trae-cn',
  'trae-solo-cn',
  'workbuddy',
  'workbuddy_ai',
  'minimaxcode',
  'proxy-management',
  'mcp-manager',
  'skills-manager',
  'settings',
] as const;

export function isMainWindowNavigablePage(page: string): page is Page {
  return isPageAvailable(page) && (MAIN_WINDOW_NAVIGABLE_PAGES as readonly string[]).includes(page);
}

export function isPageAvailable(page: string): boolean {
  return page !== 'gemini-desktop' || isPlatformAvailable('gemini_desktop');
}
