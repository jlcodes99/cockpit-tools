import type { CodebuddyCliLogin } from '../stores/useCodebuddyCliLoginStore';
import type { CodexAccount } from '../types/codex';
import type { CodexLocalAccessCollection } from '../types/codexLocalAccess';
import { getWorkbuddyAccountDisplayName, type WorkbuddyAccount } from '../types/workbuddy';
import { getCodebuddySuitePlanBadge, getCodebuddySuiteSnapshotPlanBadge } from '../presentation/codebuddyPlanBadge';

const MEMBER_PREFIX = 'workbuddy-oauth:';

export function workbuddyApiServiceAccounts(
  accounts: readonly (WorkbuddyAccount | CodebuddyCliLogin)[],
  collection: CodexLocalAccessCollection | null,
): CodexAccount[] {
  const members = new Set(collection?.accountIds.filter((id) => id.startsWith(MEMBER_PREFIX)));
  const sources = new Map(accounts.map((account) => [`${MEMBER_PREFIX}${account.id}`, account]));
  const rows: CodexAccount[] = [];
  for (const id of new Set([...sources.keys(), ...members])) {
    const item = sources.get(id);
    const login = item && 'needsLogin' in item ? item : undefined;
    const source = item && !('needsLogin' in item) ? item : undefined;
    if (!members.has(id) && (!item || source?.enterprise_id?.trim() || collection?.gatewayMode === 'sidecar')) continue;
    const plan = login ? getCodebuddySuiteSnapshotPlanBadge('codebuddy_cli', login.planType)
      : getCodebuddySuitePlanBadge('workbuddy', source ?? {});
    rows.push({
      id,
      email: login?.name ?? source?.email ?? '',
      account_name: login?.name ?? (source ? getWorkbuddyAccountDisplayName(source) : undefined),
      auth_mode: 'apikey',
      api_credential_kind: 'workbuddy_acp',
      api_credential_ref: id.slice(MEMBER_PREFIX.length),
      api_provider_name: 'CodeBuddy CLI',
      api_model_catalog: collection?.workbuddyAccountModels?.[id]?.map((model) => `workbuddy/${model.id}`),
      plan_type: plan.label,
      service_source_plan_badge: plan,
      tokens: { id_token: '', access_token: '' },
      tags: source?.tags ?? undefined,
      created_at: login?.signedInAt ? Math.floor(login.signedInAt / 1000) : source?.created_at ?? 0,
      last_used: 0,
    });
  }
  return rows;
}
