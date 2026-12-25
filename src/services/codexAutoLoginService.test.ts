import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';

test('codex auto login service invokes the expected commands', async () => {
  const calls: Array<[string, unknown]> = [];
  const h = loadHookModule(new URL('./codexAutoLoginService.ts', import.meta.url), {
    '@tauri-apps/api/core': {
      invoke: async (command: string, args: unknown) => {
        calls.push([command, args]);
        if (command === 'codex_auto_login_preview') {
          return { entries: [{ line: 1, email: 'a@example.com' }], invalidLines: [], repeatedLines: [] };
        }
        if (command === 'codex_auto_login_start') return 'session-1';
        if (command === 'codex_auto_login_cancel') return true;
        return { status: 'running' };
      },
    },
    '@tauri-apps/api/event': {
      listen: async () => () => undefined,
    },
  });

  const preview = await h.exports.previewCodexAutoLogin('a@example.com----pw----JBSWY3DPEHPK3PXP');
  assert.deepEqual(preview.entries, [{ line: 1, email: 'a@example.com' }]);
  assert.equal(await h.exports.startCodexAutoLogin('raw'), 'session-1');
  assert.equal(await h.exports.cancelCodexAutoLogin(), true);
  assert.deepEqual(await h.exports.codexAutoLoginStatus(), { status: 'running' });

  assert.deepEqual(JSON.parse(JSON.stringify(calls.map(([command]) => command))), [
    'codex_auto_login_preview',
    'codex_auto_login_start',
    'codex_auto_login_cancel',
    'codex_auto_login_status',
  ]);
  assert.deepEqual(JSON.parse(JSON.stringify(calls[1][1])), { text: 'raw' });
  h.unmount();
});
