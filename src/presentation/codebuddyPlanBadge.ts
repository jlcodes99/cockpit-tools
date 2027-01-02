import { resolveCodebuddySuiteTierBadgeClass, type CodebuddySuitePlanSource } from '../types/codebuddy-suite';
import { getPlanBadge } from '../utils/codebuddy-suite/quota-model';
import { getWorkbuddyAiPlan } from '../utils/workbuddyCredits';

export type CodebuddySuitePlatform = 'codebuddy' | 'codebuddy_cn' | 'codebuddy_cli' | 'workbuddy' | 'workbuddy_ai';

export function getCodebuddySuitePlanBadge(platform: CodebuddySuitePlatform, account: CodebuddySuitePlanSource) {
  if (platform === 'workbuddy_ai') {
    const { label, style } = getWorkbuddyAiPlan(account);
    return { label, className: style };
  }
  const label = getPlanBadge(account);
  return { label, className: resolveCodebuddySuiteTierBadgeClass(label) };
}

export function getCodebuddySuiteSnapshotPlanBadge(platform: CodebuddySuitePlatform, plan?: string | null) {
  return getCodebuddySuitePlanBadge(platform, { plan_type: plan?.trim() });
}
