import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';
import * as confirmation from '../utils/codexLaunchConfirmation';

test('Windows late confirmation ignores previous PIDs and other profiles without launching again', async (t) => {
  const target = {
    instanceId: 'managed',
    excludedPids: confirmation.codexLaunchExcludedPids('CODEX_START_CONFIRMATION_UNCERTAIN:{"beforePids":[12]}'),
    steps: [{ id: 'checkInstance', details: { userDataDir: 'C:\\Profiles\\Chosen' } }],
  };
  const instance = { id: target.instanceId, running: true, userDataDir: 'c:/profiles/chosen/', lastPid: 12 };
  const pending = deferred<(typeof instance)[]>();
  const calls: string[] = [];
  const hook = loadHookModule(new URL('./useCodexLaunchConfirmation.ts', import.meta.url), {
    '../utils/codexLaunchConfirmation': confirmation,
    '../services/codexInstanceService': {
      listInstancesForLaunchConfirmation: async () => {
        calls.push('list');
        return calls.length === 1 ? [
          instance,
          { ...instance, id: 'other', lastPid: 13 },
          { ...instance, userDataDir: 'c:/profiles/different', lastPid: 14 },
        ] : pending.promise;
      },
      startInstance: () => calls.push('unexpected launch'),
    },
  });
  t.after(() => hook.unmount());
  hook.render(() => hook.exports.useCodexLaunchConfirmation(target, () => calls.push('confirmed')));
  await settlePromises();
  assert.deepEqual(calls, ['list']);
  const check = hook.flush().check;
  const manual = check();
  assert.equal(check(), manual);
  pending.resolve([{ ...instance, lastPid: 15 }]);
  assert.equal(await manual, true);
  assert.deepEqual(calls, ['list', 'list', 'confirmed']);
});
