import {
  isCodexAgentIdentityAccount, isCodexApiKeyAccount, isCodexPendingOAuthAccount,
  isCodexWebSessionAccount, type CodexAccount,
} from '../types/codex';
import { isCodexAccountReauthRequired } from './codexSwitchAuthFailure';

export function needsBrowserAuthorization(account: CodexAccount): boolean {
  if (isCodexApiKeyAccount(account) || isCodexAgentIdentityAccount(account) || isCodexWebSessionAccount(account)) {
    return false;
  }
  return isCodexPendingOAuthAccount(account) || isCodexAccountReauthRequired(account);
}

export interface PendingEmail {
  line: number;
  email: string;
}

export interface PendingList {
  entries: PendingEmail[];
  invalid: number[];
  repeated: number[];
  ignoredColumns: boolean;
}

// Keep the input transient. Only a validated first column or a line number
// can reach the preview, error reports, or the pending-account command.
export function parsePendingList(text: string): PendingList {
  const result: PendingList = { entries: [], invalid: [], repeated: [], ignoredColumns: false };
  const seen = new Set<string>();
  text.split(/\r\n?|\n/).forEach((row, index) => {
    if (!row.trim()) return;
    const delimiter = row.indexOf('----');
    if (delimiter >= 0) result.ignoredColumns = true;
    const email = (delimiter < 0 ? row : row.slice(0, delimiter)).trim();
    const line = index + 1;
    if (!isValidEmail(email)) {
      result.invalid.push(line);
      return;
    }
    const key = email.toLowerCase();
    if (seen.has(key)) {
      result.repeated.push(line);
      return;
    }
    seen.add(key);
    // Detach from the original pasted string even in engines that retain slices.
    result.entries.push({ line, email: Array.from(email).join('') });
  });
  return result;
}

function isValidEmail(email: string): boolean {
  if (email.length > 254) return false;
  const parts = email.split('@');
  if (parts.length !== 2) return false;
  const [local, domain] = parts;
  if (local.length > 64 || !/^[a-z0-9.!#$%&'*+/=?^_`{|}~-]+$/i.test(local)) return false;
  if (local.startsWith('.') || local.endsWith('.') || local.includes('..')) return false;
  return domain.includes('.') && domain.split('.').every(
    (label) => /^[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?$/i.test(label),
  );
}

export function newPendingEmails(entries: PendingEmail[], accounts: ReadonlyArray<{ email: string }>) {
  const existing = new Set(accounts.map(({ email }) => email.trim().toLowerCase()));
  return entries.filter(({ email }) => !existing.has(email.toLowerCase()));
}

// The desktop command writes the same account index for every row. Keep writes
// sequential and never include the backend's raw error in the import report.
export async function savePendingEmails<T>(
  entries: PendingEmail[],
  create: (email: string) => Promise<T>,
  shouldStop: () => boolean,
  onProgress: (completed: number) => void,
) {
  const saved: T[] = [];
  const failed: PendingEmail[] = [];
  let completed = 0;
  for (const entry of entries) {
    if (shouldStop()) break;
    try {
      saved.push(await create(entry.email));
    } catch {
      failed.push(entry);
    }
    onProgress(++completed);
  }
  return { saved, failed, unprocessed: entries.slice(completed) };
}
