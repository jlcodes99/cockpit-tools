import assert from 'node:assert/strict';
import { test } from 'node:test';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { useAntigravitySshSyncStore } from './useAntigravitySshSyncStore';

test('both settings entries observe only committed SSH configuration', async (context) => {
  const original = { enabled: true, revision: '1', targets: [
    { id: 'server', identity: 'bound identity', label: 'SSH server' },
  ] };
  let persisted = original;
  let failSave = false;
  Object.defineProperty(globalThis, 'window', { configurable: true, value: globalThis });
  context.after(() => {
    clearMocks();
    Reflect.deleteProperty(globalThis, 'window');
  });
  mockIPC((command, args) => {
    if (command === 'get_antigravity_ssh_sync_config') return persisted;
    assert.equal(command, 'save_antigravity_ssh_sync_config');
    assert.ok(args && 'revision' in args && 'enabled' in args);
    assert.equal(args.revision, persisted.revision);
    if (failSave) throw new Error('Unable to save');
    assert.deepEqual(args, { revision: persisted.revision, enabled: args.enabled, targets: undefined });
    persisted = { ...persisted, enabled: Boolean(args.enabled), revision: persisted.revision + '1' };
    return persisted;
  });
  const quickSettings = useAntigravitySshSyncStore.getState();
  const globalSettings = useAntigravitySshSyncStore.getState();
  const observed: boolean[] = [];
  context.after(useAntigravitySshSyncStore.subscribe((state) => {
    if (state.config) observed.push(state.config.enabled);
  }));

  await quickSettings.load();
  assert.deepEqual(useAntigravitySshSyncStore.getState().config, original);
  failSave = true;
  await assert.rejects(quickSettings.save('1', false));
  assert.deepEqual(useAntigravitySshSyncStore.getState().config, original);
  assert.ok(observed.every(Boolean));

  failSave = false;
  await quickSettings.save('1', false);
  assert.deepEqual(useAntigravitySshSyncStore.getState().config?.targets, original.targets);
  assert.equal(useAntigravitySshSyncStore.getState().config?.enabled, false);
  await globalSettings.save('11', true);
  assert.equal(useAntigravitySshSyncStore.getState().config?.enabled, true);
});
