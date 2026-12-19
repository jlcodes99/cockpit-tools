import { normalizeCodexBase32 } from "./codexLoginOtp";
import { codexLoginEmailKey, isCodexLoginEmail } from "./codexSavedLogin";

// Only the existing four-column importer understands recovery mail URLs.
// Its splitn(4) preserves any further separators inside the URL itself.
function hasMailUrlColumn(line: string, first: number): boolean {
  const second = line.indexOf("----", first + 4);
  if (second === -1) return false;
  const third = line.indexOf("----", second + 4);
  if (third === -1) return false;
  const mailUrl = line.slice(third + 4).trim();
  if (!/^https?:\/\/\S+$/i.test(mailUrl)) return false;
  try {
    return Boolean(new URL(mailUrl).hostname);
  } catch {
    return false;
  }
}

function isJson(text: string): boolean {
  if (!/^[{\["]/.test(text)) return false;
  try {
    JSON.parse(text);
    return true;
  } catch {
    return false;
  }
}

// Route before validating. An incomplete row may already contain a password,
// and a single bad line must not send the rest to the generic token importer.
export function shouldReviewCodexAccountPaste(input: string): boolean {
  if (!input.includes("@") || (!input.includes("----") && !input.includes("\t"))) return false;
  const text = input.trim();
  if (text.includes("\n") && isJson(text)) return false;
  return text.split(/\r?\n/).some(raw => {
    const line = raw.trim();
    if (!line.includes("@") || isJson(line)) return false;
    const first = line.indexOf("----");
    if (first < 0) {
      const tab = line.indexOf("\t");
      return tab > 0 && isCodexLoginEmail(line.slice(0, tab));
    }
    const address = line.slice(0, first);
    if (!address.includes("@") || /^\w+:\/\//.test(address)) return false;
    return !isCodexLoginEmail(address) || !hasMailUrlColumn(line, first);
  });
}

// Parse only the explicit three-column format. The last separator is anchored
// to the Base32 key so a password ending in one to three dashes survives.
export function parseCodexAccountRow(line: string) {
  const first = line.indexOf("----");
  const last = line.lastIndexOf("----");
  if (first < 1 || last <= first + 4 || /[\r\n\0]/.test(line)) return null;
  const email = line.slice(0, first).trim();
  const accountPassword = line.slice(first + 4, last);
  const rawKey = line.slice(last + 4).trim();
  if (!isCodexLoginEmail(email) || /\p{Cc}/u.test(accountPassword) ||
      accountPassword !== accountPassword.trim() ||
      accountPassword.includes("----")) return null;
  const key = normalizeCodexBase32(rawKey);
  if (!key) return null;
  return { email, accountPassword, twoFactorSecret: key };
}

// Keep previews free of credentials. Both the picker and the writer consume
// the same original line numbers, even after blank or repeated rows are skipped.
export function inspectCodexAccountPaste(input: string) {
  const seen = new Map<string, number>();
  const invalid: number[] = [];
  const duplicates: number[] = [];
  const skipped: number[] = [];
  const lines: number[] = [];
  const rows = input.split(/\r?\n/);
  rows.forEach((line, index) => {
    if (!line.trim()) return;
    const parsed = parseCodexAccountRow(line);
    if (!parsed) {
      invalid.push(index + 1);
      return;
    }
    const address = codexLoginEmailKey(parsed.email);
    const first = seen.get(address);
    if (first === undefined) {
      seen.set(address, index);
      lines.push(index + 1);
      return;
    }
    // Never choose a winner for conflicting credentials, even if only one
    // of the two fields differs. Passwords are compared byte for byte.
    const prior = parseCodexAccountRow(rows[first])!;
    if (parsed.accountPassword === prior.accountPassword &&
        parsed.twoFactorSecret === prior.twoFactorSecret) {
      skipped.push(index + 1);
    } else duplicates.push(index + 1);
  });
  const count = lines.length + invalid.length + duplicates.length;
  return { count, lines, invalid, duplicates, skipped, ready: count > 0 && !invalid.length && !duplicates.length };
}
