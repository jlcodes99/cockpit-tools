import type { TFunction } from 'i18next';
import type { CodexLocalAccessAccountHealth } from '../../types/codexLocalAccess';
import { getCodexQuotaWindows, getCodexSkydiveUsage, getCodexSubscriptionPresentationForAccount, isCodexChatgptPlanAccount, type CodexAccount } from '../../types/codex';
import { getCodexServiceAccountDisplay, type CodexServiceDisplayAccount } from '../../utils/chatgptPlanOverview';
import { getCodexPoolAccountRevokedKind } from '../../utils/codexPoolRevokedStatus';
import { formatCodexQuotaPoolPercent, formatCodexQuotaPoolWindowLabel } from '../../utils/codexQuotaPool';

/** Display metadata can come from the source account. Actions still target the endpoint. */
export function getServiceAccountDetails(account: CodexServiceDisplayAccount, mask: (value: string) => string, t: TFunction) {
  const display = getCodexServiceAccountDisplay(account);
  const proxy = display.egress_proxy;
  const proxyLabel = proxy?.name || proxy?.selectedName || proxy?.sourceName
    || (proxy?.server ? `${proxy.server}${proxy.port ? `:${proxy.port}` : ''}` : undefined);
  return {
    email: display.account_name && display.account_name !== display.email ? mask(display.email) : undefined,
    tags: display.tags?.map(tag => mask(tag)),
    note: display.account_note ? mask(display.account_note) : undefined,
    proxy: proxyLabel ? `${t('codex.proxy.action')} · ${mask(proxyLabel)}` : undefined,
    sourceQuota: isCodexChatgptPlanAccount(account) ? t('chatgptPlan.officialFlow.sourceQuota') : undefined,
    skydiveUsage: account.service_source_display?.skydiveUsage ?? getCodexSkydiveUsage(account),
    windows: getCodexQuotaWindows(display.quota).map(window => ({
      id: window.id,
      label: formatCodexQuotaPoolWindowLabel(window.label, t('codex.localAccess.quotaPool.weeklyShort')),
      value: formatCodexQuotaPoolPercent(window.percentage),
    })),
    subscription: display.subscription_active_until
      ? getCodexSubscriptionPresentationForAccount(display, t) : undefined,
  };
}

export function poolStatus(
  t: TFunction,
  paused: boolean,
  health?: CodexLocalAccessAccountHealth,
  account?: CodexAccount,
  officialBound = false,
) {
  if (paused) return { tone: 'paused', text: t('codex.localAccess.accountPoolHealth.paused') };
  const revokedKind = getCodexPoolAccountRevokedKind(account, { officialBound });
  if (revokedKind === 'deactivated') {
    return {
      tone: 'error',
      text: t('codex.apiService.accountHealth.deactivatedSkipped', '已封禁（已跳过路由）'),
    };
  }
  if (revokedKind === 'revoked') {
    return {
      tone: 'error',
      text: t('codex.apiService.accountHealth.reauthSkipped', '已掉登（已跳过路由）'),
    };
  }
  if (!health) return { tone: 'unknown', text: t('common.unknown') };
  if (health.cooldowns.length) {
    return { tone: 'cooldown', text: t('codex.localAccess.healthCooldown', { count: health.cooldowns.length }) };
  }
  if (!health.available) {
    return { tone: 'error', text: t(health.schedulerReason === 'unauthorized'
      ? 'codex.apiService.accountHealth.authError' : 'codex.apiService.accountHealth.unavailable') };
  }
  return { tone: 'available', text: t('codex.localAccess.healthAvailable') };
}

export const imageStatuses = {
  available: 'codex.localAccess.healthAvailable',
  unavailable: 'codex.localAccess.healthUnavailable',
  disabled: 'common.disabled',
  unknown: 'common.unknown',
} as const;
