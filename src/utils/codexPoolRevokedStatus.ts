import {
  isCodexAgentIdentityAccount,
  isCodexApiKeyAccount,
  isCodexChatgptPlanAccount,
  isCodexWebSessionAccount,
  type CodexAccount,
} from "../types/codex";
import { isCodexApiServiceAcpMember } from "./codexApiServiceAccountView";
import { extractCodexQuotaErrorCode } from "./codexQuotaError";
import {
  isCodexApiUsableReauthNotice,
  isCodexRefreshTokenReusedAccount,
  isCodexServerRevokedReauth,
} from "./codexSwitchAuthFailure";

export type CodexPoolRevokedKind = "deactivated" | "revoked";

export interface CodexPoolRevokedMember {
  account: CodexAccount;
  kind: CodexPoolRevokedKind;
}

const DEACTIVATED_ERROR_CODES = new Set([
  "account_deactivated",
  "account_disabled",
  "account_suspended",
  "deactivated_workspace",
  "organization_deactivated",
]);

const REVOKED_ERROR_CODES = new Set([
  "token_revoked",
  "token_invalidated",
  "refresh_token_invalidated",
]);

const DEACTIVATED_TEXT_MARKERS = [
  "account_deactivated",
  "account_disabled",
  "account_suspended",
  "deactivated_workspace",
  "organization_deactivated",
];

function isLocalOAuthPoolAccount(account: CodexAccount): boolean {
  return (
    !isCodexApiKeyAccount(account) &&
    !isCodexAgentIdentityAccount(account) &&
    !isCodexWebSessionAccount(account) &&
    !isCodexChatgptPlanAccount(account) &&
    !isCodexApiServiceAcpMember(account.id)
  );
}

function hasDeactivatedMarker(text?: string | null): boolean {
  const lower = text?.trim().toLowerCase() ?? "";
  if (!lower) return false;
  return DEACTIVATED_TEXT_MARKERS.some((marker) => lower.includes(marker));
}

/**
 * Classifies whether a local OAuth pool member is in a confirmed terminal
 * revoked or deactivated state that causes routing to skip it.
 *
 * Returns `null` for healthy accounts, non-OAuth/ACP/official-bound members,
 * transient 5xx/timeout/429 errors, and `refresh_token_reused` races.
 */
export function getCodexPoolAccountRevokedKind(
  account?: CodexAccount | null,
  options?: { officialBound?: boolean },
): CodexPoolRevokedKind | null {
  if (!account) return null;
  if (options?.officialBound) return null;
  if (!isLocalOAuthPoolAccount(account)) return null;
  if (isCodexRefreshTokenReusedAccount(account)) return null;

  const quotaMessage = account.quota_error?.message ?? "";
  const quotaCode = extractCodexQuotaErrorCode(
    quotaMessage,
    account.quota_error?.code,
  );
  if (
    DEACTIVATED_ERROR_CODES.has(quotaCode) ||
    hasDeactivatedMarker(quotaMessage) ||
    hasDeactivatedMarker(account.reauth_reason)
  ) {
    return "deactivated";
  }

  if (
    REVOKED_ERROR_CODES.has(quotaCode) ||
    isCodexServerRevokedReauth(account)
  ) {
    return "revoked";
  }

  if (account.requires_reauth === true && !isCodexApiUsableReauthNotice(account)) {
    return "revoked";
  }

  return null;
}

/**
 * Returns local OAuth pool members eligible for one-click removal from the API
 * service pool (and associated named pools). Never includes non-OAuth, ACP, or
 * official-bound members, and never deletes account store records.
 */
export function getCleanupEligibleRevokedPoolAccounts(
  accounts: CodexAccount[],
  memberIds: string[],
  officialAccountBindings?: Readonly<Record<string, string>>,
): CodexPoolRevokedMember[] {
  const accountById = new Map(accounts.map((account) => [account.id, account]));
  const seen = new Set<string>();
  const result: CodexPoolRevokedMember[] = [];
  for (const rawId of memberIds) {
    const id = rawId.trim();
    if (!id || seen.has(id)) continue;
    seen.add(id);
    const account = accountById.get(id);
    if (!account) continue;
    const kind = getCodexPoolAccountRevokedKind(account, {
      officialBound: Boolean(officialAccountBindings?.[id]),
    });
    if (!kind) continue;
    result.push({ account, kind });
  }
  return result;
}
