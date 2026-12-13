import assert from 'node:assert/strict';
import test from 'node:test';
import { createElement as el } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { createInstance } from 'i18next';
import { I18nextProvider } from 'react-i18next';
import { AccountAppearanceProvider } from './AccountAppearanceProvider';
import { AccountPageHeader } from './AccountPageHeader';
import { AccountCard } from './AccountAppearance';
import { AccountAppearanceSetting } from '../../pages/settings/AccountAppearanceSetting';
import {
  ACCOUNT_STYLE_KEY, applyDurableUiSnapshot, saveDurableUiSetting,
} from '../../utils/durableUiSettings';

test('the global account layout defaults on, persists both choices and rolls back a failed write', async (t) => {
  const i18n = createInstance();
  await i18n.init({ lng: 'en', resources: { en: { translation: {} } } });
  function render() {
    const html = renderToStaticMarkup(el(I18nextProvider, { i18n },
      el(AccountAppearanceProvider, { children: [
        el(AccountAppearanceSetting, { key: 'switch' }),
        el(AccountPageHeader, { key: 'header', version: 'v1', children: 'Tools' }),
        ...['ghcp-account-card', 'codex-account-card', 'account-card'].map(className =>
          el(AccountCard, { key: className, className, title: 'account' }, 'Balance')),
      ] }),
    ));
    assert.match(html, /v1.*Tools/);
    assert.equal(html.match(/title="account"[^>]*>Balance/g)?.length, 3);
    const checked = html.includes('checked=""');
    assert.equal(html.includes('class="account-page-header"'), checked);
    assert.equal(html.match(/data-account-card="modern"/g)?.length ?? 0, checked ? 3 : 0);
    return checked;
  }
  assert.equal(render(), true);
  applyDurableUiSnapshot({ values: {} }, true);
  let revision = 0;
  let fail = false;
  const previous = Object.getOwnPropertyDescriptor(globalThis, 'window');
  Object.defineProperty(globalThis, 'window', { configurable: true, value: {
    __TAURI_INTERNALS__: {
      invoke(command: string, { key, value, expectedRevision }: Record<string, string | number>) {
        assert.equal(command, 'update_ui_preference');
        assert.equal(key, ACCOUNT_STYLE_KEY);
        assert.equal(expectedRevision, revision);
        if (fail) throw new Error('save failed');
        return { values: { [key]: value }, revisions: { [key]: ++revision } };
      },
    },
  } });
  t.after(() => {
    if (previous) Object.defineProperty(globalThis, 'window', previous);
    else Reflect.deleteProperty(globalThis, 'window');
  });
  const saving = saveDurableUiSetting(ACCOUNT_STYLE_KEY, '0', true);
  assert.equal(render(), false);
  await saving;
  assert.equal(render(), false);
  fail = true;
  await assert.rejects(saveDurableUiSetting(ACCOUNT_STYLE_KEY, '1', true), /save failed/);
  assert.equal(render(), false);
  fail = false;
  await saveDurableUiSetting(ACCOUNT_STYLE_KEY, '1', true);
  assert.equal(render(), true);
  applyDurableUiSnapshot({ values: { [ACCOUNT_STYLE_KEY]: '0' }, revisions: { [ACCOUNT_STYLE_KEY]: 1 } });
  assert.equal(render(), true);
});
