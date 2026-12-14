import { normalizeStrictBase32 } from "./mfaVault";

// Keep previews free of credentials. The existing Rust importer owns persistence.
export function inspectCodexAccountPaste(input: string) {
  const seen = new Set<string>();
  const invalid: number[] = [];
  const duplicates: number[] = [];
  let count = 0;
  input.split(/\r?\n/).forEach((line, index) => {
    if (!line.trim()) return;
    count++;
    const fields = line.split("----", 4);
    const [email, password, secret] = fields;
    const address = email.trim().toLowerCase();
    const key = normalizeStrictBase32(secret ?? "")?.replace(/=+$/, "");
    // The legacy four-field parser would silently move a password suffix into 2FA.
    if (fields.length !== 3 || !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(address) ||
        !password || password !== password.trim() || !key || key.length < 16 ||
        [1, 3, 6].includes(key.length % 8) || line.includes("\0") ||
        address.startsWith("{") || address.startsWith("[")) {
      invalid.push(index + 1);
    } else if (seen.has(address)) {
      duplicates.push(index + 1);
    } else {
      seen.add(address);
    }
  });
  return { count, invalid, duplicates, ready: count > 0 && !invalid.length && !duplicates.length };
}
