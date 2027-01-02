import assert from 'node:assert/strict';
import test from 'node:test';
import type { TFunction } from 'i18next';
import { codexBackgroundError } from './codexBackgroundError';

test('wakeup decode failures localize the status, leaving other diagnostics intact', () => {
  const t = ((key: string, options: { status: string }) => [key, options.status].join(' ')) as TFunction;
  assert.equal(codexBackgroundError(new Error('CODEX_WAKEUP_RESPONSE_DECODE (HTTP 403)'), t),
    'codex.wakeup.responseDecodeFailed 403');
  assert.equal(codexBackgroundError('unexpected end of stream', t), 'unexpected end of stream');
});
