import assert from 'node:assert/strict';
import test from 'node:test';
import {
  createUpdaterCanceledError,
  isRetryableUpdaterError,
  sanitizeUpdaterErrorMessage,
} from './updaterRetry.ts';

test('isRetryableUpdaterError ignores query tokens inside presigned URLs', () => {
  const s3Timeout =
    'error sending request for url (https://objects.githubusercontent.com/github-production-release-asset/app.dmg?X-Amz-Algorithm=AWS4-HMAC-SHA256&X-Amz-Signature=abcdef123456): operation timed out';
  const cdnReset =
    'error sending request for url (https://cdn.example.com/release/app.tar.gz?checksum=sha256-deadbeef): connection reset';
  const s3ServiceUnavailable =
    'failed to fetch https://objects.githubusercontent.com/release/app.dmg?X-Amz-Signature=abcdef123456: status code 503';

  assert.equal(isRetryableUpdaterError(new Error(s3Timeout)), true);
  assert.equal(isRetryableUpdaterError(cdnReset), true);
  assert.equal(isRetryableUpdaterError(s3ServiceUnavailable), true);
});

test('isRetryableUpdaterError does not match retry hints inside URLs', () => {
  const nonRetryableWithNetworkHost =
    'failed to parse manifest from https://timeout.network.example.com/latest.json';
  const urlOnly = 'https://cdn.example.com/timeout?status=503';

  assert.equal(isRetryableUpdaterError(nonRetryableWithNetworkHost), false);
  assert.equal(isRetryableUpdaterError(urlOnly), false);
});

test('isRetryableUpdaterError preserves non-retryable, canceled, and HTTP status classification', () => {
  assert.equal(
    isRetryableUpdaterError('invalid signature for https://github.com/org/repo/releases/download/v1.0.0/app.tar.gz.sig'),
    false,
  );
  assert.equal(isRetryableUpdaterError('checksum verification failed'), false);
  assert.equal(isRetryableUpdaterError(createUpdaterCanceledError()), false);
  assert.equal(isRetryableUpdaterError('request failed with status code 404'), false);
  assert.equal(isRetryableUpdaterError('request failed with status code 408'), true);
  assert.equal(isRetryableUpdaterError('request failed with HTTP 429'), true);
  assert.equal(isRetryableUpdaterError('request failed with status code 503'), true);
});

test('sanitizeUpdaterErrorMessage redacts URLs cleanly', () => {
  const sanitized = sanitizeUpdaterErrorMessage(
    'error sending request for url (https://objects.githubusercontent.com/app.dmg?X-Amz-Signature=secret): timed out',
  );
  assert.equal(sanitized, 'error sending request for url ([URL]): timed out');
});
