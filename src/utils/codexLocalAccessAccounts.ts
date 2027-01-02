import {
  isCodexApiKeyAccount,
  isCodexChatgptPlanAccount,
  isCodexAgentIdentityAccount,
  isCodexPendingOAuthAccount,
  isCodexWebSessionAccount,
  type CodexAccount,
} from '../types/codex.ts';
import type { CodexLocalAccessCollection, CodexLocalAccessImageGenerationPolicy } from '../types/codexLocalAccess';
import { getCodexServiceEndpoint } from './chatgptPlanOverview';

/** Plan grants cannot enable hosted image generation, even in a stale draft. */
export function resolveCodexMemberImagePolicy(
  account: CodexAccount,
  configured?: CodexLocalAccessImageGenerationPolicy,
  official = false,
): CodexLocalAccessImageGenerationPolicy {
  account = getCodexServiceEndpoint(account);
  if (official || isCodexChatgptPlanAccount(account)) return 'disabled';
  return configured ?? (isCodexApiKeyAccount(account) ? 'disabled' : 'inherit');
}

const CHAT_COMPLETIONS_PROVIDER_HOSTS = [
  "api.deepseek.com",
  "api.moonshot.cn",
  "api.siliconflow.cn",
  "api.siliconflow.com",
  "open.bigmodel.cn",
  "api.z.ai",
  "volces.com",
  "bytepluses.com",
  "qianfan.baidubce.com",
  "dashscope.aliyuncs.com",
  "api.stepfun.com",
  "api.stepfun.ai",
  "modelscope.cn",
  "api.longcat.chat",
  "api.mini-max.chat",
  "api.tbox.cn",
  "api.mimo.dev",
  "api.xiaomimimo.com",
  "token-plan-cn.xiaomimimo.com",
  "api.novita.ai",
  "integrate.api.nvidia.com",
  "runapi.co",
  "www.relaxycode.com",
  "cp.compshare.cn",
  "api.lemondata.cc",
  "e-flowcode.cc",
  "cc-api.pipellm.ai",
  "openrouter.ai",
  "api.therouter.ai",
  "api.sidehop.com",
];

export type CodexLocalAccessAccountIneligibleReason =
  | "pending_oauth"
  | "web_session_quota_only";

export function isCodexChatCompletionsApiKeyAccount(account: CodexAccount): boolean {
  return isCodexApiKeyAccount(account) && codexProviderNeedsProtocolGateway(account);
}

export function codexProviderNeedsProtocolGateway(account: Pick<CodexAccount, "api_wire_api" | "api_base_url">): boolean {
  const wireApi = (account.api_wire_api || "").trim().toLowerCase();
  if (wireApi === "chat_completions" || wireApi === "anthropic") {
    return true;
  }
  if (wireApi === "responses") {
    return false;
  }
  const baseUrl = (account.api_base_url || "").trim().toLowerCase();
  if (!baseUrl || baseUrl.replace(/\/+$/, "") === "https://ark.cn-beijing.volces.com/api/plan/v3") {
    return false;
  }
  if (baseUrl.includes("/chat/completions")) {
    return true;
  }
  try {
    const host = new URL(baseUrl).hostname.toLowerCase();
    return CHAT_COMPLETIONS_PROVIDER_HOSTS.some((pattern) =>
      host.includes(pattern),
    );
  } catch {
    return false;
  }
}

export function getCodexLocalAccessAccountIneligibleReason(
  account: CodexAccount,
): CodexLocalAccessAccountIneligibleReason | null {
  account = getCodexServiceEndpoint(account);
  // Pending / incomplete OAuth accounts cannot serve API traffic.
  if (isCodexPendingOAuthAccount(account)) {
    return "pending_oauth";
  }
  // ChatGPT Web Session: quota view only, never join API service.
  if (isCodexWebSessionAccount(account)) {
    return "web_session_quota_only";
  }
  return null;
}

export function isCodexLocalAccessEligibleAccount(
  account: CodexAccount,
): boolean {
  return getCodexLocalAccessAccountIneligibleReason(account) === null;
}

export function canAddCodexAccountToLocalAccess(
  account: CodexAccount,
  currentAccountIds: ReadonlySet<string>,
): boolean {
  return (
    !currentAccountIds.has(account.id) &&
    isCodexLocalAccessEligibleAccount(account)
  );
}

export function isCodexOAuthBindingEligibleAccount(
  account: CodexAccount,
): boolean {
  return (
    !isCodexApiKeyAccount(account) &&
    !isCodexAgentIdentityAccount(account) &&
    !isCodexWebSessionAccount(account) &&
    Boolean(account.tokens.refresh_token?.trim())
  );
}

type SavedMembers = Pick<CodexLocalAccessCollection, 'accountIds' | 'pausedAccountIds'>;

export function filterCodexLocalAccessAccountIds(
  accountIds: string[],
  accounts: CodexAccount[],
  collection?: SavedMembers | null,
): string[] {
  const accountById = new Map(accounts.map((account) => [account.id, account]));
  const saved = new Set(collection?.accountIds);
  const paused = new Set(collection?.pausedAccountIds);
  const seen = new Set<string>();
  const next: string[] = [];

  for (const accountId of accountIds) {
    const account = accountById.get(accountId);
    // A partial account read must not turn an unchanged selection into a removal.
    const retain = saved.has(accountId) && (!account || paused.has(accountId));
    if (!retain && (!account || !isCodexLocalAccessEligibleAccount(account))) {
      continue;
    }
    if (!seen.has(accountId)) {
      seen.add(accountId);
      next.push(accountId);
    }
  }

  return next;
}

export function resolveCodexLocalAccessInitialAccountIds(
  accountIds: string[],
  accounts: CodexAccount[],
  accountsLoaded: boolean,
  collection?: SavedMembers | null,
): string[] {
  if (!accountsLoaded) {
    return Array.from(new Set(accountIds));
  }
  return filterCodexLocalAccessAccountIds(accountIds, accounts, collection);
}

export function resolveImportedCodexAccountIdsForLocalAccess(
  accounts: CodexAccount[],
  syncAllImportedAccounts: boolean,
  forceAgentIdentityAccounts: boolean,
): string[] {
  const eligible = accounts.filter((account) =>
    isCodexLocalAccessEligibleAccount(account),
  );
  if (syncAllImportedAccounts) {
    return eligible.map((account) => account.id);
  }
  if (!forceAgentIdentityAccounts) {
    return [];
  }
  return eligible
    .filter(isCodexAgentIdentityAccount)
    .map((account) => account.id);
}
