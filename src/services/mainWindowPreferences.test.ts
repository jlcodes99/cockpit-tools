import test from 'node:test';
import assert from 'node:assert/strict';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { readMainWindowPreferences } from './mainWindowPreferences';

test('window preferences share startup and event reads without caching a failure or crossing a write', async t => {
  Object.defineProperty(globalThis, 'window', { configurable: true, value: globalThis });
  t.after(() => {
    clearMocks();
    Reflect.deleteProperty(globalThis, 'window');
  });
  let reads = 0;
  let finish!: (config: { language: string }) => void;
  mockIPC(command => {
    assert.equal(command, 'get_general_config');
    reads++;
    if (reads === 1) return new Promise(resolve => { finish = resolve; });
    if (reads === 3) throw new Error('settings unavailable');
    return { language: 'de' };
  });
  const startup = readMainWindowPreferences();
  assert.equal(readMainWindowPreferences(), startup);
  const event = new Event('config-updated');
  const afterEdit = readMainWindowPreferences(event);
  assert.equal(readMainWindowPreferences(event), afterEdit);
  assert.equal((await afterEdit).language, 'de');
  finish({ language: 'en' });
  await startup;
  assert.equal(reads, 2);
  await assert.rejects(readMainWindowPreferences(), /unavailable/);
  assert.equal((await readMainWindowPreferences()).language, 'de');
  assert.equal(reads, 4);
});
