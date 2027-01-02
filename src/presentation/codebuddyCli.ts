import type { TFunction } from 'i18next';
import type { CodebuddyCliLogin } from '../stores/useCodebuddyCliLoginStore';
import type { WorkbuddyCliCredits } from '../types/codexLocalAccess';
import type { UnifiedAccountPresentation, UnifiedQuotaMetric } from './platformAccountPresentation';
import { getPlatformPlanBadge, planFields } from './platformPlanBadge';

export function cliLoginView(login: CodebuddyCliLogin, credits: WorkbuddyCliCredits): CodebuddyCliLogin {
  const unverified = credits.error === 'identity_mismatch' || credits.error === 'identity_unverified';
  return {
    ...login,
    credits,
    needsLogin: login.needsLogin || unverified || credits.error === 'auth_required',
    planType: unverified ? null : credits.planType ?? login.planType,
  };
}

/** The summary owns the balance. A group may only report its remaining amount. */
export function cliCreditGroups(credits: WorkbuddyCliCredits, t: TFunction) {
  if (credits.remaining == null) return [];
  return (credits.groups ?? []).map(group => {
    const { kind, remaining, total, resetAtMs, expiresAtMs } = group;
    const used = total != null && total > 0 && total >= remaining ? total - remaining : null;
    return {
      key: kind, label: t('workbuddy.credits.' + kind), remain: remaining, total, used,
      usedPercent: used != null && total ? used * 100 / total : null,
      remainPercent: used != null && total ? remaining * 100 / total : null,
      refreshAt: resetAtMs, expireAt: expiresAtMs,
    };
  });
}

export function presentCodebuddyCli(
  account: CodebuddyCliLogin, t: TFunction, locale: string,
): UnifiedAccountPresentation {
  const { credits, needsLogin } = account;
  const format = new Intl.NumberFormat(locale, { maximumFractionDigits: 2 });
  const quotaItems: UnifiedQuotaMetric[] = [];
  if (credits.remaining != null && !needsLogin) {
    quotaItems.push({
      key: 'credits', label: t('workbuddy.credits.total'), valueText: format.format(credits.remaining),
      percentage: 0, quotaClass: 'neutral', showProgress: false, left: credits.remaining,
    });
    for (const group of cliCreditGroups(credits, t)) {
      quotaItems.push({
        key: group.key, label: group.label, valueText: format.format(group.remain),
        percentage: group.usedPercent ?? 0, quotaClass: 'neutral',
        showProgress: group.usedPercent != null, left: group.remain,
        used: group.used ?? undefined, total: group.total ?? undefined,
      });
    }
  }
  return {
    id: account.id, displayName: account.name, planPlatform: 'codebuddy_cli',
    ...planFields(getPlatformPlanBadge('codebuddy_cli', account, t)), quotaItems,
    sublineText: needsLogin ? t('common.shared.oauth.reauthorizationRequired')
      : credits.stale ? t('codex.apiService.workbuddyCli.creditStale')
      : credits.error ? t('codex.apiService.workbuddyCli.creditFailed')
      : credits.remaining == null ? t('codex.apiService.workbuddyCli.creditPending') : undefined,
  };
}
