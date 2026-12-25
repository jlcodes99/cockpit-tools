import assert from 'node:assert/strict';
import test from 'node:test';
import { getCodexAccountAlias, normalizeCodexAlias, saveCodexAccountAlias } from './codexAccountAlias.ts';
const key = 'cockpit.codex.account-aliases.v1';
const a = { id: 'a', tags: ['other', '\u8ba2\u96051'] };
const b = { id: 'b', tags: ['\u5b98\u65b9\u8ba2\u96053'] };
const read = (value: string | null) => ({ getItem: () => value });
test('only subscription tags initialize names', () => {
  assert.equal(getCodexAccountAlias(a, read(null)), a.tags[1]);
  assert.equal(getCodexAccountAlias(b, read(null)), b.tags[0]);
  assert.equal(getCodexAccountAlias({ id: 'c', tags:['other'] }, read(null)), '');
});
test('custom alias, explicit reset and isolation', () => {
  const prefs = read(JSON.stringify({ a: ' Custom ', b: '' }));
  assert.equal(getCodexAccountAlias(a, prefs), 'Custom');
  assert.equal(getCodexAccountAlias(b, prefs), '');
  assert.equal(getCodexAccountAlias({ id: 'c', tags: [] }, prefs), '');
});
test('invalid data and unavailable storage fall back cleanly', () => {
  for (const value of ['not JSON', '{"a":null}', '[]', '{}'])
    assert.equal(getCodexAccountAlias(a, read(value)), a.tags[1]);
  assert.equal(getCodexAccountAlias(a, { getItem() { throw Error('denied'); } }), a.tags[1]);
  assert.equal(Array.from(normalizeCodexAlias('🐉'.repeat(50))).length, 48);
});
test('saving only affects the alias store and not other accounts', { concurrency: false }, () => {
  const storage = new Map<string, string>([[key, '{"b":"Keep"}']]);
  Object.defineProperty(globalThis, 'localStorage', { configurable: true, value: {
    getItem: (id: string) => storage.get(id) ?? null, setItem: (id: string, val: string) => storage.set(id, val)
  }});
  Object.defineProperty(globalThis, 'window', { configurable: true, value: new EventTarget() });
  saveCodexAccountAlias('a', ' New ');
  assert.deepEqual(JSON.parse(storage.get(key)!), { b: 'Keep', a: 'New' });
  saveCodexAccountAlias('a', '  ');
  assert.equal(getCodexAccountAlias(a), '');
});

test('a large alias table is read once per version and invalidated across windows', { concurrency: false }, () => {
  let raw: string | null = JSON.stringify(Object.fromEntries(Array.from({ length: 1000 }, (_, id) => [id, String(id)])));
  let reads = 0;
  const preferences = { getItem: () => { reads++; return raw; } };
  const browser = new EventTarget();
  Object.defineProperty(globalThis, 'window', { configurable: true, value: browser });
  Object.defineProperty(globalThis, 'localStorage', { configurable: true, value: preferences });
  for (let page = 0; page < 4; page++) {
    for (let i = 0; i < 1000; i++) assert.equal(getCodexAccountAlias({id: String(i)}), String(i));
  }
  assert.equal(reads, 1);
  const notify = (eventKey: string | null) => browser.dispatchEvent(Object.assign(new Event('storage'), { key: eventKey }));
  raw = '{"a":"Changed"}';
  notify(key);
  assert.equal(getCodexAccountAlias(a), 'Changed');
  raw = 'not JSON';
  notify(key);
  assert.equal(getCodexAccountAlias(a), a.tags[1]);
  assert.equal(getCodexAccountAlias(b), b.tags[0]);
  assert.equal(reads, 3);
  raw = null;
  notify(null);
  assert.equal(getCodexAccountAlias(a), a.tags[1]);
  assert.equal(reads, 4);
});
