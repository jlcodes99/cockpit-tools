import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';
import type { useExportJsonModal } from './useExportJsonModal';
import { antigravityExportJson, mergeAccountExport, type AccountExport } from '../services/accountExport';

function renderExport(formatJson?: (raw: string) => string) {
  const requests = new Map<string, ReturnType<typeof deferred<string | AccountExport>>>();
  const saveDialogs: Array<{ defaultPath: string; result: ReturnType<typeof deferred<string | null>> }> = [];
  let deferSaveDialog = false;
  const writes: { path: string; content: string }[] = [];
  const errors: unknown[] = [];
  const harness = loadHookModule(new URL('./useExportJsonModal.ts', import.meta.url), {
    '../services/accountExport': { mergeAccountExport },
    '@tauri-apps/plugin-dialog': {
      save: async ({ defaultPath }: { defaultPath: string }) => {
        if (!deferSaveDialog) return `C:/Downloads/${defaultPath}`;
        const result = deferred<string | null>();
        saveDialogs.push({ defaultPath, result });
        return result.promise;
      },
    },
    '@tauri-apps/plugin-opener': { openPath: async () => {} },
    '@tauri-apps/api/core': {
      invoke: async (command: string, args: { path: string; content: string }) => {
        if (command === 'get_downloads_dir') return 'C:/Downloads';
        if (command === 'save_text_file') writes.push(args);
      },
    },
    '../utils/windowsOperationDialog': { presentWindowsOperationError: () => false },
  }, { navigator: { userAgent: 'Windows' } });
  const render: typeof useExportJsonModal = harness.exports.useExportJsonModal;
  const state = () => harness.flush() as ReturnType<typeof useExportJsonModal>;
  harness.render(() => render({
    exportFilePrefix: 'accounts',
    formatJson,
    exportJsonByIds: ([id]) => {
      const request = deferred<string | AccountExport>();
      requests.set(id, request);
      return request.promise;
    },
    onError: error => errors.push(error),
  }));
  return {
    state, requests, writes, errors, saveDialogs,
    setDeferSaveDialog(value: boolean) { deferSaveDialog = value; },
    start(id: string) {
      return state().startExport([id], id);
    },
  };
}

test('a late export does not replace the latest preview or saved file name', async () => {
  const { state, start, requests, writes } = renderExport();
  const first = start('first');
  await settlePromises();
  const second = start('second');
  requests.get('second')!.resolve('["second"]');
  await second;
  await state().saveJson();

  requests.get('first')!.resolve('["first"]');
  await first;
  assert.equal(state().showModal, true);
  assert.equal(state().jsonContent, '["second"]');
  assert.match(state().savedPath!, /^C:\/Downloads\/second_/);
  assert.equal(writes.length, 1);
  assert.match(writes[0].path, /^C:\/Downloads\/second_/);
  assert.equal(writes[0].content, '["second"]');
});

test('an obsolete error leaves the latest export preparing and reports only its own error', async () => {
  const { state, start, requests, errors } = renderExport();
  const first = start('first');
  await settlePromises();
  const latest = start('latest');
  requests.get('first')!.reject(new Error('first failed'));
  await first;
  assert.equal(state().preparing, true);
  assert.equal(state().showModal, false);
  assert.deepEqual(errors, []);

  const problem = new Error('latest failed');
  requests.get('latest')!.reject(problem);
  await latest;
  assert.equal(state().preparing, false);
  assert.deepEqual(errors, [problem]);
});

test('closing the export dialog discards pending preparation', async () => {
  const { state, start, requests } = renderExport();
  const first = start('first');
  await settlePromises();
  requests.get('first')!.resolve('["first"]');
  await first;
  const next = start('next');
  assert.equal(state().preparing, true);
  state().closeModal();
  requests.get('next')!.resolve('["next"]');
  await next;
  assert.equal(state().preparing, false);
  assert.equal(state().showModal, false);
  assert.equal(state().jsonContent, '["first"]');
});

test('a slow file save from a closed export cannot overwrite a newer export dialog', async () => {
  const { state, start, requests, saveDialogs, setDeferSaveDialog } = renderExport();
  setDeferSaveDialog(true);
  const first = start('first');
  await settlePromises();
  requests.get('first')!.resolve('["first"]');
  await first;

  const firstSave = state().saveJson();
  await settlePromises();
  assert.equal(state().saving, true);
  assert.equal(saveDialogs.length, 1);

  state().closeModal();
  assert.equal(state().saving, false);

  const second = start('second');
  await settlePromises();
  requests.get('second')!.resolve('["second"]');
  await second;

  saveDialogs[0].result.resolve(`C:/Downloads/${saveDialogs[0].defaultPath}`);
  await firstSave;
  assert.equal(state().showModal, true);
  assert.equal(state().jsonContent, '["second"]');
  assert.equal(state().savedPath, null);
  assert.equal(state().saving, false);
});

test('a failed partial export remains open and only unreadable ids are retried', async () => {
  const ui = renderExport();
  const start = ui.state().startExport(['a','b']);
  await settlePromises();
  ui.requests.get('a')!.resolve({
    json: '[{"id":"a"}]', requestedIds: ['a','b'], exported: 1, failedIds: ['b'], excludedIds: [],
  });
  await start;
  const retry = ui.state().batch!.retry();
  ui.requests.get('b')!.reject(new Error('offline'));
  await retry;
  assert.equal(ui.state().batch?.retryFailed, true);
  assert.equal(ui.state().jsonContent, '[{"id":"a"}]');
  assert.equal(ui.state().showModal, true);
  const success = ui.state().batch!.retry();
  ui.requests.get('b')!.resolve({
    json: '[{"id":"b"}]', requestedIds: ['b'], exported: 1, failedIds: [], excludedIds: [],
  });
  await success;
  assert.equal(ui.state().batch?.exported, 2);
  assert.deepEqual(JSON.parse(ui.state().jsonContent), [{ id: 'a' }, { id: 'b' }]);
});

test('Antigravity retry preserves anonymous records, note choice and the original simple format', async () => {
  for (const include of [false, true]) {
    const ui = renderExport(raw => antigravityExportJson(raw, include));
    const started = ui.state().startExport(['a', 'b']);
    await settlePromises();
    const record = (id: string) => ({
      email: id + '@test.invalid', notes: 'public', refresh_token: 'login',
      account_password: 'fixture', two_factor_secret: 'fixture', phone_number: 'fixture', mail_url: 'fixture',
    });
    ui.requests.get('a')!.resolve({
      requestedIds: ['a','b'], failedIds: ['b'], excludedIds: [], exported: 1, exportedIds: ['a'],
      json: JSON.stringify([record('a')]),
    });
    await started;
    const retried = ui.state().batch!.retry();
    await settlePromises();
    ui.requests.get('b')!.resolve({
      requestedIds: ['b'], failedIds: [], excludedIds: [], exported: 1, exportedIds: ['b'],
      json: JSON.stringify([record('b')]),
    });
    await retried;
    await ui.state().saveJson();
    const saved = JSON.parse(ui.writes[0].content);
    assert.deepEqual(saved, ['a', 'b'].map(id => include ? record(id) : {
      email: id + '@test.invalid', notes: 'public', refresh_token: 'login',
    }));
    ui.state().closeModal();
    assert.equal(ui.state().jsonContent, '');
  }
});
