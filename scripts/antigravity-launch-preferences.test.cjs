const test = require('node:test');
const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const { join } = require('node:path');
const vm = require('node:vm');

const script = readFileSync(join(__dirname, '../src-tauri/src/modules/antigravity_launch_preferences.js'), 'utf8');

async function apply({ disabled = false, allowed = true, sandbox, layout = true, permission = 'default' }) {
  const values = {};
  const settings = {
    getPrefValue: name => values[name],
    setPrefValues: updates => Object.assign(values, updates),
    getConfiguredMagicWorkspaceVcs() {},
  };
  const policy = {
    fetchStatus: 'loaded',
    sandboxSupported: sandbox,
    isSettingDisabled: name => name === 'permissionPreset' ? disabled : !layout,
    isSettingOptionAllowed: () => allowed,
    getEffectiveSettingValue() {},
  };
  const fiber = {
    memoizedProps: { value: { getState: () => settings } },
    return: { memoizedProps: { value: policy }, alternate: null },
  };
  const window = {};
  const document = { querySelector: () => ({ __reactFiber$test: fiber }) };
  const run = vm.runInNewContext(script, { window, document });
  const preferences = { layout: 'software_engineering', permission };
  run(preferences);
  await Promise.resolve();
  return { state: run(preferences), values };
}

test('restricted presets preserve permissions and still apply an allowed layout', async () => {
  for (const [options, reason] of [
    [{ disabled: true }, 'preset_disabled'],
    [{ allowed: false }, 'option_disallowed'],
    [{ sandbox: false }, 'sandbox_unsupported'],
    [{}, 'sandbox_unknown'],
  ]) {
    assert.deepEqual(await apply(options), {
      state: 'permission_restricted:' + reason,
      values: { project4kMode: 1 },
    });
  }
  assert.deepEqual(await apply({ layout: false, disabled: true }), {
    state: 'restricted:preset_disabled', values: {},
  });
});

test('unrelated sandbox and layout restrictions do not block supported presets', async () => {
  const turbo = await apply({ sandbox: false, permission: 'turbo' });
  assert.equal(turbo.state, 'applied');
  assert.equal(turbo.values.permissionPreset, 3);
  const normal = await apply({ layout: false, sandbox: true });
  assert.equal(normal.state, 'layout_restricted');
  assert.equal(normal.values.permissionPreset, 1);
  assert.equal(normal.values.project4kMode, undefined);
});
