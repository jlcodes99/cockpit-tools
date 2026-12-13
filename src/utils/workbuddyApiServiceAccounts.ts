import type { CodexAccount } from '../types/codex';
import type { CodexLocalAccessCollection } from '../types/codexLocalAccess';
import { getWorkbuddyAccountDisplayName, type WorkbuddyAccount } from '../types/workbuddy';
import { getCodebuddySuitePlanBadge } from '../presentation/codebuddyPlanBadge';

const MEMBER_PREFIX = 'workbuddy-oauth:';

export function workbuddyApiServiceAccounts(
  accounts: readonly WorkbuddyAccount[],
  collection: CodexLocalAccessCollection | null,
): CodexAccount[] {
  const members = new Set(collection?.accountIds.filter((id) => id.startsWith(MEMBER_PREFIX)));
  const sources = new Map(accounts.map((account) => [`${MEMBER_PREFIX}${account.id}`, account]));
  const rows: CodexAccount[] = [];
  for (const id of new Set([...sources.keys(), ...members])) {
    const source = sources.get(id);
    if (!members.has(id) && (!source || source.enterprise_id?.trim() || collection?.gatewayMode === 'sidecar')) continue;
    const plan = getCodebuddySuitePlanBadge('workbuddy', source ?? {});
    rows.push({
      id,
      email: source?.email ?? '',
      account_name: source ? getWorkbuddyAccountDisplayName(source) : undefined,
      auth_mode: 'apikey',
      api_credential_kind: 'workbuddy_acp',
      api_credential_ref: id.slice(MEMBER_PREFIX.length),
      api_provider_name: 'WorkBuddy',
      api_model_catalog: collection?.workbuddyAccountModels?.[id]?.map((model) => `workbuddy/${model.id}`),
      plan_type: plan.label,
      service_source_plan_badge: plan,
      tokens: { id_token: '', access_token: '' },
      tags: source?.tags ?? undefined,
      created_at: source?.created_at ?? 0,
      last_used: 0,
    });
  }
  return rows;
}
