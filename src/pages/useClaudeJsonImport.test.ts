import assert from 'node:assert/strict';
import test from 'node:test';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { deferred, loadHookModule } from '../../tests/helpers/reactHookHarness';
import * as claudeService from '../services/claudeService';
import type { useClaudeJsonImport } from './useClaudeJsonImport';

function renderImport() {
  const hook = loadHookModule(new URL('./useClaudeJsonImport.ts', import.meta.url), {
    '../services/claudeService': claudeService,
    'react-i18next': {
      useTranslation: () => ({
        t: (key: string, values?: Record<string, string | number>) =>
          [key, ...Object.values(values ?? {})].join(' '),
      }),
    },
  });
  const state = { closes: 0, reloads: 0, error: '', message: '' };
  const useImport: typeof useClaudeJsonImport = hook.exports.useClaudeJsonImport;
  const form: ReturnType<typeof useImport> = hook.render(() => useImport(
    async () => { state.reloads++; },
    (error) => { state.error = error ?? ''; },
    (message) => { state.message = message?.text ?? ''; },
  ));
  return {
    state,
    submit: (input: string | Pick<File, 'text'>) => form.importJsonContent(input, () => { state.closes++; }),
    detach: form.detachImport,
    busy: () => hook.flush().importing,
  };
}

test('Claude paste renders successes and failed row numbers in the same dialog, then allows retry', async (t) => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: new EventTarget() });
  t.after(() => { clearMocks(); Reflect.deleteProperty(globalThis, 'window'); });
  const saved = [{ id: 'first' }, { id: 'last' }];
  const failed = [{ index: 1, error: 'invalid key' }];
  let result = { imported: saved, failed };
  mockIPC(command => {
    assert.equal(command, 'import_claude_from_json');
    return result;
  });
  const { state, submit, busy } = renderImport();
  await submit('[{}, {}, {}]');
  assert.equal(state.closes, 0);
  assert.equal(state.reloads, 1);
  assert.match(state.error, /importSuccessMsg 2/);
  assert.match(state.error, /itemFailed 2 invalid key/);
  assert.equal(state.message, '');
  assert.deepEqual(await claudeService.importClaudeFromJson('[]'), saved);

  result = { imported: [], failed };
  await submit('{}');
  assert.equal(state.reloads, 1);
  assert.doesNotMatch(state.error, /importSuccessMsg/);
  await assert.rejects(claudeService.importClaudeFromJson('{}'), /invalid key/);
  result = { imported: [], failed: [] };
  await submit('[]');
  assert.match(state.error, /noAccountsFound/);
  result = { imported: saved, failed: [] };
  await submit('[{}, {}]');
  assert.equal(state.error, '');
  assert.equal(state.closes, 1);
  assert.equal(state.reloads, 2);
  assert.equal(busy(), false);
});

test('Claude file read errors stay in the form and duplicate actions do not replay a pending import', async (t) => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: new EventTarget() });
  t.after(() => { clearMocks(); Reflect.deleteProperty(globalThis, 'window'); });
  const read = deferred<string>();
  const { state, submit, busy, detach } = renderImport();
  const queries: string[] = [];
  mockIPC((_command, args) => {
    queries.push((args as { jsonContent: string }).jsonContent);
    return { imported: [{ id: 'saved' }], failed: [] };
  });
  await submit({ text: async () => { throw new Error('file unavailable'); } });
  assert.equal(state.error, 'file unavailable');
  assert.equal(busy(), false);
  const pending = submit({ text: () => read.promise });
  assert.equal(busy(), true);
  await submit('{}');
  assert.deepEqual(queries, []);
  detach();
  read.resolve('[{}]');
  await pending;
  assert.deepEqual(queries, ['[{}]']);
  assert.equal(state.closes, 0);
  assert.equal(state.reloads, 1);
  assert.equal(busy(), false);
});
