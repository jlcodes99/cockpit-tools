import { resolveCodebuddySuiteTierBadgeClass } from '../types/codebuddy-suite';
import { getGrokPlanBadge, getGrokPlanBadgeClass, type GrokAccount } from '../types/grok';
import { getMinimaxCodePlanBadge, type MinimaxCodeAccount } from '../types/minimaxCode';
import { getQoderPlanBadge, resolveQoderPlanBadgeClass, type QoderAccount } from '../types/qoder';
import { getZcodePlanBadge, type ZcodeAccount } from '../types/zcode';
import { getZedPlanBadge, getZedPlanTone, type ZedAccount } from '../types/zed';

type PlanLabel = string | null | undefined;
type Translate = (key: string) => string;
type PlanPresentation = { label: string; className: string };

export function getQoderPlanPresentationForLabel(raw: PlanLabel): PlanPresentation {
  const label = raw?.trim() || 'UNKNOWN';
  return { label, className: resolveQoderPlanBadgeClass(label) };
}

export function getQoderPlanPresentation(account: QoderAccount): PlanPresentation {
  return getQoderPlanPresentationForLabel(getQoderPlanBadge(account));
}

export function getGrokPlanPresentationForLabel(raw: PlanLabel, t: Translate, account?: GrokAccount): PlanPresentation {
  const plan = raw?.trim() || '';
  return { label: plan || t('common.none'), className: getGrokPlanBadgeClass(plan, account) };
}

export function getGrokPlanPresentation(account: GrokAccount, t: Translate): PlanPresentation {
  return getGrokPlanPresentationForLabel(getGrokPlanBadge(account), t, account);
}

export function getZcodePlanPresentationForLabel(raw: PlanLabel): PlanPresentation {
  const label = raw?.trim() || 'UNKNOWN';
  return { label, className: resolveCodebuddySuiteTierBadgeClass(label) };
}

export function getZcodePlanPresentation(account: ZcodeAccount): PlanPresentation {
  return getZcodePlanPresentationForLabel(getZcodePlanBadge(account));
}

export function getMinimaxCodePlanPresentationForLabel(raw: PlanLabel, t: Translate): PlanPresentation {
  return { label: raw?.trim() || t('common.unknown'), className: 'free' };
}

export function getMinimaxCodePlanPresentation(account: MinimaxCodeAccount, t: Translate): PlanPresentation {
  return getMinimaxCodePlanPresentationForLabel(getMinimaxCodePlanBadge(account), t);
}

export function getZedPlanPresentation(account: ZedAccount): PlanPresentation {
  return { label: getZedPlanBadge(account), className: getZedPlanTone(account.plan_raw) };
}
