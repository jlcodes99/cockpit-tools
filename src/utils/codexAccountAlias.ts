type AliasAccount = { id: string; tags?: string[] | null };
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

export function saveCodexAccountAlias(accountId: string, value: string): void {
  // Start edits from the latest durable map, even before a queued storage event.
  const existing = readAliases(localStorage);
  existing[accountId] = normalizeCodexAlias(value);
  localStorage.setItem(KEY, JSON.stringify(existing));
  cache.set(localStorage, existing);
  window.dispatchEvent(new Event(CODEX_ALIAS_CHANGED));
}
