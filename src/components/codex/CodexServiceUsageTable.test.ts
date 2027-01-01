import assert from 'node:assert/strict';
import test from 'node:test';
import { createInstance } from 'i18next';
import { renderToStaticMarkup } from 'react-dom/server';
import { loadHookModule } from '../../../tests/helpers/reactHookHarness';
import zh from '../../locales/zh-CN.json';

function nodes(element: any): any[] {
  if (Array.isArray(element)) return element.flatMap(nodes);
  return element?.props ? [element, ...nodes(element.props.children)] : [];
}

function report() {
  const view = loadHookModule(new URL('./CodexServiceUsageTable.tsx', import.meta.url), {});
  const i18n = createInstance();
  void i18n.init({ lng: 'zh-CN', initAsync: false, resources: { 'zh-CN': { translation: zh } } });
  const page = {
    t: i18n.t, selectedStatsWindow: {} as object | undefined, statsRangeError: '',
    maskAccountText: (text: string) => text, healthByAccountId: new Map(),
    collection: { pausedAccountIds: [] },
    formatCompactNumber: (n: number) => n > 1000 ? (n / 1000).toFixed(0) + 'K' : String(n),
    formatUsdCost: (n: number) => '$' + n.toFixed(2),
    formatRequestResultDetail: () => 'outcomes',
    formatInputTextCoverage: () => 'coverage',
  };
  const accounts = ['a', 'b', 'c'].map(id => ({
    id, account_name: 'Secret-' + id, email: id + '@example.test', auth_mode: 'chatgpt', plan_type: 'plus', tokens: { access_token: 'sample' },
    egress_proxy: { name: 'private-proxy' }, account_note: 'private-note', tags: ['private-tag'],
  }));
  const calls: string[] = [];
  const usage = (requestCount: number) => ({ requestCount, totalTokens: 2 * requestCount, estimatedCostUsd: 0.55 });
  const props = {
    page, accounts, mode: 'accounts', overloadCounts: { a: 3 },
    accountStats: new Map([['a', { usage: usage(2001) }], ['c', { usage: usage(2002) }]]),
    onHighTokens: ({ id }: { id: string }) => calls.push('high:' + id),
    onOverload: (id: string) => calls.push('overload:' + id),
  };
  const tree = () => view.render(() => view.exports.CodexServiceUsageTable(props));
  const html = () => renderToStaticMarkup(tree());
  const rows = () => nodes(tree()).filter(n => n.props.className === 'codex-report-row');
  return { tree, rows, props, calls, html, page, unmount: view.unmount, usage };
}

test('account usage distinguishes a pending interval, failed interval, quiet member and raw numeric sort order', t => {
  const r = report();
  t.after(r.unmount);
  r.page.selectedStatsWindow = undefined;
  assert.match(r.html(), /加载/);
  r.page.statsRangeError = 'offline';
  assert.doesNotMatch(r.html(), /\$0|加载/);
  r.page.statsRangeError = '';
  r.page.selectedStatsWindow = {};
  assert.match(renderToStaticMarkup(r.rows()[1]), />\$0\.00</);
  const accounts = () => r.rows().map(row => nodes(row).find(n => n.props.presentation).props.presentation.displayName);
  const sort = () => nodes(r.tree()).find(n => n.type === 'button').props.onClick();
  const original = accounts();
  sort();
  assert.deepEqual(accounts(), [original[2], original[0], original[1]]);
  sort();
  assert.deepEqual(accounts(), [original[1], original[0], original[2]]);
  sort();
  assert.deepEqual(accounts(), original);
});

test('expanded rows mask private details and send both actions to the selected endpoint', t => {
  const r = report();
  t.after(r.unmount);
  const buttons = nodes(r.rows()[2]).filter(node => node.type === 'button');
  buttons.forEach(button => button.props.onClick());
  assert.deepEqual(r.calls, ['high:c', 'overload:c']);
  assert.match(r.html(), /private-note/);
  assert.match(r.html(), /private-proxy/);
  assert.match(r.html(), /private-tag/);
  assert.match(r.html(), /PLUS/);
  r.page.maskAccountText = () => '***';
  assert.doesNotMatch(r.html(), /Secret|example\.test|private-/);
  assert.match(r.html(), /outcomes/);
});

test('model and client key reports keep distinct identities, including equal labels', t => {
  const r = report();
  t.after(r.unmount);
  r.page.selectedStatsWindow = {
    apiKeys: ['one', 'two'].map((apiKeyId, i) => ({ apiKeyId, label: 'dev', usage: r.usage(5 + i) })),
    models: [{ modelId: 'vendor/model', usage: r.usage(3) }],
  };
  r.props.mode = 'keys';
  assert.equal(r.rows().length, 2);
  nodes(r.rows()[1]).find(n => n.type === 'button').props.onClick();
  assert.equal((r.html().match(/outcomes/g) || []).length, 1);
  r.props.mode = 'models';
  assert.equal(r.rows().length, 1);
  assert.match(r.html(), /vendor\/model/);
  assert.doesNotMatch(r.html(), /dev|outcomes|example\.test/);
});
