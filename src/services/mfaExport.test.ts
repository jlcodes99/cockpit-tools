import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';

test('2FA exports write only to the chosen file and propagate write errors', async () => {
  let path: string | null = null;
  const writes: unknown[] = [];
  const { exports } = loadHookModule(new URL('./mfaExport.ts', import.meta.url), {
    '@tauri-apps/plugin-dialog': { save: async () => path },
    '@tauri-apps/api/core': {
      isTauri: () => true,
      invoke: async (name: string, args: unknown) => {
        if (path === 'fail') throw new Error('write failed');
        writes.push([name, structuredClone(args)]);
      },
    },
  });
  const save: typeof import('./mfaExport').saveExportFile = exports.saveExportFile;
  await save('cancel', 'backup.json', 'json', 'application/json');
  assert.deepEqual(writes, []);
  for (const [extension, content] of [['json', JSON.stringify(Array(11).fill({accountName:'test'}))], ['svg', '<svg/>']]) {
    path = 'C:/Downloads/测试.' + extension;
    await save(content, 'test.' + extension, extension, 'text/plain');
    assert.deepEqual(writes.pop(), ['save_text_file', {path, content}]);
  }
  path = 'fail';
  await assert.rejects(save('[]', 'test.json', 'json', 'application/json'), /write failed/);
});
