import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';

const prefix = 'agtools.codex.account_browser.v1.';
const sharedPrefix = 'agtools.authorization_browser.v1.';
const work = { id: 'chrome', name: 'Google Chrome' };

test('remembers the browser for the account returned by OAuth and keeps other accounts independent', async (t) => {
  const choices = new Map([[prefix + 'existing', JSON.stringify(work)]]);
  let accountId: string | null = 'existing';
  const h = loadHookModule(new URL('./useAuthorizationBrowserPreference.ts', import.meta.url), {
    './useDurableUiSetting': { useDurableUiSetting: (key: string) => choices.get(key) ?? null },
    '../utils/durableUiSettings': {
      CODEX_ACCOUNT_BROWSER_PREFIX: prefix,
      async saveDurableUiSetting(key: string, value: string) { choices.set(key, value); },
    },
  });
  t.after(h.unmount);
  h.render(() => h.exports.useAuthorizationBrowserPreference(true, accountId, () => assert.fail('unexpected save error')));
  assert.equal(h.flush().browser.id, 'chrome');
  assert.equal(h.flush().remember, true);
  accountId = 'another';
  assert.equal(h.flush().browser, null);
  h.flush().select(work);
  assert.equal(choices.has(prefix + 'another'), false);
  h.flush().setRemember(true);
  await settlePromises();
  assert.deepEqual(JSON.parse(choices.get(prefix + 'another')!), work);

  accountId = null;
  assert.equal(h.flush().browser, null);
  h.flush().select(work);
  h.flush().setRemember(true);
  assert.equal(choices.size, 2);
  h.flush().rememberNewAccount('saved-by-oauth');
  await settlePromises();
  assert.deepEqual(JSON.parse(choices.get(prefix + 'saved-by-oauth')!), work);
  assert.equal(choices.size, 3);
});

test('keeps remembered browsers isolated across platforms and known accounts', async (t) => {
  const choices = new Map<string, string>();
  let platform = 'qoder';
  let accountId: string | null = null;
  const h = loadHookModule(new URL('./useAuthorizationBrowserPreference.ts', import.meta.url), {
    './useDurableUiSetting': { useDurableUiSetting: (key: string) => choices.get(key) ?? null },
    '../utils/durableUiSettings': {
      AUTHORIZATION_BROWSER_PREFIX: sharedPrefix,
      CODEX_ACCOUNT_BROWSER_PREFIX: prefix,
      async saveDurableUiSetting(key: string, value: string) { choices.set(key, value); },
    },
  });
  t.after(h.unmount);
  h.render(() => h.exports.useAuthorizationBrowserPreference(true, accountId, () => assert.fail('unexpected save error'), platform));
  h.flush().select(work);
  h.flush().setRemember(true);
  await settlePromises();
  assert.deepEqual(JSON.parse(choices.get(sharedPrefix + 'qoder')!), work);

  platform = 'qoder_cn';
  assert.equal(h.flush().browser, null);
  accountId = 'existing';
  assert.equal(h.flush().browser, null);
  h.flush().select(work);
  h.flush().setRemember(true);
  await settlePromises();
  assert.deepEqual(JSON.parse(choices.get(sharedPrefix + 'qoder_cn.account.existing')!), work);
  accountId = 'other';
  assert.equal(h.flush().browser, null);
  platform = 'qoder';
  accountId = null;
  assert.equal(h.flush().browser.id, work.id);
});
