import { invoke } from '@tauri-apps/api/core';
import { emit } from '@tauri-apps/api/event';

type AliasAccount = { id: string; tags?: string[] | null; account_alias?: string | null };
const KEY = 'cockpit.codex.account-aliases.v1';
export const CODEX_ALIAS_CHANGED = 'cockpit:codex-account-alias-changed';

type AliasStorage = Pick<Storage, 'getItem'>;
type Aliases = Record<string, string>;
const cache = new WeakMap<AliasStorage, Aliases>();
const observed = new WeakSet<Window>();

function readAliases(storage: AliasStorage): Aliases {
  const raw = storage.getItem(KEY);
  const aliases: Aliases = Object.create(null);
  if (!raw) return aliases;
  try {
    const parsed: unknown = JSON.parse(raw);
    if (parsed && typeof parsed === 'object' && !Array.isArray(parsed)) {
      for (const [id, value] of Object.entries(parsed)) {
        if (typeof value === 'string') aliases[id] = normalizeCodexAlias(value);
      }
    }
  } catch { /* Cache a corrupt version as empty until the next storage change. */ }
  return aliases;
}

function observeAliases() {
  if (typeof window === 'undefined' || observed.has(window)) return;
  window.addEventListener('storage', (event) => {
    if (event.key === KEY || event.key === null) {
      try { cache.delete(globalThis.localStorage); } catch { /* Storage unavailable. */ }
    }
  });
  observed.add(window);
}

export function subscribeCodexAccountAliases(refresh: () => void): () => void {
  observeAliases();
  const onStorage = (event: StorageEvent) => {
    if (event.key === KEY || event.key === null) refresh();
  };
  window.addEventListener(CODEX_ALIAS_CHANGED, refresh);
  window.addEventListener('storage', onStorage);
  return () => {
    window.removeEventListener(CODEX_ALIAS_CHANGED, refresh);
    window.removeEventListener('storage', onStorage);
  };
}

export function normalizeCodexAlias(value: string): string {
  return Array.from(value.trim()).slice(0, 48).join('');
}

export function getCodexAccountAlias(account: AliasAccount, storage?: Pick<Storage,'getItem'>): string {
  if (typeof account.account_alias === 'string') return normalizeCodexAlias(account.account_alias);
  try {
    const source = storage ?? globalThis.localStorage;
    if (source) {
      if (!storage) observeAliases();
      // Injected readers may be mutable and have no window events.
      const aliases = !storage ? cache.get(source) ?? readAliases(source) : readAliases(source);
      if (!storage) cache.set(source, aliases);
      if (Object.prototype.hasOwnProperty.call(aliases, account.id)) return aliases[account.id];
    }
  } catch { /* Corrupt or unavailable local storage must not hide accounts. */ }
  return account.tags?.find((tag) => /^(?:官方)?订阅[0-9]+$/.test(tag.trim()))?.trim() ?? '';
}

function writeAlias(accountId: string, alias: string, onlyIfMissing: boolean) {
  return invoke<string | null>('update_codex_account_alias', { accountId, alias, onlyIfMissing });
}

function notifyAliasChange() {
  window.dispatchEvent(new Event(CODEX_ALIAS_CHANGED));
  void emit('accounts:changed', { platformId: 'codex', reason: 'account-alias' })
    .catch(error => console.warn('[Codex] alias notification failed', error));
}

export async function saveCodexAccountAlias(accountId: string, value: string): Promise<void> {
  const stored = await writeAlias(accountId, normalizeCodexAlias(value), false);
  if (stored == null) throw new Error('CODEX_STALE_ACCOUNT');
  notifyAliasChange();
}

// A stored alias (including an explicit empty string) is the durable checkpoint
// for that account. Only retire the old map after the corresponding writes.
export async function migrateCodexAliases(
  accounts: readonly AliasAccount[], storage: Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>, write = writeAlias,
  pause = () => new Promise<void>(resolve => setTimeout(resolve, 35)),
): Promise<boolean> {
  const raw = storage.getItem(KEY);
  if (!raw) return false;
  const aliases: unknown = JSON.parse(raw);
  if (!aliases || typeof aliases !== 'object' || Array.isArray(aliases)) return false;
  const existing = new Map(accounts.map(account => [account.id, account.account_alias]));
  const pending: Record<string, unknown> = Object.create(null);
  let changed = false;
  let writes = 0;
  for (const [id, value] of Object.entries(aliases)) {
    if (typeof value !== 'string' || !existing.has(id)) {
      pending[id] = value;
      continue;
    }
    if (existing.get(id) != null) continue;
    if (writes && writes % 8 === 0) await pause();
    const result = await write(id, normalizeCodexAlias(value), true);
    writes++;
    if (result == null) pending[id] = value;
    else changed = true;
  }
  // A different window or an older running client may have edited this map.
  if (storage.getItem(KEY) === raw) {
    if (Object.keys(pending).length) storage.setItem(KEY, JSON.stringify(pending));
    else storage.removeItem(KEY);
    cache.delete(storage);
  }
  return changed;
}

let migrationScheduled = false;
export function scheduleCodexAliasMigration(accounts: readonly AliasAccount[]) {
  if (migrationScheduled || !accounts.length || typeof window === 'undefined') return;
  migrationScheduled = true;
  setTimeout(() => {
    void Promise.resolve().then(() => migrateCodexAliases(accounts, globalThis.localStorage)).then(changed => {
      if (changed) notifyAliasChange();
    }).catch(error => {
      migrationScheduled = false;
      console.warn('[Codex] alias migration incomplete', error instanceof Error ? error.name : 'storage error');
    });
  }, 0);
}
