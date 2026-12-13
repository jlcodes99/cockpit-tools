import type { QuotaData } from '../types/account';

export type AntigravitySubscriptionTier = 'ULTRA' | 'PRO' | 'FREE' | 'UNKNOWN';

export interface AntigravityTierBadge {
  tier: AntigravitySubscriptionTier;
  label: string;
  className: string;
  rawTier?: string;
}

export default function getAntigravityTierBadge(
  quota?: Pick<QuotaData, 'subscription_tier'>,
): AntigravityTierBadge;
