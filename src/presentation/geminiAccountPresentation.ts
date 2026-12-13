import type { TFunction } from 'i18next';
import type { UnifiedAccountPresentation, UnifiedQuotaMetric } from './platformAccountPresentation';
import type { GeminiDesktopAccount, GeminiSwitchResult, GeminiUsageSnapshot } from '../types/geminiDesktop';

const TIER_TONES: ReadonlyMap<string, string> = new Map([
  ['Free', 'basic'],
  ['Plus', 'lite'],
  ['Pro', 'tier1'],
  ['Ultra', 'tier2'],
  ['Neon', 'neon'],
  ['BASIC_USER', 'basic'],
  ['LITE_USER', 'lite'],
  ['TIER1', 'tier1'],
  ['TIER2', 'tier2'],
  ['TIER_NEON', 'neon'],
]);

export const GEMINI_USAGE_URL = 'https://gemini.google.com/usage';
export const GEMINI_DOWNLOAD_URL = 'https://gemini.google/desktop/';

export function getGeminiSwitchSessionNotice(result: GeminiSwitchResult) {
  if (result.launch_error) return { kind: 'error', key: 'geminiDesktop.switchLaunchFailed' } as const;
  if (result.session_status === 'login_required') return { kind: 'info', key: 'geminiDesktop.sessionLoginRequired' } as const;
  if (result.session_status === 'rejected') return { kind: 'error', key: 'geminiDesktop.sessionRejected' } as const;
  if (result.session_status === 'unconfirmed') return { kind: 'info', key: 'geminiDesktop.sessionUnconfirmed' } as const;
  return undefined;
}

export function getGeminiAccountIdentity(account: Pick<GeminiDesktopAccount, 'email' | 'display_name' | 'user_alias'>) {
  return account.email || account.display_name || account.user_alias || '';
}

export function getGeminiTierBadge(account: Partial<Pick<GeminiDesktopAccount, 'plan_tier' | 'usage' | 'pending_oauth'>>) {
  const raw = account.pending_oauth ? null : account.usage?.user_tier || account.plan_tier || null;
  return { raw, tone: raw ? TIER_TONES.get(raw) ?? 'neutral' : 'neutral' };
}

export function getGeminiTierClass(tier: ReturnType<typeof getGeminiTierBadge>) {
  return `raw-value gemini-desktop-tier gemini-desktop-tier-${tier.tone}`;
}

export function getGeminiTierPresentation(tier: ReturnType<typeof getGeminiTierBadge>, t: (key: string) => string) {
  const label = tier.raw ?? t('common.unknown');
  return { label, title: label, className: getGeminiTierClass(tier) };
}

export function getGeminiUsedPercent(value: number | null | undefined): number | null {
  return value != null && Number.isFinite(value) ? Math.trunc(Math.max(0, Math.min(100, value))) : null;
}

export function getGeminiProgressTone(percent: number | null) {
  if (percent == null) return 'unknown';
  if (percent >= 90) return 'high';
  if (percent >= 70) return 'medium';
  return 'low';
}

export function formatGeminiResetTime(seconds: number | null | undefined, locale: string, weekly = false) {
  if (seconds == null || !Number.isFinite(seconds)) return null;
  const date = new Date(seconds * 1000);
  if (!Number.isFinite(date.getTime())) return null;
  return new Intl.DateTimeFormat(locale, {
    ...(weekly ? { month: 'long', day: 'numeric' } as const : {}),
    hour: '2-digit',
    minute: '2-digit',
    hourCycle: 'h23',
  }).format(date);
}

export function formatGeminiCredits(credits: number | null | undefined, locale: string) {
  return credits != null && Number.isFinite(credits) ? new Intl.NumberFormat(locale).format(credits) : null;
}

export function buildGeminiAccountPresentation(
  account: GeminiDesktopAccount,
  locale: string,
  lastSuccessfulUsage?: GeminiUsageSnapshot,
) {
  const usage = account.usage;
  const snapshot = usage?.status === 'ok' ? usage : lastSuccessfulUsage;
  const windows = [
    { kind: 'fiveHour', source: snapshot?.five_hour },
    { kind: 'weekly', source: snapshot?.weekly },
  ] as const;
  return {
    tier: getGeminiTierBadge(account),
    workspace: account.is_workspace_user ?? usage?.is_workspace_user ?? snapshot?.is_workspace_user ?? false,
    status: account.pending_oauth ? 'pending'
      : account.needs_reauth || usage?.status === 'auth_required' ? 'reauth'
        : usage?.status === 'ok' ? 'ok' : 'unavailable',
    stale: Boolean(snapshot && usage?.status !== 'ok'),
    usage: snapshot,
    windows: windows.map(({ kind, source }) => {
      const percent = getGeminiUsedPercent(source?.pct_used);
      return {
        kind,
        percent,
        tone: getGeminiProgressTone(percent),
        reset: formatGeminiResetTime(source?.refreshes_at, locale, kind === 'weekly'),
        source,
      };
    }),
    credits: formatGeminiCredits(snapshot?.overage_credits?.credits_remaining, locale),
  };
}

export type GeminiAccountPresentation = ReturnType<typeof buildGeminiAccountPresentation>;

export function presentGeminiAccount(
  account: GeminiDesktopAccount,
  t: TFunction,
  locale = 'en',
  lastSuccessfulUsage?: GeminiUsageSnapshot,
): UnifiedAccountPresentation {
  const { tier, windows, credits, status, stale } = buildGeminiAccountPresentation(account, locale, lastSuccessfulUsage);
  const badge = getGeminiTierPresentation(tier, t);
  const quotaItems: UnifiedQuotaMetric[] = windows.map(({ kind, percent, reset, tone }) => ({
    key: kind,
    label: t(`geminiDesktop.${kind}`),
    percentage: percent ?? 0,
    quotaClass: tone === 'high' ? 'low' : tone === 'low' ? 'high' : tone,
    valueText: percent == null ? '—' : t('geminiDesktop.usedPercent', { percent }),
    resetText: t('geminiDesktop.resetTime', { time: reset ?? '—' }),
    showProgress: percent != null,
  }));
  quotaItems.push({
    key: 'credits',
    label: t('geminiDesktop.aiCredits'),
    percentage: 0,
    quotaClass: 'unknown',
    valueText: t('geminiDesktop.remainingCredits', { credits: credits ?? '—' }),
    showProgress: false,
  });
  return {
    id: account.id,
    displayName: getGeminiAccountIdentity(account) || t('common.unknown'),
    planLabel: badge.label,
    planTitle: badge.title,
    planClass: badge.className,
    quotaItems,
    sublineText: status === 'pending' ? t('geminiDesktop.authorizationPending')
      : status === 'reauth' ? t('geminiDesktop.authorizationRequired')
        : stale ? t('geminiDesktop.staleUsage') : undefined,
  };
}
