import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';

const work = 'agtools.workbuddy.accounts.custom_sort_active.v1';
const codex = 'agtools.codex.accounts.custom_sort_active.v1';
type Snapshot = { values: Record<string,string>; revisions: Record<string,number> };

function setup(first?: Snapshot) {
  const timers = new Set<() => void>();
  const writes: { key: string; expectedRevision: number; value: string; reply: ReturnType<typeof deferred<Snapshot>> }[] = [];
  const initial = { values: { [work]: '0', [codex]: '0' }, revisions: { [work]: 2, [codex]: 3 } };
  const harness = loadHookModule(new URL('./durableUiSettings.ts', import.meta.url), {
    '@tauri-apps/api/core': {
      invoke(command: string, args: Omit<typeof writes[number], 'reply'>) {
        if (command === 'load_ui_preferences') return Promise.resolve(initial);
        assert.equal(command, 'update_ui_preference');
        const reply = deferred<Snapshot>();
        writes.push({ ...args, reply });
        return reply.promise;
      },
    },
  }, {
    setTimeout(call: () => void) { timers.add(call); return call; },
    clearTimeout(call: () => void) { timers.delete(call); },
  });
  const api = harness.exports as typeof import('./durableUiSettings');
  api.applyDurableUiSnapshot(first ?? initial, true);
  return { api, writes, expire: () => [...timers].forEach(callback => callback()) };
}

test('an issued write cannot block another key, regress its revision or repeat on timeout', async () => {
  const { api, writes, expire } = setup();
  const hung = api.saveDurableUiSetting(work, '1', true);
  const other = api.saveDurableUiSetting(codex, '1', true);
  await settlePromises();
  assert.equal(writes.length, 2);
  writes[1].reply.resolve({ values: { [codex]: '1' }, revisions: { [codex]: 4 } });
  await other;
  expire();
  await assert.rejects(hung, /ui_preference_timeout.*workbuddy/);
  assert.equal(api.readDurableUiSetting(work), '0');
  const retry = api.saveDurableUiSetting(work, '1', true);
  assert.equal(writes.length, 2);
  writes[0].reply.resolve({ values: { [work]: '1', [codex]: '0' }, revisions: { [work]: 3, [codex]: 3 } });
  await retry;
  assert.equal(writes.length, 2);
  assert.equal(api.readDurableUiSetting(work), '1');
  assert.equal(api.readDurableUiSetting(codex), '1');
});

test('same key advances its own revision, and a queue timeout never submits a late overwrite', async () => {
  const { api, writes, expire } = setup();
  const first = api.saveDurableUiSetting(work, '1', true);
  const second = api.saveDurableUiSetting(work, '0', true);
  await settlePromises();
  assert.equal(writes.length, 1);
  writes[0].reply.resolve({ values: { [work]: '1' }, revisions: { [work]: 3 } });
  await first;
  await settlePromises();
  assert.equal(writes[1].expectedRevision, 3);
  const queued = api.saveDurableUiSetting(work, '1', true);
  expire();
  await assert.rejects(second, /ui_preference_timeout/);
  await assert.rejects(queued, /ui_preference_queue_timeout.*workbuddy/);
  writes[1].reply.resolve({ values: { [work]: '0' }, revisions: { [work]: 4 } });
  await settlePromises();
  assert.equal(writes.length, 2);
  assert.equal(api.readDurableUiSetting(work), '0');
});

test('a queued first edit cannot overwrite a newer value from a different window after conflict', async () => {
  const { api, writes } = setup({ values: {}, revisions: {} });
  const issued = api.saveDurableUiSetting(work, '1');
  const queued = api.saveDurableUiSetting(work, '0');
  assert.equal(writes[0].expectedRevision, 0);
  writes[0].reply.reject(new Error('ui_preference_revision_conflict'));
  await assert.rejects(issued, /conflict/);
  await settlePromises();
  assert.equal(writes[1].expectedRevision, 0);
  writes[1].reply.reject(new Error('ui_preference_revision_conflict'));
  await assert.rejects(queued, /conflict/);
  const retried = api.saveDurableUiSetting(work, '1');
  assert.equal(writes[2].expectedRevision, 2);
  writes[2].reply.resolve({values: {[work]: '1'}, revisions: {[work]: 3}});
  await retried;
  assert.equal(api.readDurableUiSetting(work), '1');
});

test('quick actions share a surface preference without leaking across platforms and views', async () => {
  const { api, writes } = setup();
  const card = 'agtools.quick_actions.v1.codex.api.card';
  const row = 'agtools.quick_actions.v1.codex.api.row';
  const other = 'agtools.quick_actions.v1.cursor.card';
  const value = JSON.stringify({ pinned: ['provider', 'cli'], hidden: ['tags'], autoFill: false });
  let notifications = 0;
  const unsubscribe = api.subscribeDurableUiSetting(card, () => notifications++);
  const saving = api.saveDurableUiSetting(card, value, true);
  await settlePromises();
  assert.ok(notifications > 0);
  assert.equal(api.readDurableUiSetting(card), value);
  assert.equal(api.readDurableUiSetting(row), null);
  assert.equal(api.readDurableUiSetting(other), null);
  assert.equal(writes.length, 1);
  assert.equal(writes[0].key, card);
  assert.equal(writes[0].value, value);
  const snapshot = { values: { [card]: value }, revisions: { [card]: 1 } };
  writes[0].reply.resolve(snapshot);
  await saving;
  assert.equal(setup(snapshot).api.readDurableUiSetting(card), value);
  const failed = api.saveDurableUiSetting(card, '{"pinned":[],"hidden":[],"autoFill":true}', true);
  await settlePromises();
  writes[1].reply.reject(new Error('read only'));
  await assert.rejects(failed, /read only/);
  assert.equal(api.readDurableUiSetting(card), value);
  unsubscribe();
});
