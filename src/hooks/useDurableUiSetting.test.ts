import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';

test('notice follows account availability until explicitly toggled, including a saved open value', t => {
  let stored: string | null = null;
  const changes: string[] = [];
  const view = loadHookModule(new URL('./useDurableUiSetting.ts', import.meta.url), {
    '../utils/durableUiSettings': {
      areDurableUiSettingsHydrated: () => true,
      readDurableUiSetting: () => stored,
      subscribeDurableUiSetting: () => () => {},
      previewDurableUiSetting: (_key: string, value: string) => { stored = value; changes.push(value); },
    },
  });
  t.after(view.unmount);
  const render = (hasAccounts: boolean) => view.render(() => view.exports.useDurableUiBooleanSetting('notice', hasAccounts));
  assert.equal(render(false)[0], false);
  const [collapsed, set] = render(true);
  assert.equal(collapsed, true);
  assert.deepEqual(changes, []);
  set((previous: boolean) => !previous);
  assert.equal(render(true)[0], false);
  set(false);
  assert.deepEqual(changes, ['0']);
  render(true)[1](true);
  assert.equal(render(false)[0], true);
  assert.deepEqual(changes, ['0', '1']);
});
