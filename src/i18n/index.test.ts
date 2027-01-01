import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred } from '../../tests/helpers/reactHookHarness';
import { changeLanguage, getCurrentLanguage, localizedVersionJump, syncLanguage } from './index';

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

test('upgrade notification uses the saved language before a slow OS settings read and honors newer edits', async t => {
  const original = Object.getOwnPropertyDescriptor(globalThis, 'window');
  const events: string[] = [];
  const window = new EventTarget();
  window.addEventListener('general-language-updated', event => events.push((event as CustomEvent).detail.language));
  Object.defineProperty(globalThis, 'window', { configurable: true, value: window });
  t.after(() => {
    if (original) Object.defineProperty(globalThis, 'window', original);
    else Reflect.deleteProperty(globalThis, 'window');
  });
  await changeLanguage('zh-cn');
  const delayed = deferred<string>();
  const startup = syncLanguage(delayed.promise);
  const jump = { previous_version: '1.6.8', current_version: '1.6.9', language: 'en-US' };
  assert.equal(await localizedVersionJump(Promise.resolve(jump)), jump);
  assert.equal(getCurrentLanguage(), 'en');
  assert.deepEqual(events, ['en']);
  delayed.resolve('zh-cn');
  assert.equal(await startup, undefined);
  const late = deferred<typeof jump>();
  const opening = localizedVersionJump(late.promise);
  await changeLanguage('zh-cn');
  late.resolve(jump);
  await opening;
  assert.equal(getCurrentLanguage(), 'zh-cn');
  const pending = syncLanguage(Promise.resolve('en'));
  await localizedVersionJump(Promise.resolve(null));
  assert.equal(await pending, 'en');
  assert.deepEqual(events, ['en']);
});
