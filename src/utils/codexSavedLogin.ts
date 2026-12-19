import {
  isCodexAgentIdentityAccount,
  isCodexApiKeyAccount,
  isCodexChatgptPlanAccount,
  isCodexPendingOAuthAccount,
  isCodexOpaqueAccessTokenOnlyAccount,
  isCodexAccountDisplayCache,
  isCodexWebSessionAccount,
  type CodexAccount,
} from "../types/codex";
import type { CodexAccountGroup } from "../services/codexAccountGroupService";

// The generic browser options follow the user's browser preference. An explicit
// Edge choice applies only to this launch and never changes that preference.
export type CodexLoginWindow = "cockpit" | "browser" | "private" | "edge" | "edge-private";

export function isCodexLoginEmail(value?: string): boolean {
  const email = value?.trim();
  return Boolean(email && !email.includes("----") && !/^[{\[]|\p{Cc}/u.test(email) &&
    /^[^@\s]+@[^@.\s]+(?:\.[^@.\s]+)+$/.test(email));
}

// Match eq_ignore_ascii_case in the native index. Free-text search can be
// broader, but a search match must never imply that two records are identical.
export function codexLoginEmailKey(email: string): string {
  return email.trim().replace(/[A-Z]+/g, part => part.toLowerCase());
}

export function isSavedCodexLogin(account: CodexAccount): boolean {
  return Boolean(account.id?.trim() && isCodexLoginEmail(account.email)) &&
    account.id === account.id.trim() && !/[\\/:\p{Cc}]/u.test(account.id) &&
    !account.id.startsWith("codex_grok_") && !account.upstream_grok_account_id?.trim() &&
    !isCodexAccountDisplayCache(account) && !isCodexOpaqueAccessTokenOnlyAccount(account) &&
    !isCodexApiKeyAccount(account) && !isCodexAgentIdentityAccount(account) &&
    !isCodexWebSessionAccount(account) && !isCodexChatgptPlanAccount(account) &&
    (isCodexPendingOAuthAccount(account) ||
      Boolean(account.account_password || account.two_factor_secret));
}

// Do not copy account details into picker state, DOM attributes or search text.
type SavedLoginChoice = Pick<CodexAccount, "id" | "email"> & { groups: string[]; ordinal?: number };

// A storage ID is ambiguous even if only one of the colliding records is
// eligible. Keep references to the original records only for the current pass.
function uniqueAccounts(accounts: readonly CodexAccount[]) {
  const byId = new Map<string, CodexAccount | null>();
  for (const account of accounts) {
    byId.set(account.id, byId.has(account.id) ? null : account);
  }
  return byId;
}

export function savedCodexLoginChoices(
  accounts: readonly CodexAccount[],
  groups: readonly Pick<CodexAccountGroup, "id" | "name" | "accountIds">[],
): SavedLoginChoice[] {
  const membership = new Map<string, string[]>();
  for (const group of groups) {
    for (const id of group.accountIds) {
      const names = membership.get(id) ?? [];
      names.push(group.name);
      membership.set(id, names);
    }
  }
  const byEmail = new Map<string, SavedLoginChoice[]>();
  const choices: SavedLoginChoice[] = [];
  for (const account of uniqueAccounts(accounts).values()) {
    if (!account || !isSavedCodexLogin(account)) continue;
    const email = account.email.trim();
    const key = codexLoginEmailKey(email);
    const choice = { id: account.id, email, groups: membership.get(account.id) ?? [] };
    choices.push(choice);
    const siblings = byEmail.get(key) ?? [];
    siblings.push(choice);
    byEmail.set(key, siblings);
  }
  // Number only shared addresses. Sorting by the local ID keeps these labels
  // stable across recency reordering and filtering without exposing the ID.
  for (const siblings of byEmail.values()) {
    if (siblings.length < 2) continue;
    siblings.sort((a, b) => a.id < b.id ? -1 : a.id > b.id ? 1 : 0);
    siblings.forEach((choice, index) => { choice.ordinal = index + 1; });
  }
  return choices;
}

export function filterSavedCodexLogins(
  choices: ReturnType<typeof savedCodexLoginChoices>,
  value: string,
) {
  const query = value.trim().toLowerCase();
  if (!query) return choices;
  return choices.filter(({ email, groups }) =>
    email.toLowerCase().includes(query) ||
    groups.some(name => name.toLowerCase().includes(query)),
  );
}

function matchSavedLogin(account: CodexAccount | null | undefined, email: string) {
  return account && isSavedCodexLogin(account) &&
    codexLoginEmailKey(account.email) === codexLoginEmailKey(email) ? account : null;
}

/** Resolve a batch in input order using one pass over the refreshed account list. */
export function resolveSavedCodexLogins(
  accounts: readonly CodexAccount[],
  selections: readonly Pick<CodexAccount, "id" | "email">[],
) {
  const indexed = uniqueAccounts(accounts);
  return selections.map(({ id, email }) => matchSavedLogin(indexed.get(id), email));
}

export function resolveSavedCodexLogin(
  accounts: readonly CodexAccount[],
  selection: Pick<CodexAccount, "id" | "email">,
) {
  let account: CodexAccount | undefined;
  for (const item of accounts) {
    if (item.id !== selection.id) continue;
    if (account) return null;
    account = item;
  }
  return matchSavedLogin(account, selection.email);
}
