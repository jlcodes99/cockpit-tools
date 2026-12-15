import type { PlatformId } from '../../types/platform';

export type GuidePlatform = PlatformId | 'claude_cli';
export type Progress = { stage: 'new' | 'started' | 'skipped' | 'complete' }
  | { stage: 'switch'; id: string };

const prefix = 'agtools.accountGuide.';
const autoKey = prefix + 'auto';

export function readProgress(platform: GuidePlatform): Progress {
  try {
    const value = JSON.parse(localStorage.getItem(prefix + platform) ?? 'null');
    if (value?.stage === 'switch' && typeof value.id === 'string' && value.id) {
      return { stage: 'switch', id: value.id };
    }
    if (value?.stage === 'started' || value?.stage === 'skipped' || value?.stage === 'complete') {
      return { stage: value.stage };
    }
  } catch (error) {
    console.warn('[AccountGuide] Cannot read progress', error);
  }
  return { stage: 'new' };
}

export function autoEnabled() {
  try {
    return localStorage.getItem(autoKey) !== 'false';
  } catch (error) {
    console.warn('[AccountGuide] Cannot read preference', error);
    return true;
  }
}

function save(key: string, value: string) {
  try {
    localStorage.setItem(key, value);
  } catch (error) {
    console.warn('[AccountGuide] Cannot save preference', error);
  }
}

export function setAutoEnabled(enabled: boolean) {
  save(autoKey, String(enabled));
}

export function writeProgress(platform: GuidePlatform, progress: Progress) {
  save(prefix + platform, JSON.stringify(progress));
}

export type GuideStep = { step: 'idle' | 'add' | 'done' } | { step: 'switch'; id: string | null };
export type AccountRef = { id: string };

export function initialStep(
  progress: Progress, accounts: readonly AccountRef[], enabled: boolean, manual: boolean,
): GuideStep {
  if (!manual && !enabled) return { step: 'idle' };
  if (progress.stage === 'switch' && accounts.some(account => account.id === progress.id)) {
    return { step: 'switch', id: progress.id };
  }
  if (manual || progress.stage === 'new') {
    return { step: 'add' };
  }
  return { step: 'idle' };
}

// Manual navigation may lazy-load a page or reactivate the cached Codex view.
let requested: GuidePlatform | null = null;
export function requestGuide(platform: GuidePlatform) {
  requested = platform;
}
export function hasGuideRequest(platform: GuidePlatform) {
  return requested === platform;
}
export function takeGuideRequest(platform: GuidePlatform) {
  if (requested !== platform) return false;
  requested = null;
  return true;
}

type GuideEvent = { platform: GuidePlatform; action: 'added'; id: string; staysOpen: boolean }
  | { platform: GuidePlatform; action: 'used'; id: string }
  | { platform: GuidePlatform; action: 'replay' };
const listeners = new Set<(event: GuideEvent) => void>();
export function subscribeGuide(listener: (event: GuideEvent) => void) {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
}

export function replayGuide(platform: GuidePlatform) {
  listeners.forEach(listener => listener({ platform, action: 'replay' }));
}

// Pass only the returned account ID to the presentation layer, never credentials.
export function guideAdded(platform: GuidePlatform | null, result: unknown, staysOpen = false) {
  if (!platform) return;
  const account: unknown = Array.isArray(result) ? result[0] : result;
  if (!account || typeof account !== 'object' || !('id' in account)) return;
  const id = account.id;
  if (typeof id !== 'string' || !id) return;
  listeners.forEach(listener => listener({ platform, action: 'added', id, staysOpen }));
}

export function guideUsed(platform: GuidePlatform | null, id: string) {
  if (platform) listeners.forEach(listener => listener({ platform, action: 'used', id }));
}

export function pageForAccount(items: readonly AccountRef[], id: string, size: number) {
  const index = items.findIndex(account => account.id === id);
  return index < 0 ? null : Math.floor(index / size) + 1;
}

export function methodKey(platform: GuidePlatform) {
  switch (platform) {
    case 't3code':
    case 'orca': return 'link';
    case 'claude_manager': return 'desktop';
    case 'claude_cli': return 'cli';
    case 'gemini_desktop': return 'login';
    case 'codex': return 'codex';
    case 'kiro': return 'kiro';
    case 'grok':
    case 'zcode': return 'key';
    case 'windsurf': return 'devin';
    case 'zed': return 'token';
    default: return 'standard';
  }
}

export function actionKey(platform: GuidePlatform) {
  switch (platform) {
    case 't3code':
    case 'orca': return 'linked';
    case 'claude_cli': return 'cli';
    case 'workbuddy':
    case 'codebuddy_cn': return 'launch';
    case 'antigravity':
    case 'codex':
    case 'qoder':
    case 'qoder_cn': return 'choose';
    default: return 'switch';
  }
}
