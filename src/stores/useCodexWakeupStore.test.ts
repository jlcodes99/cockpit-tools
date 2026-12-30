import assert from 'node:assert/strict';
import test from 'node:test';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { deferred } from '../../tests/helpers/reactHookHarness';
import { useCodexWakeupStore as store } from './useCodexWakeupStore';

const runtime = (checkedAt: number) => ({ available: true, checkedAt });
const state = (tag: string) => ({ enabled: true, modelPresetMigrations: [tag] });
const current = () => store.getState().state.model_preset_migrations[0];

test.beforeEach(() => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: {} });
  store.setState(store.getInitialState(), true);
});
test.afterEach(() => {
  clearMocks();
  Reflect.deleteProperty(globalThis, 'window');
});

test('a snapshot requested during a save cannot restore the old tasks after success', async () => {
  const save = deferred<unknown>();
  const load = deferred<unknown>();
  mockIPC(command => command === 'codex_wakeup_get_overview' ? load.promise : save.promise);
  const updating = store.getState().saveState(true, [], []);
  const reading = store.getState().loadAll();
  save.resolve(state('saved'));
  await updating;
  load.resolve({ state: state('old'), runtime: runtime(7) });
  await reading;
  assert.equal(current(), 'saved');
  assert.equal(store.getState().runtime?.checked_at, 7);
});

test('a failed save does not suppress the first successful overview', async () => {
  const load = deferred<unknown>();
  mockIPC(command => {
    if (command === 'codex_wakeup_get_overview') return load.promise;
    throw new Error('save failed');
  });
  const reading = store.getState().loadAll();
  await assert.rejects(store.getState().saveState(true, [], []), /save failed/);
  load.resolve({ state: state('existing'), runtime: runtime(1) });
  await reading;
  assert.equal(current(), 'existing');
  assert.match(store.getState().error ?? '', /save failed/);
});

test('overlapping saves keep the last successful data and the pending indicator', async () => {
  const first = deferred<unknown>();
  const second = deferred<unknown>();
  let calls = 0;
  mockIPC(() => ++calls === 1 ? first.promise : second.promise);
  const one = store.getState().saveState(true, [], []);
  const two = store.getState().cancelStaggerRound('one');
  first.resolve(state('first'));
  await one;
  const busy = store.getState().saving;
  second.reject(new Error('no cancellation'));
  await assert.rejects(two, /no cancellation/);
  assert.equal(current(), 'first');
  assert.equal(busy, true);
  assert.equal(store.getState().saving, false);
});

test('a late reply cannot overwrite a newer successful save or runtime refresh', async () => {
  const first = deferred<unknown>();
  const load = deferred<unknown>();
  mockIPC(command => {
    if (command === 'codex_wakeup_get_overview') return load.promise;
    if (command === 'codex_wakeup_save_state') return first.promise;
    if (command === 'codex_wakeup_get_cli_status') return runtime(2);
    if (command === 'codex_wakeup_cancel_stagger_round') return state('cancelled');
    assert.fail(command);
  });
  const reading = store.getState().loadAll();
  const one = store.getState().saveState(true, [], []);
  await store.getState().cancelStaggerRound('one');
  await store.getState().refreshRuntime();
  first.resolve(state('stale'));
  load.resolve({ state: state('old'), runtime: runtime(1) });
  await Promise.all([one, reading]);
  assert.equal(current(), 'cancelled');
  assert.equal(store.getState().runtime?.checked_at, 2);
});

test('a task finishing after a new refresh only updates the untouched channel', async () => {
  const running = deferred<unknown>();
  let cliVersion = 12;
  mockIPC(command => {
    if (command === 'codex_wakeup_run_task') return running.promise;
    if (command === 'codex_wakeup_get_state') return state('executed');
    if (command === 'codex_wakeup_get_cli_status') return runtime(cliVersion);
    assert.fail(command);
  });
  const run = store.getState().runTask('task', 'run');
  await store.getState().refreshRuntime();
  cliVersion = 8;
  running.resolve({ runId: 'run', runtime: runtime(8) });
  await run;
  assert.equal(current(), 'executed');
  assert.equal(store.getState().runtime?.checked_at, 12);
  assert.equal(store.getState().runningTaskId, null);
});

test('an older runtime failure cannot mark the newer successful status as failed', async () => {
  const first = deferred<unknown>();
  let calls = 0;
  mockIPC(() => ++calls === 1 ? first.promise : runtime(8));
  const old = store.getState().refreshRuntime();
  await store.getState().refreshRuntime();
  first.reject(new Error('stale runtime'));
  await assert.rejects(old, /stale runtime/);
  assert.equal(store.getState().runtime?.checked_at, 8);
  assert.equal(store.getState().error, null);
});
