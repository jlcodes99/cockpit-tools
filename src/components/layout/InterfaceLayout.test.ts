import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';
import { initialInterfaceLayout, INTERFACE_LAYOUT_KEY, isInterfaceLayout, type InterfaceLayout } from '../../utils/interfaceLayout';

test('only a known pre-1.7 installation starts in the classic layout', () => {
  for (const version of ['0.15.2', 'v1.6.9', '1.6.10']) assert.equal(initialInterfaceLayout(version), 'classic');
  for (const version of ['', 'unavailable', '1.7.0', '1.10.0', '2.0.0']) assert.equal(initialInterfaceLayout(version), 'modern');
  assert.equal(isInterfaceLayout('legacy'), false);
  assert.equal(isInterfaceLayout('modern'), true);
  assert.equal(isInterfaceLayout('classic'), true);
});

function setup(saved: InterfaceLayout | null = null) {
  const hydration = deferred<void>();
  const writes: Array<{ value: InterfaceLayout; done: ReturnType<typeof deferred<void>> }> = [];
  const hook = loadHookModule(new URL('./InterfaceLayout.tsx', import.meta.url), {
    '../../hooks/useDurableUiSetting': { useDurableUiSetting: () => saved },
    '../../utils/durableUiSettings': {
      hydrateDurableUiSettings: () => hydration.promise,
      readDurableUiSetting: () => saved,
      saveDurableUiSetting(key: string, value: InterfaceLayout, optimistic: boolean) {
        assert.equal(key, INTERFACE_LAYOUT_KEY);
        assert.equal(optimistic, true);
        saved = value;
        const done = deferred<void>();
        writes.push({ value, done });
        return done.promise;
      },
    },
  });
  const render = () => hook.render(() => hook.exports.InterfaceLayoutProvider({ children: null })).props.value;
  return { hydration, writes, render, unmount: hook.unmount };
}

test('upgrades receive one switch prompt, fresh installations receive none and saved layouts win', async () => {
  for (const previous of ['1.6.9', '1.7.0', '']) {
    const { hydration, writes, render, unmount } = setup();
    assert.equal(render().resolved, false);
    render().initialize(previous);
    render().initialize(previous);
    hydration.resolve();
    await settlePromises();
    assert.deepEqual(writes.map(write => write.value), [previous === '1.6.9' ? 'classic' : 'modern']);
    writes[0].done.resolve();
    await settlePromises();
    assert.equal(render().resolved, true);
    assert.equal(render().showChoice, !!previous);
    render().dismiss();
    render().initialize(previous);
    assert.equal(render().showChoice, false);
    assert.equal(writes.length, 1);
    unmount();
  }
  for (const value of ['classic', 'modern'] as const) {
    const saved = setup(value);
    saved.render().initialize(value === 'classic' ? '1.7.0' : '1.6.9');
    saved.hydration.resolve();
    await settlePromises();
    assert.equal(saved.writes.length, 0);
    assert.equal(saved.render().classic, value === 'classic');
    assert.equal(saved.render().showChoice, false);
    saved.unmount();
  }
});

test('choosing while the preference read is pending wins over a late upgrade decision', async t => {
  const { hydration, render, writes, unmount } = setup();
  t.after(unmount);
  render().initialize('1.6.9');
  render().choose('modern');
  hydration.resolve();
  writes[0].done.resolve();
  await settlePromises();
  assert.deepEqual(writes.map(w => w.value), ['modern']);
  assert.equal(render().showChoice, false);
  assert.equal(render().failed, false);
});

test('only the latest choice may report a save error and retry clears it', async t => {
  const { render, writes, unmount } = setup('modern');
  t.after(unmount);
  render().choose('classic');
  render().choose('modern');
  writes[0].done.reject(new Error('superseded'));
  writes[1].done.resolve();
  await settlePromises();
  assert.equal(render().failed, false);
  render().choose('classic');
  writes[2].done.reject(new Error('write error'));
  await settlePromises();
  assert.equal(render().failed, true);
  render().choose('classic');
  writes[3].done.resolve();
  await settlePromises();
  assert.equal(render().failed, false);
});

test('the upgrade dialog leaves the chosen default on dismissal and stays open after a failed switch', async t => {
  const { render, writes, unmount, hydration } = setup();
  t.after(unmount);
  render().initialize('1.7.0');
  hydration.resolve();
  await settlePromises();
  writes[0].done.resolve();
  await settlePromises();
  assert.equal(render().showChoice, true);
  render().choose('classic');
  assert.equal(render().saving, true);
  assert.equal(render().showChoice, true);
  writes[1].done.reject(new Error('write failed'));
  await settlePromises();
  assert.equal(render().failed, true);
  assert.equal(render().showChoice, true);
  render().choose('classic');
  assert.equal(render().failed, false);
  writes[2].done.resolve();
  await settlePromises();
  assert.equal(render().showChoice, false);
  assert.equal(render().classic, true);
});

test('an older committed snapshot cannot replace the layout cache after a newer choice', () => {
  const storage = new Map<string, string>();
  const window = Object.assign(new EventTarget(), {
    localStorage: {
      getItem: (key: string) => storage.get(key) ?? null,
      setItem: (key: string, value: string) => storage.set(key, value),
    },
  });
  const hook = loadHookModule(new URL('../../utils/durableUiSettings.ts', import.meta.url), {}, { window, Event, CustomEvent: Event });
  const ui = hook.exports as typeof import('../../utils/durableUiSettings');
  const apply = (layout: InterfaceLayout, revision: number) => ui.applyDurableUiSnapshot({
    values: { [INTERFACE_LAYOUT_KEY]: layout }, revisions: { [INTERFACE_LAYOUT_KEY]: revision },
  }, true);
  apply('classic', 1);
  assert.equal(storage.get(INTERFACE_LAYOUT_KEY), 'classic');
  apply('modern', 3);
  apply('classic', 2);
  assert.equal(storage.get(INTERFACE_LAYOUT_KEY), 'modern');
  assert.equal(ui.readDurableUiSetting(INTERFACE_LAYOUT_KEY), 'modern');
});
