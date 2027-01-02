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

const nsis = {
  platform: 'windows', updater_target: 'windows-x86_64-nsis', windows_update_path_safe: true,
  windows_portable: false, linux_install_kind: 'unknown', linux_managed_install_supported: false,
};
const msi = { ...nsis, updater_target: 'windows-x86_64-msi' };
const exeUrl = 'https://example.invalid/Cockpit.Tools_x64-setup.exe?download=1';
const msiUrl = 'https://example.invalid/Cockpit.Tools_x64_en-US.msi';

for (const scenario of [
  { name: 'matching EXE', initial: nsis, fresh: nsis, raw: { url: exeUrl }, allow: true },
  { name: 'matching MSI platform', initial: msi, fresh: msi,
    raw: { platforms: { [msi.updater_target]: { url: msiUrl } } }, allow: true },
  { name: 'changed package type', initial: nsis, fresh: msi, raw: { url: msiUrl } },
  { name: 'missing safety result', initial: nsis, fresh: { ...nsis, windows_update_path_safe: undefined },
    raw: { url: exeUrl } },
  { name: 'MSI listed for NSIS', initial: nsis, fresh: nsis, raw: { url: msiUrl } },
  { name: 'EXE in MSI platform overrides top-level URL', initial: msi, fresh: msi,
    raw: { url: msiUrl, platforms: { [msi.updater_target]: { url: exeUrl } } } },
  { name: 'missing installer', initial: nsis, fresh: nsis, raw: {} },
  { name: 'invalid URL', initial: nsis, fresh: nsis, raw: { url: 'bad.exe' } },
  { name: 'path no longer matches', initial: nsis, fresh: { ...nsis, windows_update_path_safe: false },
    raw: { url: exeUrl }, manual: true },
  { name: 'portable marker', initial: nsis, fresh: { ...nsis, windows_portable: true },
    raw: { url: exeUrl }, manual: true },
  { name: 'probe failed', initial: nsis, fresh: null, raw: { url: exeUrl } },
]) {
  test(`Windows pre-install check bypasses the startup cache: ${scenario.name}`, async () => {
    let calls = 0;
    const hook = loadHookModule(new URL('./useUpdaterRuntime.ts', import.meta.url), {
      '@tauri-apps/api/core': { async invoke(command: string) {
        assert.equal(command, 'get_update_runtime_info');
        if (++calls === 1) return scenario.initial;
        if (!scenario.fresh) throw new Error('UPDATE_RUNTIME_DETECTION_TIMEOUT');
        return scenario.fresh;
      } },
      '../utils/updaterRetry': { sanitizeUpdaterErrorMessage },
    }, { URL });
    const state = hook.render(() => hook.exports.useUpdaterRuntime(() => {}));
    await state.loadUpdateRuntimeInfo();
    const runtime = await state.recheckWindowsInstall(scenario.raw);
    assert.equal(calls, 2);
    assert.equal(canInstallUpdateInAppForRuntime(runtime, true), Boolean(scenario.allow));
    assert.equal(runtime, scenario.allow || scenario.manual ? scenario.fresh : null);
    assert.equal(hook.flush().updateRuntimeInfo, runtime);
    assert.equal(state.updateRuntimeInfoRef.current, runtime);
    hook.unmount();
  });
}
