import type { QuotaData } from '../types/account';
import type { PlatformId } from '../types/platform';
import type { GeminiDesktopAccount } from '../types/geminiDesktop';
import type { KiroAccount } from '../types/kiro';
import type { WindsurfAccount } from '../types/windsurf';
import type { CodebuddySuitePlanSource } from '../types/codebuddy-suite';
import { getT3codePlanBadge, type T3CodeAccount, type T3CodeDriverKind } from '../types/t3code';
import { getAntigravityTierBadge } from '../utils/account';
import {
  codexSnapshotPlanPlatform, getCodexPlanBadgePresentation, getCodexSubscriptionBadge,
  isCodexChatgptPlanAccount, isCodexPendingOAuthAccount,
  type CodexAccount,
} from '../types/codex';
import { getCodexServiceAccountDisplay, getCodexServiceSourceId } from '../utils/chatgptPlanOverview';
import { withCodexPlanBadgeStyle, type CodexPlanBadgeStyle } from '../utils/codexPreferences';
import { getGeminiTierBadge, getGeminiTierPresentation } from './geminiAccountPresentation';
import { getCodebuddySuitePlanBadge, getCodebuddySuiteSnapshotPlanBadge, type CodebuddySuitePlatform } from './codebuddyPlanBadge';
import {
  getClaudePlanPresentation, getCursorPlanPresentation, getGitHubCopilotPlanPresentation,
  getKiroPlanPresentation, getTraePlanPresentation, getWindsurfPlanPresentation,
} from './editorPlanBadge';
import {
  getGrokPlanPresentation, getMinimaxCodePlanPresentation, getQoderPlanPresentation,
  getGrokPlanPresentationForLabel, getMinimaxCodePlanPresentationForLabel, getQoderPlanPresentationForLabel,
  getZcodePlanPresentation, getZedPlanPresentation,
} from './providerPlanBadge';

type Translate = {
  (key: string): string;
  (key: string, defaultValue: string): string;
};
type PlanBadge = { label: string; className: string; title?: string };
type AccountPlatform = Exclude<PlatformId, 'codex_api_service' | 'orca'>;

function antigravityPlan(account: { quota?: Pick<QuotaData, 'subscription_tier'> }) {
  const { label, className, rawTier } = getAntigravityTierBadge(account.quota);
  return { label, className, title: rawTier || label };
}

export function getCodexAccountPlanPresentation(account: CodexAccount, t: Translate, style?: CodexPlanBadgeStyle) {
  const display = getCodexServiceAccountDisplay(account);
  const badge = isCodexPendingOAuthAccount(display)
    ? { label: t('codex.pendingAuth.badge', '待授权'), className: 'pending-auth' }
    : getCodexPlanBadgePresentation(display);
  const unlinked = isCodexChatgptPlanAccount(account) && getCodexServiceSourceId(account) === account.id
    && !account.plan_type?.trim() && !account.service_source_plan_badge;
  return {
    label: unlinked ? t('chatgptPlan.title') : badge.label,
    className: withCodexPlanBadgeStyle(badge.className, style),
  };
}

function t3codePlan(account: T3CodeAccount, t: Translate) {
  const label = getT3codePlanBadge(account, t('t3code.planUnlinked'));
  const className = /enterprise|team/i.test(label) ? 'enterprise'
    : /trial/i.test(label) ? 'trial'
    : /pro|plus|ultra|ultimate/i.test(label) ? 'pro'
    : /free/i.test(label) ? 'free' : 'unknown';
  return { label, className };
}

/** The overview has live provider metadata in addition to the account's subscription. */
export function getCodexOverviewPlanBadge(
  plan: { planLabel: string; planClass: string },
  provider: {
    isCockpitAccount: boolean; officialApi: boolean; isSponsorApiKeyAccount: boolean;
    isQuotaAwareApiKeyAccount: boolean; providerName?: string;
  },
) {
  if (provider.isCockpitAccount) return { label: 'Cockpit', className: 'codex-cockpit' };
  if (!provider.officialApi && provider.isSponsorApiKeyAccount) {
    return { label: provider.providerName ?? plan.planLabel, className: 'sponsor-api' };
  }
  return {
    label: plan.planLabel,
    className: !provider.officialApi && provider.isQuotaAwareApiKeyAccount ? 'new-api-exclusive' : plan.planClass || 'unknown',
  };
}

const suite = (platform: CodebuddySuitePlatform) => (account: CodebuddySuitePlanSource) =>
  getCodebuddySuitePlanBadge(platform, account);

// Use the owning platform, including when another client hosts the account.
const resolvers = {
  antigravity: antigravityPlan,
  antigravity_ide: antigravityPlan,
  codex: getCodexAccountPlanPresentation,
  gemini_desktop: (account: GeminiDesktopAccount, t: Translate) => getGeminiTierPresentation(getGeminiTierBadge(account), t),
  claude_manager: getClaudePlanPresentation,
  'github-copilot': getGitHubCopilotPlanPresentation,
  windsurf: (account: WindsurfAccount) => getWindsurfPlanPresentation(account),
  kiro: (account: KiroAccount) => getKiroPlanPresentation(account),
  cursor: getCursorPlanPresentation,
  grok: getGrokPlanPresentation,
  codebuddy: suite('codebuddy'),
  codebuddy_cn: suite('codebuddy_cn'),
  codebuddy_cli: (account: { planType?: string | null }) => getCodebuddySuiteSnapshotPlanBadge('codebuddy_cli', account.planType),
  workbuddy: suite('workbuddy'),
  workbuddy_ai: suite('workbuddy_ai'),
  zcode: getZcodePlanPresentation,
  t3code: t3codePlan,
  minimaxcode: getMinimaxCodePlanPresentation,
  qoder: getQoderPlanPresentation,
  qoder_cn: getQoderPlanPresentation,
  zed: getZedPlanPresentation,
  trae: getTraePlanPresentation,
  trae_cn: getTraePlanPresentation,
  trae_solo: getTraePlanPresentation,
  trae_solo_cn: getTraePlanPresentation,
} satisfies Record<AccountPlatform, (account: never, t: Translate) => PlanBadge>;

export function isPlanPlatform(value: string): value is AccountPlatform {
  return Object.prototype.hasOwnProperty.call(resolvers, value);
}

export function getPlatformPlanBadge<P extends AccountPlatform>(
  platform: P, account: Parameters<(typeof resolvers)[P]>[0], t: Translate,
): PlanBadge {
  const resolve = resolvers[platform] as (source: typeof account, translate: Translate) => PlanBadge;
  return resolve(account, t);
}

/** Only use for provider bindings and recycle summaries that lack a live account. */
export function getSnapshotPlanBadge(
  driver: T3CodeDriverKind | 'gemini_desktop' | 'codebuddy_cli', accountId: string | undefined, raw: string | null | undefined, t: Translate,
): PlanBadge {
  const platform = driver === 'codex' ? codexSnapshotPlanPlatform(accountId) : driver;
  const value = raw?.trim();
  const plan = value && value.toLowerCase() !== 'unknown' ? value : undefined;
  switch (platform) {
    case 'antigravity':
      return antigravityPlan({ quota: { subscription_tier: plan } });
    case 'gemini_desktop':
      return getGeminiTierPresentation(getGeminiTierBadge({ plan_tier: plan }), t);
    case 'codebuddy':
    case 'codebuddy_cn':
    case 'codebuddy_cli':
    case 'workbuddy':
    case 'workbuddy_ai':
      return getCodebuddySuiteSnapshotPlanBadge(platform, plan);
    case 'qoder':
    case 'qoder_cn':
      return getQoderPlanPresentationForLabel(plan);
    case 'grok':
      return getGrokPlanPresentationForLabel(plan, t);
    case 'minimaxcode':
      return getMinimaxCodePlanPresentationForLabel(plan, t);
    case 'claudeAgent':
      if (!plan) return { label: t('common.unknown'), className: 'unknown' };
      return getClaudePlanPresentation({ plan_type: plan }, t);
    case 'codex': {
      if (!plan) return { label: '—', className: 'unknown', title: t('common.unknown') };
      const badge = getCodexSubscriptionBadge({ plan_type: plan });
      return { label: badge.label, className: withCodexPlanBadgeStyle(badge.className) };
    }
  }
}

/** Carry the platform's existing badge styling into cross-platform account surfaces. */
export function preservePlanBadgeText(platform: string) {
  return ['cursor', 'windsurf', 'qoder', 'qoder_cn', 'grok'].includes(platform) || platform.startsWith('trae');
}

export function platformPlanBadgeClasses(platform: PlatformId | undefined, planClass: string) {
  const base = `tier-badge ${planClass}`;
  if (platform === 'codex') return base + ' codex-account-plan-badge';
  if (platform === 'antigravity' || platform === 'antigravity_ide') return base + ' antigravity-account-plan-badge';
  if (platform === 'gemini_desktop') return base;
  const raw = platform && preservePlanBadgeText(platform);
  return base + ' account-picker-plan' + (raw ? ' raw-value' : '');
}

export function planFields({ label, className, title }: PlanBadge) {
  return { planLabel: label, planClass: className, ...(title ? { planTitle: title } : {}) };
}
