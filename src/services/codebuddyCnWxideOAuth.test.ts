import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';

test('WXIDE secondary OAuth uses the registered CodeBuddy CN commands and argument names', async () => {
  const calls: Array<{ command: string; args?: unknown }> = [];
  const start = {
    loginId: 'wxide-login-1',
    verificationUri: 'https://open.weixin.qq.com/connect/oauth2/authorize?uuid=secret',
    expiresIn: 120,
    intervalSeconds: 2,
  };
  const account = { id: 'wxide-account-1', email: 'wxide@example.com' };
  const { exports: service } = loadHookModule(
    new URL('./codebuddyCnService.ts', import.meta.url),
    {
      '@tauri-apps/api/core': {
        async invoke(command: string, args?: unknown) {
          calls.push({ command, args });
          if (command === 'codebuddy_cn_wxide_login_start') return start;
          if (command === 'codebuddy_cn_wxide_login_complete') return account;
          return undefined;
        },
      },
    },
  );

  assert.deepEqual(await service.startCodebuddyCnWxideOAuthLogin(), start);
  assert.deepEqual(await service.completeCodebuddyCnWxideOAuthLogin('wxide-login-1'), account);
  await service.cancelCodebuddyCnWxideOAuthLogin('wxide-login-1');
  await service.cancelCodebuddyCnWxideOAuthLogin();

  assert.deepEqual(JSON.parse(JSON.stringify(calls)), [
    { command: 'codebuddy_cn_wxide_login_start' },
    { command: 'codebuddy_cn_wxide_login_complete', args: { loginId: 'wxide-login-1' } },
    { command: 'codebuddy_cn_wxide_login_cancel', args: { loginId: 'wxide-login-1' } },
    { command: 'codebuddy_cn_wxide_login_cancel', args: { loginId: null } },
  ]);
});