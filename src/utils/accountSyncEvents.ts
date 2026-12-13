import { emit } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import type { Page } from '../types/navigation';
import { ALL_PLATFORM_IDS, isPlatformAvailable, PLATFORM_PAGE_MAP, type PlatformId } from '../types/platform';
import { FLOATING_CARD_PLATFORM_STORAGE_KEY, previewDurableUiSetting, readDurableUiSetting } from './durableUiSettings';

export const ACCOUNTS_CHANGED_EVENT = 'accounts:changed';
export const CURRENT_ACCOUNT_CHANGED_EVENT = 'accounts:current-changed';

const ANTIGRAVITY_BACKGROUND_SYNC_REASONS = new Set([
  'automatic-quota-refresh',
  'cdp-quota-sync',
  'local-reset-elapsed',
  'oauth-quota-refresh',
  'import-quota-refresh',
]);

export function shouldSyncAntigravityAccountsOnChangedEvent(
  payload?: Pick<AccountSyncEventPayload, 'platformId' | 'reason'> | null,
): boolean {
  return (
    payload?.platformId === 'antigravity'
    && Boolean(payload.reason)
    && ANTIGRAVITY_BACKGROUND_SYNC_REASONS.has(payload.reason!)
  );
}

// The store discards a list result if a newer read has started. While a slow
// disk read is in flight, remember further batches and fetch the latest once.
export function createImportQuotaSync(read: () => Promise<void>) {
  let running = false;
  let queued = false;
  return async () => {
    queued = true;
    if (running) return;
    running = true;
    try {
      while (queued) {
        queued = false;
        await read().catch((error) => console.warn('[Accounts] Import quota sync failed', error));
      }
    } finally {
      running = false;
    }
  };
}

export function isAntigravityDeletionRefresh(source: string): boolean {
  return ['account_deleted', 'accounts_deleted', 'extension_delete_account'].includes(source);
}
/** 主窗口当前平台（侧栏/页面）变化：悬浮窗/菜单应跟随，而不是锁死 antigravity */
export const ACTIVE_PLATFORM_FOCUS_EVENT = 'platform:active-focus';

export type AccountSyncEventPayload = {
  platformId: PlatformId;
  accountId?: string | null;
  reason?: string;
  sourceWindowLabel?: string;
};

export type ActivePlatformFocusPayload = {
  platformId: PlatformId;
  page?: string;
  reason?: string;
  sourceWindowLabel?: string;
};

const PROVIDER_PAGE_PLATFORM_MAP: Record<string, PlatformId> = {
  antigravity: 'antigravity',
  gemini_desktop: 'gemini_desktop',
  geminidesktop: 'gemini_desktop',
  codex: 'codex',
  claude: 'claude_manager',
  zed: 'zed',
  githubcopilot: 'github-copilot',
  github_copilot: 'github-copilot',
  windsurf: 'windsurf',
  kiro: 'kiro',
  cursor: 'cursor',
  grok: 'grok',
  codebuddy: 'codebuddy',
  codebuddycn: 'codebuddy_cn',
  codebuddy_cn: 'codebuddy_cn',
  qoder: 'qoder',
  qoder_cn: 'qoder_cn',
  qodercn: 'qoder_cn',
  zcode: 'zcode',
  t3code: 't3code',
  orca: 'orca',
  trae: 'trae',
  trae_solo: 'trae_solo',
  traesolo: 'trae_solo',
  trae_cn: 'trae_cn',
  traecn: 'trae_cn',
  trae_solo_cn: 'trae_solo_cn',
  traesolocn: 'trae_solo_cn',
  workbuddy: 'workbuddy',
  workbuddy_ai: 'workbuddy_ai',
  minimaxcode: 'minimaxcode',
};

function normalizePlatformKey(value: string): string {
  return value.trim().toLowerCase().replace(/[^a-z0-9]+/g, '_');
}

function resolveSourceWindowLabel(): string | undefined {
  try {
    return getCurrentWindow().label;
  } catch {
    return undefined;
  }
}

async function emitAccountSyncEvent(eventName: string, payload: AccountSyncEventPayload) {
  try {
    await emit<AccountSyncEventPayload>(eventName, {
      ...payload,
      sourceWindowLabel: payload.sourceWindowLabel ?? resolveSourceWindowLabel(),
    });
  } catch (error) {
    console.warn(`[account-sync] Failed to emit ${eventName}:`, error);
  }
}

export function normalizeProviderPagePlatformId(platformKey: string): PlatformId | null {
  const normalized = normalizePlatformKey(platformKey);
  return (
    PROVIDER_PAGE_PLATFORM_MAP[normalized] ??
    PROVIDER_PAGE_PLATFORM_MAP[normalized.replace(/_/g, '')] ??
    null
  );
}

export async function emitAccountsChanged(payload: AccountSyncEventPayload) {
  await emitAccountSyncEvent(ACCOUNTS_CHANGED_EVENT, payload);
}

export async function emitCurrentAccountChanged(payload: AccountSyncEventPayload) {
  await emitAccountSyncEvent(CURRENT_ACCOUNT_CHANGED_EVENT, payload);
}

/** 主窗口 Page → 平台（dashboard/settings 等非平台页返回 null，不强制改悬浮窗） */
export function resolvePlatformIdFromPage(page: Page | string): PlatformId | null {
  const normalized = String(page || '').trim().toLowerCase();
  if (!normalized) return null;

  // 特殊页
  if (normalized === 'overview' || normalized === 'accounts') {
    return 'antigravity';
  }
  if (normalized === 'claude-cli') {
    return 'claude_manager';
  }
  if (normalized === 'codex-api-service') {
    return 'codex_api_service';
  }
  if (normalized === 'codex-instances') {
    return 'codex';
  }
  if (
    normalized === 'dashboard' ||
    normalized === 'settings' ||
    normalized === 'manual' ||
    normalized === 'api-relay' ||
    normalized === 'wakeup' ||
    normalized === 'verification' ||
    normalized === 'antigravity-usage' ||
    normalized === '2fa' ||
    normalized === 'proxies' ||
    normalized === 'instances'
  ) {
    return null;
  }

  // PLATFORM_PAGE_MAP 反向
  for (const platformId of ALL_PLATFORM_IDS) {
    if (PLATFORM_PAGE_MAP[platformId] === normalized) {
      return platformId;
    }
  }

  // 兜底：page 名本身就是 platform id
  if (ALL_PLATFORM_IDS.includes(normalized as PlatformId)) {
    return normalized as PlatformId;
  }
  const platformId = normalizeProviderPagePlatformId(normalized);
  return platformId && isPlatformAvailable(platformId) ? platformId : null;
}

export function persistFloatingCardPlatform(platformId: PlatformId): void {
  if (readDurableUiSetting(FLOATING_CARD_PLATFORM_STORAGE_KEY) !== platformId) {
    previewDurableUiSetting(FLOATING_CARD_PLATFORM_STORAGE_KEY, platformId);
  }
}

export async function emitActivePlatformFocus(payload: ActivePlatformFocusPayload) {
  persistFloatingCardPlatform(payload.platformId);
  try {
    await emit<ActivePlatformFocusPayload>(ACTIVE_PLATFORM_FOCUS_EVENT, {
      ...payload,
      sourceWindowLabel: payload.sourceWindowLabel ?? resolveSourceWindowLabel(),
    });
  } catch (error) {
    console.warn(`[account-sync] Failed to emit ${ACTIVE_PLATFORM_FOCUS_EVENT}:`, error);
  }
}
