import type { Account } from '../types/account';
import type { CodexAccount } from '../types/codex';
import type { CodexLocalAccessCollection } from '../types/codexLocalAccess';
import type { WorkbuddyAccount } from '../types/workbuddy';
import { antigravityApiServiceAccounts } from './antigravityApiServiceAccounts';
import { workbuddyApiServiceAccounts } from './workbuddyApiServiceAccounts';
import type { CodebuddyCliLogin } from '../stores/useCodebuddyCliLoginStore';
import { currentWorkbuddyCliBalance, type WorkbuddyCliMembers } from './workbuddyCliQuota';

const ANTIGRAVITY_PREFIX = 'antigravity-oauth:';
const WORKBUDDY_PREFIX = 'workbuddy-oauth:';

export function codexApiServiceAcpSource(id: string) {
  if (id.startsWith(ANTIGRAVITY_PREFIX)) return { platform: 'antigravity' as const, id: id.slice(ANTIGRAVITY_PREFIX.length) };
  if (id.startsWith(WORKBUDDY_PREFIX)) return { platform: 'workbuddy' as const, id: id.slice(WORKBUDDY_PREFIX.length) };
  return null;
}

export function isCodexApiServiceAcpMember(id: string): boolean {
  return codexApiServiceAcpSource(id) !== null;
}

// Match service_health_account_ids. These IDs are for diagnostics only.
function acpHealthMembers(collection: CodexLocalAccessCollection | null) {
  const members = new Set(collection?.accountIds.filter(isCodexApiServiceAcpMember));
  for (const pool of collection?.accountPools ?? []) {
    for (const id of pool.accountIds) if (isCodexApiServiceAcpMember(id)) members.add(id);
  }
  for (const key of collection?.apiKeys ?? []) {
    if (key.providerGateway || key.workbuddyDelegate || key.inheritAccountPool) continue;
    const ids = key.accountIds ?? [];
    if (collection?.boundOauthAccountId && collection.accountIds.length === 0 &&
        ids.length === 1 && key.id === `provider_gateway_${ids[0]}`) continue;
    for (const id of ids) if (isCodexApiServiceAcpMember(id)) members.add(id);
  }
  return members;
}

export function buildCodexApiServiceAccountView(
  codexAccounts: CodexAccount[],
  collection: CodexLocalAccessCollection | null,
  sources: {
    antigravityAccounts: readonly Account[];
    workbuddyAccounts: readonly WorkbuddyAccount[];
    workbuddyCli?: WorkbuddyCliMembers;
    cliLogins?: readonly CodebuddyCliLogin[];
    antigravityChecked: boolean;
    workbuddyChecked: boolean;
  },
) {
  const members = acpHealthMembers(collection);
  const linked = new Set(sources.cliLogins?.map(row => row.id));
  // Existing desktop-only references stay identifiable and removable, but
  // only verified CLI identities are offered for a new binding.
  const rows = [
    ...(sources.cliLogins ?? []).map(login => ({
      ...login,
      planType: sources.workbuddyCli?.get(WORKBUDDY_PREFIX + login.id)?.credits?.planType ?? login.planType,
    })),
    ...sources.workbuddyAccounts.filter(row => !linked.has(row.id) && members.has(WORKBUDDY_PREFIX + row.id)),
  ];
  const acpRows = [
    ...antigravityApiServiceAccounts(sources.antigravityAccounts, collection),
    ...workbuddyApiServiceAccounts(rows.filter(r => linked.has(r.id) || collection?.accountIds.includes(WORKBUDDY_PREFIX + r.id)), collection),
  ];
  const sourceIssues = new Map<string, CodexAccount['service_source_issue']>();
  for (const account of sources.antigravityAccounts) {
    sourceIssues.set(ANTIGRAVITY_PREFIX + account.id,
      account.pending_oauth ? 'auth'
        : account.disabled || account.quota?.is_forbidden ? 'unavailable'
        : account.quota_error || account.quota?.quota_data_stale ? 'unconfirmed' : undefined);
  }
  for (const account of rows) {
    const id = WORKBUDDY_PREFIX + account.id;
    const cli = sources.workbuddyCli?.get(id);
    let issue: CodexAccount['service_source_issue'];
    if (!cli) issue = sources.workbuddyChecked ? 'unavailable' : 'unconfirmed';
    else if (('needsLogin' in account && account.needsLogin) || cli.setupError === 'auth_required'
        || cli.setupError === 'identity_mismatch') issue = 'auth';
    else if (cli.setupError === 'identity_unverified') issue = 'unconfirmed';
    else if (cli.setupError === 'cooldown') issue = 'cooldown';
    else if (cli.setupError) issue = 'unavailable';
    else if (currentWorkbuddyCliBalance(cli) === 0) issue = 'quota';
    sourceIssues.set(id, issue);
  }
  const unconfirmedAccountIds = new Set([...members].filter((id) =>
    !sourceIssues.has(id) && (
      (id.startsWith(ANTIGRAVITY_PREFIX) && !sources.antigravityChecked) ||
      (id.startsWith(WORKBUDDY_PREFIX) && !sources.workbuddyChecked)
    ),
  ));
  // A disabled source can still be referenced by an independent pool. Keep it
  // out of the shared picker, but show its actual state in diagnostics.
  const healthRows = acpRows.filter(({ id }) => sourceIssues.has(id));
  const hidden = new Set([...members].filter((id) => sourceIssues.has(id)));
  for (const row of acpRows) hidden.delete(row.id);
  if (collection && hidden.size) {
    const scope = { ...collection, accountIds: [...hidden] };
    healthRows.push(
      ...antigravityApiServiceAccounts(sources.antigravityAccounts.filter(a => hidden.has(ANTIGRAVITY_PREFIX + a.id)), scope),
      ...workbuddyApiServiceAccounts(rows.filter(a => hidden.has(WORKBUDDY_PREFIX + a.id)), scope),
    );
  }
  return {
    hasAcpMembers: members.size > 0,
    memberAccounts: [
      ...codexAccounts.filter((account) => account.api_credential_kind !== 'workbuddy_acp'
        && account.api_credential_kind !== 'antigravity_acp'),
      ...acpRows,
    ],
    // The member picker retains placeholders so broken references can be removed.
    // Only rows backed by a platform account count as present in health diagnostics.
    healthAccounts: [...codexAccounts, ...healthRows
      .map(row => ({
        ...row,
        service_source_issue: sourceIssues.get(row.id),
        ...(row.id.startsWith(WORKBUDDY_PREFIX) && sources.workbuddyChecked &&
          { service_source_cli_bound: sources.workbuddyCli?.has(row.id) ?? false }),
      }))],
    unconfirmedAccountIds,
  };
}
