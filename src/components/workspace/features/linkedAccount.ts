import type { TFunction } from 'i18next';
import type { Account } from '../../../types/account';
import type { CodexAccount } from '../../../types/codex';
import { getWorkbuddyAccountDisplayName, type WorkbuddyAccount } from '../../../types/workbuddy';
import { getWorkbuddyCredits } from '../../../utils/workbuddyCredits';
import type { AcpSource } from '../../../services/acpCodexService';
import { getSnapshotPlanBadge, planFields } from '../../../presentation/platformPlanBadge';
import {
  buildAntigravityAccountPresentation,
  buildWorkbuddyAccountPresentation,
  type UnifiedAccountPresentation,
} from '../../../presentation/platformAccountPresentation';
import { getPlatformLabel } from '../../../utils/platformLabel';

// Keep the Codex destination and account ID, but never interpret a linked account as a Codex subscription.
export function linkedPresentation(
  account: CodexAccount, source: AcpSource,
  sources: { workbuddy: Map<string, WorkbuddyAccount>; antigravity: Map<string, Account> },
  t: TFunction, now: number, locale: string,
): UnifiedAccountPresentation {
  const origin = { id: account.id, planPlatform: source.platform, sublineText: getPlatformLabel(source.platform, t) };
  if (source.platform === 'antigravity') {
    const ag = sources.antigravity.get(source.sourceId);
    if (ag) return { ...buildAntigravityAccountPresentation(ag, [], t, now), ...origin };
  } else {
    const wb = sources.workbuddy.get(source.sourceId);
    if (wb) {
      const info = buildWorkbuddyAccountPresentation(wb, t, true);
      const { left } = getWorkbuddyCredits(wb, now);
      const format = new Intl.NumberFormat(locale, { maximumFractionDigits: 2 });
      return {
        ...info, ...origin, displayName: getWorkbuddyAccountDisplayName(wb),
        quotaItems: left == null ? info.quotaItems : [
          { key: 'credits', label: t('workbuddy.credits.total'), valueText: format.format(left),
            percentage: 0, quotaClass: 'neutral', showProgress: false, left },
          ...info.quotaItems,
        ],
      };
    }
  }
  return {
    ...origin, displayName: account.account_name || account.email,
    ...planFields(getSnapshotPlanBadge(source.platform, source.sourceId, account.plan_type, t)),
    quotaItems: [],
  };
}
