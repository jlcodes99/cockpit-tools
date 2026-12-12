import assert from 'node:assert/strict';
import test from 'node:test';
import { Root } from 'protobufjs/light.js';
import {
  getMfaOtpToken,
  normalizeMfaRecord,
  parseMfaCredentialInput,
  parseMfaCredentialInputs,
} from './mfaVault';

const testSecret = 'GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ';
const testUri = `otpauth://totp/Example:fixture?secret=${testSecret}&issuer=Example`;
const migrationPayload = Root.fromJSON({
  nested: {
    Payload: { fields: { entries: { rule: 'repeated', type: 'Entry', id: 1 } } },
    Entry: {
      fields: {
        secret: { type: 'bytes', id: 1 },
        algorithm: { type: 'int32', id: 4 },
        digits: { type: 'int32', id: 5 },
        type: { type: 'int32', id: 6 },
      },
    },
  },
}).lookupType('Payload');

function migrationUri(entries: Array<{ algorithm?: number; digits?: number; type: number }>): string {
  const encoded = migrationPayload.encode({
    entries: entries.map(entry => ({ ...entry, secret: Uint8Array.of(1, 2, 3, 4) })),
  }).finish();
  const data = Buffer.from(encoded).toString('base64');
  return `otpauth-migration://offline?${new URLSearchParams({ data })}`;
}

test('imports a bare secret and TOTP URIs using the default parameters', () => {
  assert.deepEqual(parseMfaCredentialInput(testSecret), { accountName: '', secret: testSecret });
  const credential = { accountName: 'Example:fixture', secret: testSecret };
  assert.deepEqual(parseMfaCredentialInput(testUri), credential);
  assert.deepEqual(parseMfaCredentialInput(`${testUri}&algorithm=SHA1&digits=6&period=30`), credential);
});

test('rejects TOTP settings that a bare secret would lose', () => {
  for (const parameter of ['period=60', 'digits=8', 'algorithm=SHA256']) {
    assert.deepEqual(parseMfaCredentialInputs(`${testUri}&${parameter}`), [], parameter);
  }
});

test('rejects a mixed Google Authenticator migration that contains unsupported entries', () => {
  const defaultEntry = { type: 2, algorithm: 1, digits: 1 };
  assert.equal(parseMfaCredentialInputs(migrationUri([defaultEntry])).length, 1);
  assert.equal(parseMfaCredentialInputs(migrationUri([{ type: 2 }])).length, 1);
  for (const unsupported of [{ algorithm: 2 }, { digits: 2 }, { type: 1 }]) {
    const uri = migrationUri([defaultEntry, { ...defaultEntry, ...unsupported }]);
    assert.equal(parseMfaCredentialInputs(uri).length, 0, JSON.stringify(unsupported));
  }
});

test('keeps the source URI and metadata when reading a stored non-default credential', () => {
  const accountName = 'My existing label';
  const secret = `${testUri}&period=60`;
  const record = normalizeMfaRecord({ accountName, secret, remark: 'kept', time: 123 });
  assert.ok(record);
  assert.equal(record.secret, secret);
  assert.equal(record.accountName, accountName);
  assert.equal(record.remark, 'kept');
  assert.equal(record.time, 123);
});

test('account notes can keep a non-default URI and still generate the configured code', () => {
  const secret = `${testUri}&period=60&digits=8`;
  const record = parseMfaCredentialInput(secret);
  assert.ok(record);
  assert.equal(record.secret, secret);
  assert.match(getMfaOtpToken(record.secret), /^\d{8}$/);
});
