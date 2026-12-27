import assert from 'node:assert/strict';
import test from 'node:test';
import { createElement as el } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { createInstance } from 'i18next';
import { I18nextProvider } from 'react-i18next';
import { AccountPageHeader } from './AccountPageHeader';
import { AccountCard, AccountCardMeta } from './AccountAppearance';

test('all account grids use the same shell and keep the card props on the grid child', async () => {
  const i18n = createInstance();
  await i18n.init({ lng: 'en', resources: { en: { translation: {} } } });
  const cards = ['ghcp-account-card', 'codex-account-card', 'account-card'];
  const html = renderToStaticMarkup(el(I18nextProvider, { i18n },
    el(AccountPageHeader, { children: 'Tools' }),
    ...cards.map(className => el(AccountCard, { key: className, className, title: 'account' }, 'Balance')),
  ));
  assert.match(html, /workspace-platform-header/);
  assert.equal(html.match(/title="account"[^>]*>Balance/g)?.length, 3);
  assert.equal(html.match(/data-account-card="modern"/g)?.length, 3);
});

test('card metadata limits visible tags and applies privacy to the full hover text too', () => {
  const html = renderToStaticMarkup(el(AccountCardMeta, {
    tags: ['private1', 'private2', 'private3', 'private4'], mask: tag => '***' + tag.slice(-1),
  }, el('button', null, 'note')));
  assert.doesNotMatch(html, /private/);
  assert.match(html, /title="\*\*\*1 · \*\*\*2 · \*\*\*3 · \*\*\*4"/);
  assert.match(html, />\+2</);
  assert.equal(html.match(/class="tag-pill"/g)?.length, 2);
  assert.match(html, /<button>note<\/button>/);
});
