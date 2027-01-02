import type { TFunction } from 'i18next';
import type { Account } from '../../../types/account';
import type { CodexAccount } from '../../../types/codex';
import type { CodebuddyCliLogin } from '../../../stores/useCodebuddyCliLoginStore';
import { presentCodebuddyCli } from '../../../presentation/codebuddyCli';
import type { AcpSource } from '../../../services/acpCodexService';
import { getSnapshotPlanBadge, planFields } from '../../../presentation/platformPlanBadge';
import {
  buildAntigravityAccountPresentation,
  type UnifiedAccountPresentation,
} from '../../../presentation/platformAccountPresentation';
import { getPlatformLabel } from '../../../utils/platformLabel';

// Keep the Codex destination and account ID, but never interpret a linked account as a Codex subscription.
export function linkedPresentation(
  account: CodexAccount, source: AcpSource,
  sources: { workbuddy: Map<string, CodebuddyCliLogin>; antigravity: Map<string, Account> },
  t: TFunction, now: number, locale: string,
): UnifiedAccountPresentation {
  const platform = source.platform === 'workbuddy' ? 'codebuddy_cli' : source.platform;
  const origin = { id: account.id, planPlatform: platform, sublineText: getPlatformLabel(platform, t) } as const;
  if (source.platform === 'antigravity') {
    const ag = sources.antigravity.get(source.sourceId);
    if (ag) return { ...buildAntigravityAccountPresentation(ag, [], t, now), ...origin };
  } else {
    const cli = sources.workbuddy.get(source.sourceId);
    if (cli) {
      const info = presentCodebuddyCli(cli, t, locale);
      return { ...info, ...origin, sublineText: [origin.sublineText, info.sublineText].filter(Boolean).join(' · ') };
    }
  }
  return {
    ...origin, displayName: account.account_name || account.email,
    ...planFields(getSnapshotPlanBadge(source.platform, source.sourceId, account.plan_type, t)),
    quotaItems: [],
  };
}
