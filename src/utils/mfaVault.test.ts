import assert from 'node:assert/strict';
import { createHmac } from 'node:crypto';
import test from 'node:test';
import {
  exportGoogleAuthenticatorMigrationUris, getMfaOtpToken, getMfaTimeRemaining,
  normalizeMfaRecord, parseGoogleAuthenticatorMigrationBatch, parseMfaCredentialInput,
  toMfaSecretIdentity,
} from './mfaVault';

const key = 'GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ';
const uri = (algorithm: string, digits: number, period: number) =>
  `otpauth://totp/Example:alice?secret=${key}&algorithm=${algorithm}&digits=${digits}&period=${period}`;

function expected(algorithm: string, digits: number, period: number, seconds: number) {
  const counter = Buffer.alloc(8);
  counter.writeBigUInt64BE(BigInt(Math.floor(seconds / period)));
  const hash = createHmac(algorithm, '12345678901234567890').update(counter).digest();
  const number = hash.readUInt32BE(hash[hash.length - 1] & 15) & 0x7fffffff;
  return String(number % 10 ** digits).padStart(digits, '0');
}

test('query, save and JSON recovery keep TOTP parameters across clock boundaries', t => {
  let second = 45;
  t.mock.method(Date, 'now', () => second * 1000);
  for (const algorithm of ['SHA1', 'SHA256', 'SHA512']) {
    for (const digits of [6, 8]) {
      for (const period of [15, 30, 60]) {
        const parsed = parseMfaCredentialInput(uri(algorithm, digits, period))!;
        assert.equal(parsed.accountName, 'Example:alice');
        const restored = normalizeMfaRecord(JSON.parse(JSON.stringify(parsed)))!;
        assert.equal(restored.secret, parsed.secret);
        for (second of [45, 59, 60, 61]) {
          assert.equal(getMfaOtpToken(restored.secret), expected(algorithm, digits, period, second));
          assert.equal(getMfaTimeRemaining(second, restored.secret), period - second % period);
        }
      }
    }
  }
});

test('default credentials keep the legacy identity; labels do not change configured TOTP identity', () => {
  const identity = (input: string) => toMfaSecretIdentity(parseMfaCredentialInput(input)!.secret);
  assert.equal(identity(uri('SHA1', 6, 30)), identity(key));
  const configured = uri('SHA256', 8, 60);
  assert.notEqual(identity(configured), identity(key));
  assert.equal(identity(configured), identity(configured.replace('alice', 'bob')));
  assert.equal(toMfaSecretIdentity(key + '===='), toMfaSecretIdentity(key));
  assert.equal(parseMfaCredentialInput('invalid!'), null);
});

test('Google migration round trips mixed algorithms and digits without dropping valid entries', () => {
  const records = ['SHA1','SHA256','SHA512'].flatMap(algorithm =>
    [6, 8].map(digits => normalizeMfaRecord({ secret: uri(algorithm, digits, 30) })!));
  const [batch] = exportGoogleAuthenticatorMigrationUris(records);
  const restored = parseGoogleAuthenticatorMigrationBatch(batch.uri)!;
  assert.deepEqual(restored.credentials.map(v => v.secret), records.map(v => v.secret));
  assert.equal(new Set(records.map(v => v.secret)).size, 6);
  assert.throws(() => exportGoogleAuthenticatorMigrationUris([
    normalizeMfaRecord({ secret: uri('SHA1', 6, 60) })!,
  ]), /migrationUnsupportedParameters/);
});

test('an unsupported migration entry is reported without changing a valid code in the same QR', () => {
  // OtpParameters fields: secret (1), algorithm (4), digits (5), type (6).
  const entry = (algorithm: number) => [10, 10, 10, 2, 1, 2, 32, algorithm, 40, 2, 48, 2];
  const data = btoa(String.fromCharCode(...entry(2), ...entry(4)));
  const batch = parseGoogleAuthenticatorMigrationBatch(
    'otpauth-migration://offline?' + new URLSearchParams({ data }),
  )!;
  assert.equal(batch.skipped, 1);
  assert.equal(batch.credentials.length, 1);
  assert.match(batch.credentials[0].secret, /algorithm=SHA256&digits=8&period=30/);
});

test('invalid OTP URIs are not silently regenerated as default TOTP codes', () => {
  for (const raw of [
    uri('unknown', 6, 30), 'otpauth://hotp/alice?secret=' + key + '&counter=2',
    'secret=' + key + '&period=-2', 'secret=' + key + '&algorithm=unknown',
    'secret=%ZZ&algorithm=SHA1',
  ]) assert.equal(getMfaOtpToken(raw), '');
  assert.equal(getMfaOtpToken('secret=' + key + '&digits=8&period=60&algorithm=SHA256').length, 8);
});

test('migration import restores unescaped plus signs decoded as spaces by URLSearchParams', () => {
  // Construct a payload guaranteed to contain '+' in standard base64 (byte 6 = 0xf8 => 6-bit 62 => '+').
  const plusEntry = [10, 12, 10, 4, 0x00, 0x00, 0xf8, 0x00, 32, 1, 40, 1, 48, 2];
  const plusB64 = btoa(String.fromCharCode(...plusEntry));
  assert.ok(plusB64.includes('+'), `expected + in ${plusB64}`);
  const plusBatch = parseGoogleAuthenticatorMigrationBatch('otpauth-migration://offline?data=' + plusB64)!;
  assert.equal(plusBatch.credentials.length, 1);
  assert.equal(plusBatch.skipped, 0);
});
