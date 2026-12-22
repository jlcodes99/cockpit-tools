type AliasAccount = { id: string; tags?: string[] | null };
const KEY = 'cockpit.codex.account-aliases.v1';
export const CODEX_ALIAS_CHANGED = 'cockpit:codex-account-alias-changed';

export function normalizeCodexAlias(value: string): string {
  return Array.from(value.trim()).slice(0, 48).join('');
}

export function getCodexAccountAlias(account: AliasAccount, storage?: Pick<Storage,'getItem'>): string {
  try {
    const raw = (storage ?? globalThis.localStorage)?.getItem(KEY);
    const aliases: unknown = raw ? JSON.parse(raw) : null;
    if (aliases && typeof aliases === 'object' && Object.prototype.hasOwnProperty.call(aliases, account.id)) {
      const value = (aliases as Record<string, unknown>)[account.id];
      if (typeof value === 'string') return normalizeCodexAlias(value);
    }
  } catch { /* Corrupt or unavailable local storage must not hide accounts. */ }
  return account.tags?.find((tag) => /^(?:官方)?订阅[0-9]+$/.test(tag.trim()))?.trim() ?? '';
}

export function saveCodexAccountAlias(accountId: string, value: string): void {
  let existing: Record<string, string> = Object.create(null);
  try {
    const parsed: unknown = JSON.parse(localStorage.getItem(KEY) ?? 'null');
    if (parsed && typeof parsed === 'object' && !Array.isArray(parsed)) {
      for (const [key, alias] of Object.entries(parsed)) {
        if (typeof alias === 'string') existing[key] = alias;
      }
    }
  } catch { /* Replace malformed local preferences on explicit save. */ }
  existing[accountId] = normalizeCodexAlias(value);
  localStorage.setItem(KEY, JSON.stringify(existing));
  window.dispatchEvent(new Event(CODEX_ALIAS_CHANGED));
}
