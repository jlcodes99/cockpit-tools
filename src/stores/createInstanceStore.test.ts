import assert from 'node:assert/strict';
import test from 'node:test';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { deferred } from '../../tests/helpers/reactHookHarness';
import { initI18n } from '../i18n';
import { createPlatformInstanceService } from '../services/platform/createPlatformInstanceService';
import { createTraeInstanceService } from '../services/traeInstanceService';
import type { InstanceProfile } from '../types/instance';
import { createInstanceStore } from './createInstanceStore';

const profile: InstanceProfile = {
  id: 'one', name: 'Workspace', userDataDir: '/example', extraArgs: '', createdAt: 1,
  running: false, bindAccountId: 'old',
};

test('list timeouts keep the last snapshot and localize both direct and platform-specific reads', async t => {
  await initI18n();
  Object.defineProperty(globalThis, 'window', { configurable: true, value: globalThis });
  t.after(() => {
    clearMocks();
    Reflect.deleteProperty(globalThis, 'window');
  });
  let timeout = true;
  mockIPC((command, args) => {
    if (command === 'trae_list_instances') assert.deepEqual(args, { platformId: 'trae_cn' });
    else assert.equal(command, 'claude_list_instances');
    if (timeout) throw 'INSTANCE_LIST_TIMEOUT';
    return [profile];
  });
  const store = createInstanceStore(createTraeInstanceService('trae_cn'), 'trae_cn');
  store.setState({ instances: [profile] });
  assert.deepEqual(await store.getState().refreshInstances(), [profile]);
  assert.match(store.getState().error ?? '', /instance list took too long/i);
  await assert.rejects(createPlatformInstanceService('claude').listInstances(), /instance list took too long/i);
  timeout = false;
  await store.getState().fetchInstances();
  assert.equal(store.getState().error, null);
});

test('a slow initial instance read cannot replace a newer refresh in memory or on disk', async (t) => {
  let cache = '';
  Object.defineProperty(globalThis, 'localStorage', { configurable: true, value: {
    getItem: () => null, setItem: (_: string, value: string) => { cache = value; },
  } });
  t.after(() => { Reflect.deleteProperty(globalThis, 'localStorage'); });
  const old = deferred<InstanceProfile[]>();
  const current = { ...profile, running: true, lastPid: 77 };
  let reads = 0;
  const store = createInstanceStore({
    ...createPlatformInstanceService('kiro'),
    listInstances: () => ++reads === 1 ? old.promise : Promise.resolve([current]),
  }, 'instances');
  const first = store.getState().fetchInstances();
  assert.equal(store.getState().loading, true);
  await store.getState().refreshInstances();
  old.resolve([profile]);
  await first;
  assert.deepEqual(store.getState().instances, [current]);
  assert.deepEqual(JSON.parse(cache), [current]);
  assert.equal(store.getState().loading, false);
});

test('a deferred binding survives an older poll and its caller sees the saved account', async () => {
  const old = deferred<InstanceProfile[]>();
  const saved = { ...profile, bindAccountId: 'new' };
  const store = createInstanceStore({
    ...createPlatformInstanceService('codex'),
    listInstances: () => old.promise,
    updateInstance: async () => saved,
  }, 'instances');
  const sibling = { ...profile, id: 'two' };
  store.setState({ instances: [profile, sibling] });
  const poll = store.getState().refreshInstances();
  await store.getState().updateInstance({
    instanceId: profile.id, bindAccountId: saved.bindAccountId, deferBindAccountApplication: true,
  });
  old.resolve([profile, sibling]);
  assert.deepEqual(await poll, [saved, sibling]);
  assert.deepEqual(store.getState().instances, [saved, sibling]);
});

test('a late instance error cannot hide recovery, and a current failure keeps the last good list', async () => {
  const old = deferred<InstanceProfile[]>();
  let reads = 0;
  const store = createInstanceStore({
    ...createPlatformInstanceService('claude'),
    listInstances: async () => {
      if (++reads === 1) return old.promise;
      if (reads === 3) throw new Error('unavailable');
      return [profile];
    },
  }, 'instances');
  const poll = store.getState().refreshInstances();
  await store.getState().fetchInstances();
  old.reject(new Error('old failure'));
  await poll;
  assert.equal(store.getState().error, null);
  await store.getState().fetchInstances();
  assert.match(store.getState().error ?? '', /unavailable/);
  assert.deepEqual(store.getState().instances, [profile]);
  await store.getState().refreshInstances();
  assert.equal(store.getState().error, null);
});

test('an action requiring a current instance list gets the read error, while polling keeps the cache', async () => {
  const store = createInstanceStore({
    ...createPlatformInstanceService('codex'),
    listInstances: async () => { throw Error('list failed'); },
  }, 'instances');
  store.setState({ instances: [profile] });
  await assert.rejects(store.getState().refreshInstances({ throwOnError: true }), /list failed/);
  assert.deepEqual(await store.getState().refreshInstances(), [profile]);
  assert.match(store.getState().error ?? '', /list failed/);
});

test('an action racing a new instance read uses its result even when the old request fails first', async () => {
  const first = deferred<InstanceProfile[]>();
  const second = deferred<InstanceProfile[]>();
  let reads = 0;
  const store = createInstanceStore({
    ...createPlatformInstanceService('codex'),
    listInstances: () => ++reads === 1 ? first.promise : second.promise,
  }, 'instances');
  const action = store.getState().refreshInstances({ throwOnError: true });
  const poll = store.getState().fetchInstances();
  first.reject(Error('outdated'));
  await Promise.resolve();
  second.resolve([profile]);
  assert.deepEqual(await action, [profile]);
  await poll;
  assert.equal(store.getState().error, null);
});
