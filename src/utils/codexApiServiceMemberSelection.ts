import type { TFunction } from "i18next";
import { formatAcpCodexError } from "../services/acpCodexService";
import { saveCodexLocalAccessAccounts } from "../services/codexLocalAccessService";
import type { CodexAccount } from "../types/codex";
import type { CodexLocalAccessCollection, CodexLocalAccessImageGenerationPolicy } from "../types/codexLocalAccess";
import { antigravityMemberError } from "./antigravityApiServiceAccounts";
import { filterCodexLocalAccessAccountIds } from "./codexLocalAccessAccounts";

export interface CodexApiServiceMemberOptions {
  backupAccountIds?: string[];
  preferredAccountIds?: string[];
  sessionIdentityMappingEnabled?: boolean;
  chatClientToolSearch?: boolean;
  chatSkipOldReasoning?: boolean;
  switchNoticeMode?: import("../types/codexLocalAccess").SwitchNoticeMode;
  sessionAffinity?: boolean;
  sessionAffinityTtlMs?: number;
  imageGenerationAccountPolicies?: Record<string, CodexLocalAccessImageGenerationPolicy>;
  officialAccountBindings?: Record<string, string>;
}

export async function saveCodexApiServiceMembers(
  accountIds: string[],
  accounts: CodexAccount[],
  collection: CodexLocalAccessCollection | null,
  options: CodexApiServiceMemberOptions,
  t: TFunction,
) {
  const memberIds = filterCodexLocalAccessAccountIds(accountIds, accounts, collection);
  if (accountIds.length > 0 && memberIds.length === 0) {
    throw new Error(t(
      "codex.localAccess.noEligibleAccountsSelected",
      "所选账号不在当前环境中，或不符合 API 服务条件。请先在当前环境导入可用 Codex 账号后再添加。",
    ));
  }

  const members = new Set(memberIds);
  try {
    return await saveCodexLocalAccessAccounts(
      memberIds,
      (options.backupAccountIds ?? []).filter((id) => members.has(id)),
      (options.preferredAccountIds ?? []).filter((id) => members.has(id)),
      options.sessionAffinity,
      options.sessionAffinityTtlMs,
      options.imageGenerationAccountPolicies,
      options.officialAccountBindings,
      options.sessionIdentityMappingEnabled,
      options.switchNoticeMode,
      options.chatClientToolSearch,
      options.chatSkipOldReasoning,
    );
  } catch (error) {
    const message = String(error).replace(/^Error:\s*/, '');
    throw new Error(message.startsWith('WORKBUDDY_') ? formatAcpCodexError(t, error) : antigravityMemberError(t, error));
  }
}
