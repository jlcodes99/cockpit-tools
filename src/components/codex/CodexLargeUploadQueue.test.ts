import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';

const settings = { enabled: false, thresholdMib: 64, maxParallel: 2, waitSeconds: 120, recoverySeconds: 45 };

function elements(value: any): any[] {
  if (Array.isArray(value)) return value.flatMap(elements);
  return value?.props ? [value, ...elements(value.props.children)] : [];
}

function panel(invoke: (name: string, args?: any) => Promise<unknown>) {
  const h = loadHookModule(new URL('./CodexLargeUploadQueue.tsx', import.meta.url), {
    '@tauri-apps/api/core': { isTauri: () => true, invoke },
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../../utils/mainWindowContentVisibility': {
      isMainWindowContentVisible: () => true,
      subscribeMainWindowContentVisibility: () => () => {},
    },
  }, { window: { setTimeout: () => 1, clearTimeout: () => {} } });
  h.render(() => {
    const view = h.exports.CodexLargeUploadQueue({ active: true });
    view.props.ref.current = {};
    return view;
  });
  const find = (type: string, text?: string) => elements(h.flush())
    .find(node => node.type === type && (!text || node.props.children === text))?.props;
  return { find, unmount: h.unmount };
}

test('unreadable queue configuration can be read again without saving defaults', async () => {
  let calls = 0;
  const ui = panel(async name => {
    assert.equal(name, 'codex_large_upload_status');
    if (++calls === 1) throw new Error('invalid JSON');
    return { settings };
  });
  await settlePromises();
  assert.equal(ui.find('form'), undefined);
  ui.find('button', 'common.retry').onClick();
  ui.find('form');
  await settlePromises();
  assert.equal(ui.find('input').checked, false);
  assert.equal(ui.find('button', 'common.save').disabled, true);
  assert.equal(calls, 2);
  ui.unmount();
});

test('saved opt-in stays enabled until the user resets and saves the disabled default', async () => {
  const writes: unknown[] = [];
  const ui = panel(async (name, args) => {
    if (name === 'codex_large_upload_status') return { settings: { ...settings, enabled: true } };
    assert.equal(name, 'codex_large_upload_update');
    writes.push(args.settings);
    return { settings: args.settings };
  });
  await settlePromises();
  assert.equal(ui.find('input').checked, true);
  ui.find('button', 'codex.apiService.timeouts.resetDefaults').onClick();
  assert.equal(ui.find('input').checked, false);
  assert.equal(writes.length, 0);
  await ui.find('form').onSubmit({ preventDefault() {} });
  assert.deepEqual(JSON.parse(JSON.stringify(writes)), [
    { enabled: false, thresholdMib: 20, maxParallel: 3, waitSeconds: 300, recoverySeconds: 60 },
  ]);
  ui.unmount();
});

test('reset after a read failure is a draft and a timed out save keeps edits', async () => {
  const writes: unknown[] = [];
  const ui = panel(async (name, args) => {
    if (name === 'codex_large_upload_status') throw new Error('invalid JSON');
    assert.equal(name, 'codex_large_upload_update');
    writes.push(args.settings);
    throw 'large_upload_settings_timeout';
  });
  await settlePromises();
  ui.find('button', 'codex.apiService.timeouts.resetDefaults').onClick();
  assert.equal(ui.find('input').checked, false);
  assert.equal(writes.length, 0);
  ui.find('input').onChange({ target: { checked: true } });
  assert.equal(ui.find('button', 'common.save').disabled, false);
  await ui.find('form').onSubmit({ preventDefault() {} });
  assert.deepEqual(JSON.parse(JSON.stringify(writes)), [
    { enabled: true, thresholdMib: 20, maxParallel: 3, waitSeconds: 300, recoverySeconds: 60 },
  ]);
  assert.ok(ui.find('span', 'common.configSaveTimeout'));
  assert.equal(ui.find('input').checked, true);
  ui.unmount();
});
