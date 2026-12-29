import assert from 'node:assert/strict';
import test, { type TestContext } from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';

const limits = {
  maxResident: 8, maxConcurrent: 8, workbuddyMaxConcurrent: 0,
  antigravityMaxConcurrent: 0, workbuddyIdleMinutes: 15, antigravityIdleMinutes: 60,
};
const status = { limits, running: true, executing: 2, waiting: 1, resident: 5, releasable: 3, released: 0 };
const getStatus = 'get_codex_local_access_acp_status';
const update = 'update_codex_local_access_acp_limits';
const release = 'release_codex_local_access_acp_idle';
const key = 'codex.apiService.acpSessions.';

function nodes(value: any): any[] {
  if (Array.isArray(value)) return value.flatMap(nodes);
  return value?.props ? [value, ...nodes(value.props.children)] : [];
}

function setup(t: TestContext, invoke: (command: string, args?: any) => Promise<unknown>) {
  let poll: (() => void) | undefined;
  const ui = loadHookModule(new URL('./CodexAcpSessions.tsx', import.meta.url), {
    '@tauri-apps/api/core': { isTauri: () => true, invoke },
    'react-i18next': { useTranslation: () => ({ t: (name: string) => name }) },
    '../../hooks/useDialogControls': { useDialogControls: () => ({}) },
    '../../hooks/useModalScrollLock': { useModalScrollLock() {} },
    '../../utils/mainWindowContentVisibility': {
      subscribeVisibleInterval(callback: () => void) { poll = callback; return () => { poll = undefined; }; },
    },
  });
  t.after(ui.unmount);
  ui.render(() => ui.exports.CodexAcpSessionsDialog({ waitMs: 120000, onClose() {} }));
  const view = () => nodes(ui.flush());
  const button = (text: string) => view().find(el => el.type === 'button'
    && [el.props.children].flat().includes(text))?.props;
  const input = (name: string) => view().find(el => el.type === 'input' && el.props.name === name)?.props;
  const edit = (name: string, value: string) => input(name).onChange({ target: { value } });
  const save = () => view().find(el => el.type === 'form').props.onSubmit({ preventDefault() {} });
  const alert = () => view().find(el => el.props.role === 'alert')?.props.children;
  return { poll: () => poll?.(), input, edit, save, button, alert, unmount: ui.unmount };
}

test('visible polling and idle release retain edits; a late read cannot replace a save', async t => {
  const stale = deferred<typeof status>();
  const writes: unknown[] = [];
  let reads = 0;
  const ui = setup(t, async (command, args) => {
    if (command === getStatus) return ++reads === 3 ? stale.promise : status;
    if (command === release) return { ...status, released: 3, resident: 2, releasable: 0 };
    assert.equal(command, update);
    writes.push(args);
    return { ...status, limits: args.limits };
  });
  await settlePromises();
  ui.edit('maxResident', '12');
  ui.edit('maxConcurrent', '12');
  ui.edit('workbuddyMaxConcurrent', '10');
  ui.edit('antigravityIdleMinutes', '0');
  ui.poll();
  await settlePromises();
  assert.equal(ui.input('workbuddyMaxConcurrent').value, '10');
  ui.button(key + 'release').onClick();
  await settlePromises();
  assert.ok(ui.button(key + 'release').disabled);
  assert.equal(ui.input('antigravityIdleMinutes').value, '0');
  ui.poll();
  ui.save();
  await settlePromises();
  stale.resolve(status);
  await settlePromises();
  assert.equal(ui.input('maxResident').value, '12');
  assert.ok(ui.button('common.save').disabled);
  assert.deepEqual(JSON.parse(JSON.stringify(writes)), [{ limits: {
    ...limits, maxResident: 12, maxConcurrent: 12, workbuddyMaxConcurrent: 10, antigravityIdleMinutes: 0,
  } }]);
  ui.unmount();
  ui.poll();
  assert.equal(reads, 3);
});

test('invalid limits are blocked, a stopped service remains configurable, and save errors keep the draft', async t => {
  let writes = 0;
  const ui = setup(t, async command => {
    if (command === getStatus) return { ...status, running: false };
    assert.equal(command, update);
    writes++;
    throw Error('write failed');
  });
  await settlePromises();
  assert.equal(ui.button(key + 'release'), undefined);
  ui.edit('maxConcurrent', '9');
  assert.equal(ui.alert(), key + 'tooHigh');
  ui.save();
  ui.edit('maxConcurrent', '3');
  for (const bad of ['', '-1', '2.5', '61']) {
    ui.edit('workbuddyIdleMinutes', bad);
    assert.equal(ui.alert(), 'codex.apiService.largeUpload.invalid');
    ui.save();
  }
  assert.equal(writes, 0);
  ui.edit('workbuddyIdleMinutes', '0');
  ui.save();
  await settlePromises();
  assert.equal(writes, 1);
  assert.equal(ui.alert(), 'codex.apiService.largeUpload.saveFailed');
  assert.equal(ui.input('maxConcurrent').value, '3');
  assert.equal(ui.button('common.save').disabled, false);
});

test('failed reads do not invent settings and manual retry can recover', async t => {
  let reads = 0;
  const ui = setup(t, async command => {
    assert.equal(command, getStatus);
    if (++reads === 1) throw Error('read failed');
    return status;
  });
  await settlePromises();
  assert.equal(ui.alert(), key + 'loadFailed');
  assert.equal(ui.input('maxConcurrent'), undefined);
  assert.equal(ui.button(key + 'release'), undefined);
  ui.button('common.retry').onClick();
  await settlePromises();
  assert.equal(ui.input('maxConcurrent').value, '8');
  assert.equal(ui.alert(), undefined);
});
