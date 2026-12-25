import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred } from '../../tests/helpers/reactHookHarness';
import { changeLanguage, getCurrentLanguage, syncLanguage } from './index';

test('a delayed startup read cannot overwrite a later language selection', async t => {
  const storage = new Map<string, string>();
  const original = Object.getOwnPropertyDescriptor(globalThis, 'localStorage');
  t.after(() => {
    if (original) Object.defineProperty(globalThis, 'localStorage', original);
    else Reflect.deleteProperty(globalThis, 'localStorage');
  });
  Object.defineProperty(globalThis, 'localStorage', { configurable: true, value: {
    getItem: (key: string) => storage.get(key) ?? null,
    setItem: (key: string, value: string) => storage.set(key, value),
  } });
  const loaded = deferred<string>();
  const pending = syncLanguage(loaded.promise);
  await changeLanguage('en-US');
  loaded.resolve('zh-cn');
  assert.equal(await pending, undefined);
  assert.equal(getCurrentLanguage(), 'en');
  assert.equal(storage.get('app-language'), 'en');
  assert.equal(await syncLanguage(' '), undefined);
  assert.equal(await syncLanguage('zh-CN'), 'zh-cn');
  assert.equal(storage.get('app-language'), 'zh-cn');
});
