import {
  getClaudePlanBadge,
  getClaudePlanBadgeClass,
  type ClaudePlanSource,
} from '../types/claude';
import {
  getGitHubCopilotPlanBadge,
  getGitHubCopilotPlanBadgeClass,
  getGitHubCopilotPlanBadgeLabel,
  type GitHubCopilotPlanSource,
} from '../types/githubCopilot';
import {
  getWindsurfPlanBadgeClass,
  getWindsurfPlanDisplayName,
  getWindsurfResolvedPlanLabel,
  type WindsurfAccount,
} from '../types/windsurf';
import {
  getKiroPlanBadgeClass,
  getKiroPlanDisplayName,
  resolveKiroPlanName,
  type KiroAccount,
} from '../types/kiro';
import {
  getCursorPlanBadgeClass,
  getCursorPlanDisplayName,
  type CursorAccount,
} from '../types/cursor';
import { getTraePlanBadge, getTraePlanBadgeClass, type TraeAccount } from '../types/trae';

export function getClaudePlanPresentation(
  account: ClaudePlanSource,
  t: (key: string, defaultValue: string) => string,
) {
  const plan = getClaudePlanBadge(account);
  return {
    label: plan || t('claude.desktopOAuth.planUnknown', '订阅未知'),
    className: getClaudePlanBadgeClass(plan),
  };
}

export function getGitHubCopilotPlanPresentation(account: GitHubCopilotPlanSource) {
  const badge = getGitHubCopilotPlanBadge(account);
  return {
    label: getGitHubCopilotPlanBadgeLabel(badge),
    className: getGitHubCopilotPlanBadgeClass(badge),
  };
}

export function getWindsurfPlanPresentation(
  account: WindsurfAccount,
  planName = getWindsurfResolvedPlanLabel(account),
) {
  const label = planName || getWindsurfPlanDisplayName(account.plan_type);
  return { label, className: getWindsurfPlanBadgeClass(label) };
}

export function getKiroPlanPresentation(account: KiroAccount, planName = resolveKiroPlanName(account)) {
  const label = planName?.trim() || getKiroPlanDisplayName(account.plan_type);
  return { label, className: getKiroPlanBadgeClass(label) };
}

export function getCursorPlanPresentation(account: CursorAccount) {
  return {
    label: getCursorPlanDisplayName(account),
    className: getCursorPlanBadgeClass(account.membership_type?.trim() || account.plan_type, account),
  };
}

export function getTraePlanPresentation(account: TraeAccount) {
  const label = getTraePlanBadge(account);
  return { label, className: getTraePlanBadgeClass(label) };
}
