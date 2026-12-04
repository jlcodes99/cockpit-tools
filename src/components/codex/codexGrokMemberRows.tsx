import type { GrokAccount } from "../../types/grok";
import { getCodexPlanFilterKey, isCodexAgentIdentityAccount, isCodexEffectiveFreePlan, type CodexAccount } from "../../types/codex";
import { getCodexServiceEndpoint } from "../../utils/chatgptPlanOverview";

const GROK_MEMBER_ROW_ID_PREFIX = "grok:";

export function isGrokMemberRowId(accountId: string): boolean {
  return accountId.startsWith(GROK_MEMBER_ROW_ID_PREFIX);
}

export function groupLegacyGrokMemberBindings(
  accounts: readonly CodexAccount[],
  grokAccounts: readonly GrokAccount[] | null,
): Map<string, string[]> {
  const byRowId = new Map<string, string[]>();
  if (!grokAccounts) return byRowId;
  const sourceIds = new Set(grokAccounts.map((account) => account.id));
  const byEmail = new Map<string, string[]>();
  for (const account of accounts) {
    const sourceId = account.upstream_grok_account_id?.trim();
    const email = account.email?.trim().toLowerCase();
    if (!sourceId || sourceIds.has(sourceId) || !email?.includes("@") || email === "unknown@grok.local") continue;
    if (byRowId.has(account.id)) continue;
    const ids = byEmail.get(email) ?? [];
    ids.push(account.id);
    byEmail.set(email, ids);
    byRowId.set(account.id, ids);
  }
  return byRowId;
}

/** 每次渲染合并最新的跨平台行，源账号已删除的代理行保留用于移除成员。 */
export function selectCodexLocalAccessMemberRows(input: {
  codexAccounts: CodexAccount[];
  grokRows: CodexAccount[];
  grokAccounts: GrokAccount[];
  manageGrok: boolean;
  showCodexPlatform: boolean;
  showGrokPlatform: boolean;
  restrictFreeAccounts: boolean;
  isSelected: (account: CodexAccount) => boolean;
  legacyGrokBindings?: ReadonlyMap<string, string[]>;
  selectedEndpointIds?: ReadonlySet<string>;
}): CodexAccount[] {
  const sourceIds = new Set(input.grokAccounts.map((account) => account.id));
  const rows = new Map<string, CodexAccount>();
  for (const account of [...input.codexAccounts, ...input.grokRows]) {
    const isGrokRow = isGrokMemberRowId(account.id);
    const upstreamId = account.upstream_grok_account_id?.trim();
    if ((isGrokRow || upstreamId) ? !input.showGrokPlatform : !input.showCodexPlatform) continue;
    if (input.manageGrok && !isGrokRow && upstreamId && sourceIds.has(upstreamId)) continue;
    const endpoint = getCodexServiceEndpoint(account);
    if (input.restrictFreeAccounts && !isCodexAgentIdentityAccount(endpoint)
      && isCodexEffectiveFreePlan(endpoint) && !input.isSelected(account)) continue;

    const key = input.legacyGrokBindings?.get(account.id)?.[0] ?? account.id;
    const previous = rows.get(key);
    if (!previous || (!input.selectedEndpointIds?.has(previous.id) && input.selectedEndpointIds?.has(account.id))) {
      rows.set(key, account);
    }
  }
  return [...rows.values()];
}

/**
 * 把 Grok 平台账号映射成成员列表行。
 *
 * 行 ID 使用 `grok:` 前缀与真实 Codex 账号区分；真正的选中值始终是宿主创建的
 * 供应商账号 ID，因此这里只负责展示与筛选，不参与保存。
 */
export function buildGrokMemberRowAccounts(input: {
  accounts: GrokAccount[];
  searchQuery: string;
  tagFilterActive: boolean;
  groupFilterActive: boolean;
  requireValidAccounts: boolean;
  selectedTypes: Set<string>;
}): CodexAccount[] {
  // Grok 账号没有 Codex 标签/分组：这两类筛选生效时不参与匹配。
  if (input.tagFilterActive || input.groupFilterActive) {
    return [];
  }
  const queryText = input.searchQuery.trim().toLowerCase();
  return input.accounts
    .filter((account) => {
      if (queryText) {
        const haystack = `${account.email} ${account.plan_type ?? ""}`.toLowerCase();
        if (!haystack.includes(queryText)) {
          return false;
        }
      }
      if (
        input.requireValidAccounts &&
        account.status &&
        account.status !== "normal"
      ) {
        return false;
      }
      if (input.selectedTypes.size > 0) {
        const planKey = getCodexPlanFilterKey({
          plan_type: account.plan_type ?? account.quota?.subscriptionTier,
        } as CodexAccount);
        if (!input.selectedTypes.has(planKey)) {
          return false;
        }
      }
      return true;
    })
    .map(
      (account) =>
        ({
          id: `${GROK_MEMBER_ROW_ID_PREFIX}${account.id}`,
          email: account.email,
          account_name: account.email && account.email !== "unknown@grok.local"
            ? undefined
            : [account.first_name, account.last_name].filter(Boolean).join(" "),
          auth_mode: "apikey",
          api_provider_id: "grok",
          api_provider_name: "Grok",
          plan_type: account.plan_type ?? account.quota?.subscriptionTier,
          api_model_catalog: [],
          upstream_grok_account_id: account.id,
          tokens: {
            id_token: "",
            access_token: "",
            refresh_token: null,
          },
          created_at: account.created_at,
          last_used: account.last_used,
        }) as unknown as CodexAccount,
    );
}
