import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule } from '../../tests/helpers/reactHookHarness';
import type { useFloatingCardClose } from './useFloatingCardClose';

function card(primary = true, prompt = true) {
  const calls: string[] = [];
  const reports: (string | null)[] = [];
  const saves: ReturnType<typeof deferred<void>>[] = [];
  const hides: ReturnType<typeof deferred<void>>[] = [];
  const track = (name: string, queue: typeof saves) => {
    calls.push(name);
    const action = deferred<void>();
    queue.push(action);
    return action.promise;
  };
  const hook = loadHookModule(new URL('./useFloatingCardClose.ts', import.meta.url), {
    'react-i18next': { useTranslation: () => ({
      t: (key: string, data: { error: string }) => [key, data.error].join(' '),
    }) },
    '../services/floatingCardService': {
      hideCurrentFloatingCardWindow: () => track('instance', hides),
      hideFloatingCardWindow: () => track('primary', hides),
      setFloatingCardConfirmOnClose: (next: boolean) => track('save ' + next, saves),
    },
  });
  const useClose: typeof useFloatingCardClose = hook.exports.useFloatingCardClose;
  const view = () => useClose(primary, prompt, value => { prompt = value; }, value => { reports.push(value); });
  hook.render(view);
  return { calls, reports, saves, hides, state: () => hook.render(view) as ReturnType<typeof view> };
}

test('closing the main card is single flight and keeps errors in the dialog through retry', async () => {
  const { state, calls, reports, saves, hides } = card();
  state().request();
  state().changeSkip(true);
  const initial = state().confirm();
  await state().confirm();
  assert.equal(state().busy, true);
  saves[0].reject('read only');
  await initial;
  assert.equal(state().open, true);
  assert.match(state().error ?? '', /saveCloseFailed read only/);
  assert.deepEqual(calls, ['save false']);
  const retry = state().confirm();
  assert.equal(state().error, null);
  saves[1].resolve();
  await new Promise<void>(resolve => setImmediate(resolve));
  hides[0].reject('not available');
  await retry;
  assert.equal(state().showPreference, false);
  assert.match(state().error ?? '', /closeFailed not available/);
  assert.deepEqual(reports, [null]);
  const confirm = state().confirm();
  hides[1].resolve();
  await confirm;
  assert.deepEqual(calls, ['save false', 'save false', 'primary', 'primary']);
  assert.equal(state().open, false);
});

test('a dismissed confirmation cannot hide a reopened card after a slow preference write', async () => {
  const { state, saves, calls } = card();
  state().request();
  state().changeSkip(true);
  const pending = state().confirm();
  state().dismiss();
  state().request();
  saves[0].resolve();
  await pending;
  assert.equal(state().open, true);
  assert.deepEqual(calls, ['save false']);
});

test('instance cards keep the primary preference untouched and no-prompt errors stay visible', async () => {
  for (const prompt of [false, true]) {
    const { state, calls, hides, reports } = card(false, prompt);
    assert.equal(state().showPreference, false);
    const request = state().request();
    const close = prompt ? state().confirm() : request;
    hides[0].reject(Error('cannot hide'));
    await close;
    assert.deepEqual(calls, ['instance']);
    assert.match((prompt ? state().error : reports[reports.length - 1]) ?? '', /cannot hide/);
  }
});
