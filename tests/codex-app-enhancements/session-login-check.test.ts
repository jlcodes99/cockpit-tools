import assert from 'node:assert/strict';
import test from 'node:test';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';

const source = readFileSync(new URL('../../src-tauri/src/modules/codex_app_enhancements/session_login_check.js', import.meta.url), 'utf8');

test('desktop switch diagnostics distinguish workspace, login and missing evidence without returning identifiers', async () => {
  const check = runInNewContext(source, { location: new URL('app://-/index.html') });
  const compare = (result: unknown) => check(async (_: string, run: Function, options: { coalesce: boolean }) => {
    assert.equal(options.coalesce, false);
    return run(async (name: string, args: unknown) => {
      assert.equal(name, 'account/read');
      assert.deepEqual(JSON.parse(JSON.stringify(args)), { refreshToken: false });
      return { result };
    });
  }, 'alice', 'workspace');
  const matched = { account: { type: 'chatgpt' }, userId: 'alice', workspaceRouting: { chatgptAccountId: 'workspace' } };
  assert.equal(await compare(matched), 'matched');
  assert.equal(await compare({ ...matched, userId: 'bob' }), 'user_mismatch');
  assert.equal(await compare({ ...matched, workspaceRouting: { chatgptAccountId: 'other' } }), 'workspace_mismatch');
  assert.equal(await compare({ account: { type: 'apiKey' } }), 'mode_mismatch');
  assert.equal(await compare({ ...matched, workspaceRouting: null }), 'unknown');
  assert.equal(await compare(null), 'unknown');
  const external = runInNewContext(source, { location: new URL('https://example.invalid/') });
  assert.equal(await external(() => assert.fail('external page must not be queried')), 'unknown');
});
