import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';

test('named account launch and staged switch target only the requested Desktop instance IPC', async () => {
  const calls: any[] = [];
  const mock = loadHookModule(new URL('./accountService.ts', import.meta.url), {
    '@tauri-apps/api/core': { invoke: async (...args: any[]) => { calls.push(args); } },
    '../utils/antigravityRuntimeTarget': {},
  });
  await mock.exports.switchAntigravityDesktopInstance('account-B', 'instance-two', true);
  await mock.exports.switchAntigravityDesktopInstance('account-C', 'instance-two', false);
  assert.deepEqual(JSON.parse(JSON.stringify(calls)), [
    ['antigravity_legacy_start_instance', { instanceId: 'instance-two', accountId: 'account-B', launch: true }],
    ['antigravity_legacy_start_instance', { instanceId: 'instance-two', accountId: 'account-C', launch: false }],
  ]);
});
