import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule } from '../../tests/helpers/reactHookHarness';

test('independent CLI uses its own instances, scoped session references and single-flight recent usage', async () => {
  const usage = deferred<unknown[]>();
  const calls: Array<{ command: string; args: any }> = [];
  const { exports: svc } = loadHookModule(new URL('./codebuddyCliService.ts', import.meta.url), {
    '@tauri-apps/api/core': { invoke: async (command: string, args: any) => {
      calls.push({ command, args });
      if (command === 'codebuddy_cli_recent_usage') return usage.promise;
      if (command === 'codebuddy_cli_list_instances') return [
        { id: 'desktop', account: { region: 'china', accountId: 'alice' } },
        { id: 'terminal', account: { cliLoginId: 'alice' }, workingDir: '/project' },
      ];
      if (command === 'codebuddy_cli_launch') return;
      throw new Error('unexpected desktop credential operation');
    } },
  });
  const instances = await svc.listCliInstances();
  assert.equal(instances.length, 1);
  assert.equal(instances[0].id, 'terminal');
  const target = { kind: 'session', cliLoginId: 'alice', session: { project: 'demo', sessionId: 'abc' } };
  await svc.launchCodebuddyCli(target, 'system');
  assert.equal(calls[1].args.target, target);
  assert.equal(calls[1].args.customCommand, undefined);
  const first = svc.listCliUsage('alice');
  assert.equal(svc.listCliUsage('alice'), first);
  assert.notEqual(svc.listCliUsage('bob'), first);
  assert.deepEqual(calls.slice(2).map(row => row.args.accountId), ['alice', 'bob']);
  usage.resolve([]);
  await first;
  assert.notEqual(svc.listCliUsage('alice'), first);
});
