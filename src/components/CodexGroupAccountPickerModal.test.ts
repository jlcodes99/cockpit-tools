import assert from 'node:assert/strict';
import test from 'node:test';
import { createInstance } from 'i18next';
import { renderToStaticMarkup } from 'react-dom/server';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';
import zh from '../locales/zh-CN.json';
import { codexPoolDisplayIds } from '../utils/chatgptPlanOverview';
import { maskSensitiveValue } from '../utils/privacy';
import type { CodexAccount } from '../types/codex';

function nodes(tree: any): any[] {
  if (Array.isArray(tree)) return tree.flatMap(nodes);
  return tree?.props ? [tree, ...nodes(tree.props.children)] : [];
}

function picker(privacy = false) {
  const i18n = createInstance();
  void i18n.init({ lng: 'zh-CN', initAsync: false, resources: { 'zh-CN': { translation: zh } } });
  const h = loadHookModule(new URL('./CodexGroupAccountPickerModal.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: i18n.t }) },
    './DialogFrame': { DialogSurface: 'section' },
    './ModalErrorMessage': { ModalErrorMessage: () => null },
    '../hooks/useDialogSession': { useDialogSession: (_id: string, init: () => void) => h.hooks.useEffect(init, [_id]) },
  });
  const account = {
    id: 'a', email: 'private@example.test', tags: ['cooldown'], account_note: 'review next week',
    quota: { hourly_percentage: 72, weekly_percentage: 86, hourly_window_minutes: 300, weekly_window_minutes: 10080 },
    account_password: 'not-a-search-field', two_factor_secret: 'unrelated-secret',
  };
  const saved: string[][] = [];
  const modes: string[] = [];
  const props = {
    isOpen: true,
    targetGroup: { id: 'g', name: 'Work', accountIds: ['b'] },
    accounts: [account, { id: 'b', email: 'second@example.test' }],
    accountGroups: [{ id: 'h', name: 'Other', accountIds: ['a'] }],
    resolvePresentation: (a: { id: string; email: string }) => ({
      displayName: a.id === 'a' ? 'Alias One' : a.email, planClass: 'pro', planLabel: 'PRO',
    }),
    poolIds: new Set(['a']),
    maskAccountText: (value: string) => maskSensitiveValue(value, privacy),
    onConfirm: ({ accountIds, mode }: { accountIds: string[]; mode: string }) => { saved.push([...accountIds]); modes.push(mode); },
    onClose() {},
  };
  const render = () => h.render(() => h.exports.CodexGroupAccountPickerModal(props));
  const find = (test: (el: any) => boolean) => nodes(render()).find(test).props;
  const query = (value: string) => find(el => el.props.type === 'text').onChange({ target: { value } });
  const html = () => renderToStaticMarkup(render());
  return { query, html, find, saved, modes, unmount: h.unmount };
}

test('group picker searches only visible fields and preserves nonmatching selections', async t => {
  const p = picker();
  t.after(p.unmount);
  for (const term of ['alias one', 'PRIVATE@', 'cooldown', 'review next', 'Other']) {
    p.query(term);
    const html = p.html();
    for (const value of ['Alias One', 'private@example.test', 'PRO', '已入池', '72%', '86%', 'review next week', '#cooldown']) {
      assert.ok(html.includes(value), value);
    }
    assert.doesNotMatch(html, /second@example|not-a-search-field|unrelated-secret/);
  }
  p.find(el => el.props.type === 'checkbox' && el.props['aria-label']).onChange();
  p.query('not-a-search-field');
  assert.match(p.html(), /没有符合条件的账号/);
  await p.find(el => el.props.className === 'btn btn-primary').onClick();
  assert.deepEqual(p.saved, [['b', 'a']]);
  assert.deepEqual(p.modes, ['join']);
});

test('private group rows and hover text keep account details masked', t => {
  const p = picker(true);
  t.after(p.unmount);
  assert.doesNotMatch(p.html(), /Alias One|private@example|second@example|review next|cooldown|Other|Work/);
  p.query('review next');
  assert.match(p.html(), /没有符合条件的账号/);
});

test('group picker pool badges use confirmed sources and respect historical attribution', () => {
  const endpoint = { id: 'chatgpt_plan_x', api_provider_id: 'cockpit_chatgpt_plan',
    api_service_source_account_id: 'original' } as CodexAccount;
  const ids = codexPoolDisplayIds(['direct', endpoint.id, 'chatgpt_plan_y'], [endpoint],
    new Map([['x', 'relinked'], ['y', 'linked'], ['z', 'not-a-member']]));
  assert.ok(ids.has('direct') && ids.has('original') && ids.has('linked'));
  assert.ok(!ids.has('relinked') && !ids.has('not-a-member'));
});

test('moving newly added accounts requires an explicit choice', async t => {
  const p = picker();
  t.after(p.unmount);
  assert.match(p.html(), /同时加入，保留原组/);
  p.find(el => typeof el.props.change === 'function' && el.props.additionsOnly).change('exclusive');
  await p.find(el => el.props.className === 'btn btn-primary').onClick();
  assert.deepEqual(p.modes, ['exclusive']);
});
