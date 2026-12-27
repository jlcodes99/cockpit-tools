import { create } from 'zustand';
import { isPlatformAvailable, type PlatformId } from '../types/platform';
import { scrollElementIntoView } from './reducedMotion';

export type ProxyManagementSection = 'resources' | 'accounts' | 'global' | 'platforms';
const PROXY_ACCOUNT_PLATFORM_IDS = [
  'codex', 'antigravity', 'gemini_desktop', 'claude_manager', 'cursor', 'windsurf', 'kiro', 'zed',
  'github-copilot', 'grok', 'codebuddy', 'qoder', 'trae', 'trae_solo',
  'workbuddy_ai', 'zcode', 'minimaxcode',
] as const satisfies readonly PlatformId[];

export type ProxyAccountPlatform = typeof PROXY_ACCOUNT_PLATFORM_IDS[number];
export type ProviderProxyPlatform = Exclude<ProxyAccountPlatform, 'codex' | 'antigravity'>;

export const PROXY_ACCOUNT_PLATFORMS = PROXY_ACCOUNT_PLATFORM_IDS.filter(isPlatformAvailable);
const proxyAccountPlatforms = new Set<string>(PROXY_ACCOUNT_PLATFORMS);

export function isProviderProxyPlatform(platform: string | undefined): platform is ProviderProxyPlatform {
  return platform !== undefined && platform !== 'codex' && platform !== 'antigravity'
    && proxyAccountPlatforms.has(platform);
}

export function isInternationalZcodeAccount(account: { provider: string }): boolean {
  return account.provider === 'zai';
}

export function isInternationalMinimaxCodeAccount(account: { region?: string | null }): boolean {
  return account.region === 'en';
}

interface ProxyNavigationRequest {
  section?: ProxyManagementSection;
  platform?: ProxyAccountPlatform;
  accountId?: string;
}

interface ProxyNavigationState {
  request: ProxyNavigationRequest;
  revision: number;
}

export const useProxyManagementNavigation = create<ProxyNavigationState>(() => ({
  request: {},
  revision: 0,
}));

export function openProxyManagement(request: ProxyNavigationRequest = {}) {
  useProxyManagementNavigation.setState(({ revision }) => ({ request, revision: revision + 1 }));
  window.dispatchEvent(new CustomEvent('app-request-navigate', { detail: 'proxy-management' }));
}

export function openCodexAccountProxies() {
  openProxyManagement({ section: 'accounts', platform: 'codex' });
}

export function focusProxyAccount(button: HTMLButtonElement | null) {
  if (!button) return;
  button.focus({ preventScroll: true });
  scrollElementIntoView(button, { block: 'nearest', behavior: 'auto' });
}
