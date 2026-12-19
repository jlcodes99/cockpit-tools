import assert from 'node:assert/strict';
import test from 'node:test';
import type { CodexAccount } from '../types/codex';
import { needsBrowserAuthorization, newPendingEmails, parsePendingList, savePendingEmails } from './codexPendingOAuthBatch';

test('the queue follows Cockpit OAuth status and excludes other sign-in methods', () => {
  const needsAuth = (fields: Partial<CodexAccount>) => needsBrowserAuthorization(fields as CodexAccount);
  assert.equal(needsAuth({ authorization_status: 'pending' }), true);
  assert.equal(needsAuth({ requires_reauth: true }), true);
  assert.equal(needsAuth({ reauth_reason: 'token_invalidated' }), true);
  assert.equal(needsAuth({ requires_reauth: true, reauth_reason: 'refresh_token_reused' }), false);
  assert.equal(needsAuth({ requires_reauth: true, token_source_mode: 'chatgpt_web_session' }), false);
  assert.equal(needsAuth({ requires_reauth: true, auth_mode: 'apikey' }), false);
  assert.equal(needsAuth({ requires_reauth: false }), false);
});

test('only the first column is retained, including on invalid and repeated rows', () => {
  const preview = parsePendingList([
    '\uFEFF Alice+team@example.com ----discard-a----discard-b',
    '  ',
    'alice+TEAM@EXAMPLE.com----discard-c',
    '----discard-d----discard-e',
    'bad input----other@example.com',
    'bob@sub.example.org',
  ].join('\r\n'));
  assert.deepEqual(preview, {
    entries: [{ line: 1, email: 'Alice+team@example.com' }, { line: 6, email: 'bob@sub.example.org' }],
    invalid: [4, 5],
    repeated: [3],
    ignoredColumns: true,
  });
});

test('empty input and malformed addresses never produce pending accounts', () => {
  const preview = parsePendingList('\r   \ra@b\ra@.com\rx..y@z.com\rname <a@b.co>\ra@-b.co\ra@b.co @c.co\r' + 'x'.repeat(65) + '@example.com');
  assert.deepEqual(preview.entries, []);
  assert.deepEqual(preview.invalid, [3, 4, 5, 6, 7, 8, 9]);
  assert.equal(preview.ignoredColumns, false);
});

test('existing accounts and drafts are skipped case-insensitively', () => {
  const { entries } = parsePendingList('a@example.com\nb@example.com\nc@example.com');
  assert.deepEqual(newPendingEmails(entries, [{ email: ' A@example.COM ' }, { email: 'c@example.com' }]),
    [{ line: 2, email: 'b@example.com' }]);
});

test('a failed write does not leak errors, overwrite successful rows or stop later writes', async () => {
  const { entries } = parsePendingList('a@example.com----discard\nb@example.com\nc@example.com');
  const progress: number[] = [];
  const calls: string[] = [];
  const result = await savePendingEmails(entries, async (email) => {
    calls.push(email);
    if (email === 'b@example.com') throw new Error('discard');
    return email;
  }, () => false, (n) => progress.push(n));
  assert.deepEqual(calls, ['a@example.com', 'b@example.com', 'c@example.com']);
  assert.deepEqual(result, { saved: ['a@example.com', 'c@example.com'], failed: [entries[1]], unprocessed: [] });
  assert.deepEqual(progress, [1, 2, 3]);
});

test('stopping finishes only the in-flight write and keeps the rest for retry', async () => {
  const { entries } = parsePendingList('a@example.com\nb@example.com');
  let stopped = false;
  const result = await savePendingEmails(entries, async (email) => {
    stopped = true;
    return email;
  }, () => stopped, () => {});
  assert.deepEqual(result, { saved: ['a@example.com'], failed: [], unprocessed: [entries[1]] });
});
