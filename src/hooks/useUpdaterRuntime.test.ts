import test from 'node:test';
import assert from 'node:assert/strict';
import { deferred, loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';
import { sanitizeUpdaterErrorMessage } from '../utils/updaterRetry';
import { canInstallUpdateInAppForRuntime } from '../utils/linuxUpdateProgress';
import type { UpdateRuntimeInfo } from '../types/updater';

test('startup and manual checks share portable detection and recover from a failed probe', async () => {
  const probe = deferred<UpdateRuntimeInfo>();
  let calls = 0;
  const log: string[] = [];
  const targets: string[] = [];
  const runtime = {
    platform: 'windows', windows_portable: true, updater_target: 'windows-x86_64-nsis',
    linux_install_kind: 'unknown', linux_managed_install_supported: false,
  };
  const hook = loadHookModule(new URL('./useUpdaterRuntime.ts', import.meta.url), {
    '@tauri-apps/api/core': { invoke(name: string) {
      assert.equal(name, 'get_update_runtime_info');
      return ++calls === 1 ? probe.promise : Promise.resolve(runtime);
    } },
    '@tauri-apps/plugin-updater': { check({ target }: { target: string }) { targets.push(target); } },
    '../utils/updaterRetry': { sanitizeUpdaterErrorMessage },
  }, { console: { error() {} } });
  const writeLog = (_: string, message: string) => log.push(message);
  const state = hook.render(() => hook.exports.useUpdaterRuntime(writeLog));
  hook.replayEffects();
  const pending = state.loadUpdateRuntimeInfo();
  assert.equal(calls, 1);
  assert.equal(state.updateRuntimeInfoLoaded, false);
  probe.reject(new Error('UPDATE_RUNTIME_DETECTION_TIMEOUT'));
  assert.equal(await pending, null);
  await settlePromises();
  assert.equal(log.length, 1);
  const failed = hook.flush();
  assert.equal(failed.updateRuntimeInfoLoaded, true);
  assert.equal(canInstallUpdateInAppForRuntime(failed.updateRuntimeInfo, true), false);
  await Promise.all([failed.runUpdaterCheck(), failed.loadUpdateRuntimeInfo()]);
  assert.equal(calls, 2);
  assert.deepEqual(targets, ['windows-x86_64-nsis']);
  const ready = hook.flush();
  assert.equal(ready.updateRuntimeInfo.windows_portable, true);
  assert.equal(canInstallUpdateInAppForRuntime(ready.updateRuntimeInfo, true), false);
  assert.equal(await ready.loadUpdateRuntimeInfo(), runtime);
  assert.equal(calls, 2);
  hook.unmount();
});
