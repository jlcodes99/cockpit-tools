import {
  getMfaOtpToken, getMfaTimeRemaining, normalizeStrictBase32,
  parseGoogleAuthenticatorMigrationBatch, parseMfaCredentialInput,
} from "./mfaVault";

export function normalizeCodexBase32(rawKey: string): string | null {
  if (!/^[a-zA-Z2-7=\s-]+$/.test(rawKey) || /[\r\n]/.test(rawKey)) return null;
  const normalized = normalizeStrictBase32(rawKey);
  if (!normalized) return null;
  const key = normalized.replace(/=+$/, "");
  // Match the native decoder. Bits after the last complete byte must be zero.
  const unusedBits = (key.length * 5) % 8;
  const lastDigit = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567".indexOf(key.slice(-1));
  if (key.length < 16 || [1, 3, 6].includes(key.length % 8) ||
      (lastDigit & ((1 << unusedBits) - 1)) !== 0 ||
      (normalized !== key && normalized.length % 8 !== 0) ||
      normalized.length - key.length > 6) return null;
  return key;
}

// Account fields hold exactly one secret. Never silently select the first
// record in a migration, or discard custom parameters when editing a URI.
export function parseCodexLoginSecret(raw: string): string | null {
  let input = raw.trim();
  if (/[\r\n]/.test(input)) return null;
  if (input.startsWith("otpauth-migration://")) {
    const batch = parseGoogleAuthenticatorMigrationBatch(input);
    if (!batch || batch.batchSize !== 1 || batch.batchIndex !== 0 || batch.skipped ||
        batch.credentials.length !== 1 || new URL(input).searchParams.getAll("data").length !== 1) return null;
    input = batch.credentials[0].secret;
  }
  if (!/^otpauth:\/\/totp\//i.test(input)) return normalizeCodexBase32(input);
  try {
    const params = new Map<string, string>();
    for (const [name, value] of new URL(input).searchParams) {
      const key = name.toLowerCase();
      if (params.has(key)) return null;
      params.set(key, value);
    }
    const key = normalizeCodexBase32(params.get("secret") ?? "");
    if (!key || Number(params.get("period") ?? 30) <= 3 || Number(params.get("digits") ?? 6) > 10) return null;
    const parsed = parseMfaCredentialInput(input);
    if (!parsed) return null;
    return parsed.secret.startsWith("otpauth://") ? parsed.secret : key;
  } catch {
    return null;
  }
}

export function codexOtpPreview(raw: string, second: number) {
  const secret = parseCodexLoginSecret(raw);
  if (!secret) return null;
  const remaining = getMfaTimeRemaining(second, secret);
  if (remaining <= 3) return { remaining, code: "" };
  const code = getMfaOtpToken(secret, second * 1000);
  return code ? { remaining, code } : null;
}
