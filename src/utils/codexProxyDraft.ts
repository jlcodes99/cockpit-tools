import { resolveCodexAccountDisplayName, type CodexAccountDisplayIdentity } from "./codexAccountDisplayName";
import type { CodexAccount } from '../types/codex';
import type { ProxyCatalog, ProxyCatalogSelections } from '../services/codexProxyCatalogService';
import type { CodexUnifiedProxyView } from '../services/codexUnifiedProxyService';
import { restoreProxySelection, savedRootProxySelections } from './codexProxySelection';
import type { BatchBindResult, BatchBindTarget, ProxyBindingValue } from './codexProxyBatch';

/** One account's exit draft: the catalog identity plus the explicit manual-group choices. */
export interface CodexProxyExitChoice {
  sourceId: string;
  itemId: string;
  groupId: string;
  selections: ProxyCatalogSelections;
}

export type CodexProxyExitFilter = 'all' | 'bound' | 'unbound' | 'disabled';

/** Effective exit per account. `stale` means the saved catalog reference no longer resolves. */
export type CodexProxyExitMode = 'independent' | 'unified' | 'default' | 'stale' | 'disabled' | 'client';

export interface CodexProxyCatalogState {
  catalog: ProxyCatalog;
  loading: boolean;
  failed: boolean;
}

export const EMPTY_CODEX_PROXY_EXIT_CHOICE: CodexProxyExitChoice = { sourceId: '', itemId: '', groupId: '', selections: {} };

const exitModeKeys: Record<CodexProxyExitMode, string> = {
  client: 'codex.proxy.modeClient',
  disabled: 'codex.proxy.modeDisabled',
  independent: 'codex.proxy.modeIndependent',
  unified: 'codex.proxy.modeUnified',
  default: 'codex.proxy.modeDefault',
  stale: 'codex.proxy.modeStale',
};

export function codexProxyExitModeKey(mode: CodexProxyExitMode): string {
  return exitModeKeys[mode];
}

/** Account label used by the list, the tables and the batch failure rows. */
export type CodexProxyAccountIdentity = CodexAccountDisplayIdentity;

export function codexProxyAccountName(account: CodexProxyAccountIdentity, apiKeyLabel?: string): string {
  return resolveCodexAccountDisplayName(account, apiKeyLabel);
}

/** Mask each part independently, including tooltips and accessible names. */
export function proxyAccountLabels(
  account: CodexProxyAccountIdentity,
  resolve: (account: CodexProxyAccountIdentity) => string,
) {
  const primary = resolve(account);
  const email = account.email?.trim();
  const secondary = email?.includes('@') && account.id !== '__api_service__'
    && account.auth_mode?.toLowerCase() !== 'apikey'
    && email.toLowerCase() !== codexProxyAccountName(account).toLowerCase()
    ? resolve({ id: account.id, email }) : '';
  return { primary, secondary, full: secondary ? `${primary} · ${secondary}` : primary };
}

/** Restore a saved binding into an editable draft. Missing resources never pick a replacement. */
export function restoreExitChoice(catalog: ProxyCatalog, binding: ProxyBindingValue): CodexProxyExitChoice {
  const restored = restoreProxySelection(catalog, binding);
  const source = catalog.sources.find((entry) => entry.id === restored.sourceId);
  return {
    sourceId: restored.sourceId,
    itemId: restored.itemId,
    groupId: restored.groupId,
    selections: source ? savedRootProxySelections(source, binding) : {},
  };
}

function sameSelections(current: ProxyCatalogSelections, next: ProxyCatalogSelections): boolean {
  const keys = Object.keys(current);
  if (keys.length !== Object.keys(next).length) return false;
  return keys.every((key) => current[key] === next[key]);
}

export function sameExitChoice(current: CodexProxyExitChoice, next: CodexProxyExitChoice): boolean {
  return current.sourceId === next.sourceId && current.itemId === next.itemId && current.groupId === next.groupId
    && sameSelections(current.selections, next.selections);
}

/** A prefilled source without a chosen node is browsing state, not a pending write. */
export function hasExitSelection(choice: CodexProxyExitChoice): boolean {
  return Boolean(choice.itemId);
}

export interface CodexProxyDraftState {
  bound: boolean;
  saved: boolean;
  dirty: boolean;
}

/** A saved binding alone never proves an account is usable: a catalog reference can be gone. */
export function exitDraftState(binding: ProxyBindingValue, restored: CodexProxyExitChoice, draft: CodexProxyExitChoice): CodexProxyDraftState {
  const bound = Boolean(binding);
  const saved = bound && sameExitChoice(draft, restored);
  return { bound, saved, dirty: !saved && hasExitSelection(draft) };
}

/**
 * Direct HTTP/SOCKS bindings cannot go stale, and a catalog that is still loading or failed
 * must never be reported as stale.
 */
export function resolveExitMode(binding: ProxyBindingValue, state: CodexProxyCatalogState, followingUnified: boolean, disabled = false, clientDefaults = false): CodexProxyExitMode {
  if (clientDefaults) return 'client';
  if (disabled) return 'disabled';
  if (!binding) return followingUnified ? 'unified' : 'default';
  if (!binding.sourceId || state.loading || state.failed) return 'independent';
  const owner = state.catalog.sources.find((entry) => entry.id === binding.sourceId);
  const resolvable = Boolean(owner)
    && (Boolean(owner?.nodes.some((node) => node.id === binding.itemId)) || Boolean(owner?.groups.some((group) => group.id === binding.itemId)));
  return resolvable ? 'independent' : 'stale';
}

/** Shared settings apply only to eligible accounts that have not opted out or bound their own exit. */
export function unifiedProxyActive(unified: CodexUnifiedProxyView | null | undefined): boolean {
  return unified?.mode === 'all_accounts' && Boolean(unified.binding);
}

/** Independent account bindings take precedence over the shared exit. */
export function unifiedFollowingIds(
  accounts: CodexAccount[],
  saved: (account: CodexAccount) => ProxyBindingValue,
  unified: CodexUnifiedProxyView | null | undefined,
): string[] {
  if (!unifiedProxyActive(unified)) return [];
  return accounts.filter((account) => !account.egress_proxy_disabled && !account.egress_proxy_client_defaults && !saved(account)).map((account) => account.id);
}

export function filterProxyAccounts(accounts: CodexAccount[], options: {
  search?: string;
  filter?: CodexProxyExitFilter;
  saved: (account: CodexAccount) => ProxyBindingValue;
}): CodexAccount[] {
  const query = (options.search ?? '').trim().toLowerCase();
  const filter = options.filter ?? 'all';
  return accounts.filter((account) => {
    if (query && ![codexProxyAccountName(account), account.email, account.account_name, account.account_note]
      .some((value) => value?.toLowerCase().includes(query))) return false;
    if (filter === 'all') return true;
    if (filter === 'disabled') return Boolean(account.egress_proxy_disabled);
    return !account.egress_proxy_disabled && Boolean(options.saved(account)) === (filter === 'bound');
  });
}

/** Keep each active filter unless it hides the exact failed account. */
export function proxyLocationFilters(accounts: CodexAccount[], id: string, search: string,
  filter: CodexProxyExitFilter, saved: (account: CodexAccount) => ProxyBindingValue) {
  const target = accounts.find(account => account.id === id);
  if (!target) return null;
  return {
    search: filterProxyAccounts([target], { search, saved }).length ? search : '',
    filter: filterProxyAccounts([target], { filter, saved }).length ? filter : 'all' as const,
  };
}

/** Restoring shared settings clears either an independent binding or an explicit opt-out. */
export function batchUnbindTargets(
  accounts: CodexAccount[],
  saved: (account: CodexAccount) => ProxyBindingValue,
): BatchBindTarget[] {
  return accounts.flatMap((account) => saved(account) || account.egress_proxy_disabled || account.egress_proxy_client_defaults ? [{ account, willOverwrite: true }] : []);
}

export interface CodexProxyBatchFailure {
  accountId: string;
  name: string;
  errorKey: string;
}

export interface CodexProxyBatchSummary {
  total: number;
  success: number;
  failed: number;
  failures: CodexProxyBatchFailure[];
}

/** Every failure stays addressable by account so a partial batch result can be located in the list. */
export function summarizeProxyBatch(results: BatchBindResult[], accounts: CodexAccount[]): CodexProxyBatchSummary {
  const names = new Map(accounts.map((account) => [account.id, codexProxyAccountName(account)]));
  const failures = results.filter((entry) => !entry.ok).map((entry) => ({
    accountId: entry.accountId,
    name: names.get(entry.accountId) ?? entry.accountId,
    errorKey: entry.errorKey ?? 'codex.proxy.saveFailed',
  }));
  return { total: results.length, success: results.length - failures.length, failed: failures.length, failures };
}
