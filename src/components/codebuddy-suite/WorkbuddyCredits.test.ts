import assert from 'node:assert/strict';
import test from 'node:test';
import { renderToStaticMarkup } from 'react-dom/server';
import { loadHookModule } from '../../../tests/helpers/reactHookHarness';

test('WorkBuddy keeps zero and fractional balances actionable without expanding the table into a card', () => {
  const view = loadHookModule(new URL('./WorkbuddyCredits.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key, i18n: { language: 'en' } }) },
    '../../services/workbuddyService': {},
    '../ModalErrorMessage': {},
    './WorkbuddyExpiringCreditsBadge': {},
  });
  let selected = '';
  for (const balance of [0, 1234.56]) {
    const props = { credits: { left: balance, groups: [] }, showBreakdown: true, onDetails: () => {
      selected = String(balance);
    } };
    const summary = view.render(() => view.exports.WorkbuddyCreditsSummary({ ...props, table: true }));
    const html = renderToStaticMarkup(summary);
    assert.ok(html.includes(balance.toLocaleString('en')));
    assert.doesNotMatch(html, /workbuddy-credit-breakdown/);
    assert.match(html, /workbuddy.credits.details/);
    summary.props.children.find((child: any) => child?.type === 'button').props.onClick();
    assert.equal(selected, String(balance));
    const card = view.render(() => view.exports.WorkbuddyCreditsSummary(props));
    assert.match(renderToStaticMarkup(card), /workbuddy-credit-breakdown/);
  }
});

test('WorkBuddy AI opens and collapses its credit breakdown in the table without a separate details callback', t => {
  const view = loadHookModule(new URL('./WorkbuddyCredits.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key, i18n: { language: 'en' } }) },
    '../../services/workbuddyService': {},
    '../ModalErrorMessage': {},
    './WorkbuddyExpiringCreditsBadge': {},
  });
  t.after(view.unmount);
  const props = {
    credits: { left: 0, groups: [{ kind: 'planBase', used: 100, total: 100, left: 0 }] },
    table: true, international: true, showBreakdown: true,
  };
  const render = () => view.render(() => view.exports.WorkbuddyCreditsSummary(props));
  const toggle = () => render().props.children[0].props.children.find((c: any) => c?.type === 'button').props.onClick();
  assert.match(renderToStaticMarkup(render()), /aria-expanded="false"/);
  assert.doesNotMatch(renderToStaticMarkup(render()), /workbuddy-credit-entry/);
  toggle();
  const opened = renderToStaticMarkup(render());
  assert.match(opened, /aria-expanded="true"/);
  assert.match(opened, /workbuddy-credit-entry/);
  assert.match(opened, /workbuddy-credit-breakdown/);
  toggle();
  assert.doesNotMatch(renderToStaticMarkup(render()), /workbuddy-credit-entry/);
  assert.match(renderToStaticMarkup(view.render(() => view.exports.WorkbuddyCreditsSummary({ ...props, table: false }))), /workbuddy-credit-entry/);
});
