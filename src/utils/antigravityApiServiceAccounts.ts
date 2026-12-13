import type { TFunction } from 'i18next';
import type { Account } from '../types/account';
import type { CodexAccount } from '../types/codex';
import type { CodexLocalAccessCollection } from '../types/codexLocalAccess';
import { getAntigravityTierBadge } from './account.ts';
import { acpRuntimeIssue } from './acpRuntime.ts';

export function antigravityApiServiceAccounts(
  accounts: readonly Account[],
  collection: Pick<CodexLocalAccessCollection, 'accountIds' | 'gatewayMode' | 'antigravityAccountModels'> | null,
): CodexAccount[] {
  const prefix = 'antigravity-oauth:';
  const sources = new Map(accounts.map((account) => [`${prefix}${account.id}`, account]));
  const members = new Set(collection?.accountIds.filter((id) => id.startsWith(prefix)));
  const rows: CodexAccount[] = [];
  for (const id of new Set([...sources.keys(), ...members])) {
    const source = sources.get(id);
    if (!members.has(id) && (!source || source.pending_oauth || source.disabled || collection?.gatewayMode === 'sidecar')) {
      continue;
    }
    const tier = getAntigravityTierBadge(source?.quota);
    rows.push({
      id,
      email: source?.email ?? '',
      account_name: source?.name,
      auth_mode: 'apikey',
      api_credential_kind: 'antigravity_oauth',
      api_provider_name: 'Antigravity',
      api_model_catalog: collection?.antigravityAccountModels?.[id]?.map((model) => `antigravity/${model.id}`),
      plan_type: tier.rawTier,
      service_source_plan_badge: { label: tier.label, className: tier.className },
      tokens: { id_token: '', access_token: '' },
      tags: source?.tags,
      created_at: source?.created_at ?? 0,
      last_used: source?.last_used ?? 0,
    });
  }
  return rows;
}

export function antigravityMemberError(t: TFunction, error: unknown): string {
  const runtime = acpRuntimeIssue(error);
  if (runtime) return t(`acpRuntime.${runtime}`);
  const message = String(error).replace(/^Error:\s*/, '');
  switch (message) {
    case 'ANTIGRAVITY_ACP_NATIVE_REQUIRED':
      return t('codex.localAccess.antigravityNativeRequired');
    case 'ANTIGRAVITY_ACP_MODEL_DISCOVERY_TIMEOUT':
      return t('wakeup.errorUi.acpProbeTimeout');
    case 'ANTIGRAVITY_ACP_SOURCE_UNAVAILABLE':
    case 'antigravity_acp_authentication_required':
    case 'antigravity_acp_identity_mismatch':
      return t('wakeup.errorUi.acpAuthRequired');
    case 'ANTIGRAVITY_ACP_NO_MODELS':
      return t('codex.localAccess.antigravityNoModels');
    default:
      return message;
  }
}
