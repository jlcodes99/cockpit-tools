import assert from "node:assert/strict";
import test from "node:test";
import { parseCodexAccountRow } from "./codexAccountPaste";
import { codexOtpPreview, parseCodexLoginSecret } from "./codexLoginOtp";
import { exportGoogleAuthenticatorMigrationUris, getMfaOtpToken, normalizeMfaRecord } from "./mfaVault";

const key = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
const uri = "otpauth://totp/Example:fixture?secret=" + key;

test("editor and paste agree about short, mispadded and noncanonical Base32 keys", () => {
  for (const raw of ["234567", "ABCDEFGH", key + "A", key + "AB", key + "===", key + "ß", key + "\n" + key]) {
    assert.equal(parseCodexLoginSecret(raw), null);
    assert.equal(parseCodexAccountRow("a@example.invalid----fixture----" + raw), null);
    assert.equal(codexOtpPreview(raw, 59), null);
    assert.equal(parseCodexLoginSecret("otpauth://totp/demo?secret=" + encodeURIComponent(raw)), null);
  }
  for (const raw of [key, "gezd-gnbv gy3tqojq gezdgnbv gy3tqojq", key + "AE======"]) {
    const row = parseCodexAccountRow("a@example.invalid----fixture----" + raw);
    assert.ok(row);
    assert.equal(parseCodexLoginSecret(raw), row.twoFactorSecret);
  }
});

test("a single account URI retains its algorithm, digits and period through editing", () => {
  assert.equal(parseCodexLoginSecret(uri), key);
  for (const algorithm of ["SHA256", "SHA512"]) {
    const configured = uri + "&algorithm=" + algorithm + "&digits=8&period=60";
    const saved = parseCodexLoginSecret(configured)!;
    assert.equal(saved, configured.replace("Example:fixture", "TOTP"));
    assert.equal(parseCodexLoginSecret(saved), saved);
    assert.deepEqual(codexOtpPreview(saved, 56), { code: getMfaOtpToken(configured, 56000), remaining: 4 });
    assert.deepEqual(codexOtpPreview(saved, 57), { code: "", remaining: 3 });
    assert.equal(codexOtpPreview(saved, 60)?.remaining, 60);
  }
  for (const suffix of ["&SECRET=" + key, "&secret=234567", "&digits=999999", "&period=0", "&period=3",
    "&period=30&Period=60", "&algorithm=unknown", "&algorithm=SHA1&algorithm=SHA256"]) {
    assert.equal(parseCodexLoginSecret(uri + suffix), null);
  }
  assert.equal(parseCodexLoginSecret(uri.replace("totp", "hotp") + "&counter=1"), null);
});

test("single-secret fields reject multi-account, partial and ambiguous migrations", () => {
  const record = normalizeMfaRecord({ secret: uri + "&digits=8&algorithm=SHA256" })!;
  const single = exportGoogleAuthenticatorMigrationUris([record])[0].uri;
  assert.equal(parseCodexLoginSecret(single), record.secret);
  assert.equal(parseCodexLoginSecret(single + "&data=another"), null);
  for (const count of [2, 11]) {
    for (const batch of exportGoogleAuthenticatorMigrationUris(Array(count).fill(record))) {
      assert.equal(parseCodexLoginSecret(batch.uri), null);
    }
  }
});
