import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';
import type { useExportJsonModal } from './useExportJsonModal';

function renderExport() {
  const requests = new Map<string, ReturnType<typeof deferred<string>>>();
  const saveDialogs: Array<{ defaultPath: string; result: ReturnType<typeof deferred<string | null>> }> = [];
  let deferSaveDialog = false;
  const writes: { path: string; content: string }[] = [];
  const errors: unknown[] = [];
  const harness = loadHookModule(new URL('./useExportJsonModal.ts', import.meta.url), {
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
    exportJsonByIds: ([id]) => {
      const request = deferred<string>();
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
