import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { runInNewContext } from 'node:vm';
import antigravityTierBadge from '../src/utils/antigravityTier.mjs';

const source = (name: string) => readFileSync(new URL('../src-tauri/src/modules/' + name, import.meta.url), 'utf8');
const zh = JSON.parse(readFileSync(new URL('../src/locales/zh-CN.json', import.meta.url), 'utf8'));
const labels = { ...zh.common.codexUsage, aiCredits: zh.accounts.credits.label,
  choicePaused: zh.codex.localAccess.accountPoolHealth.paused, choicePrevPage: zh.pagination.prev, choiceNextPage: zh.pagination.next };
const first = '1'.repeat(64), second = '2'.repeat(64);
const auto = { revision: 0, selected: null };
const session = { accountDisplayName: 'Recent', accountPlatform: 'Antigravity', plan: 'g1-pro-tier' };
const member = { name: 'New <account>', plan: 'g1-ultra-lite-tier', driver: 'antigravity', reference: first,
  credits: 0, groups: [{ id: 'custom', models: ['gemini-4-neon'], windows: [{id: 'custom', period: 'weekly', percentage: 13}] }] };
const paused = { ...member, name: 'Paused', reference: second, paused: true };
const page = { accountChoice: auto, members: { items: [member, paused], page: 0, more: true } };

// Exercise the embedded renderer and its real handlers without a browser or a live profile.
class Button {
  disabled: boolean;
  onclick?: () => void;
  onkeydown?: (event: object) => void;
  constructor(readonly html: string, readonly focus: () => void) {
    this.disabled = html.includes(' disabled');
  }
  getAttribute(key: string) { return this.html.match(new RegExp(key + '="([^"]*)"'))?.[1] ?? null; }
  hasAttribute(key: string) { return this.html.includes(key); }
}

function fixture() {
  let now = 10_000;
  let buttons: Button[] = [];
  const requests: Array<Record<string, any>> = [];
  const document = {
    activeElement: null as Button | null,
    createElement: () => ({ setAttribute() {}, remove() {}, getBoundingClientRect: () => ({ height: 900 }) }),
  };
  const window = { innerWidth: 366, innerHeight: 600, __cockpitUsageRequest: (value: string) => {
    if (value !== 'null') requests.push(JSON.parse(value));
  }};
  const dialog = runInNewContext(source('codex_app_injection_dialog.js'), {
    document, window, Date: class extends Date { static now() { return now; } },
    antigravityTierBadge, quotaSelection: runInNewContext(source('t3code_app_injection_selection.js'), { labels }),
    accountCount: 1, availableAccountCount: 1, abnormalAccountCount: 0, cooldownAccountCount: 0,
    plans: [{plan: 'team', count: 1}], acpPools: [], balanceLines: [],
    closeLabel: '关闭', missingLabel: '—', quotaOverviewLabel: '额度', quotaEmptyLabel: '空', balanceLabel: '余额',
    accountPoolLabel: '账号', planLabel: '套餐', weeklyLabel: '周', fiveHourLabel: '5h',
    usageLabels: labels,
  });
  const details = {
    __cockpitOverviewHtml: '', __cockpitDialogHtml: '', style: { width: '', height: '', top: '' },
    onclick: null as null | ((event: object) => void),
    getBoundingClientRect() { return { width: parseInt(this.style.width), height: parseInt(this.style.height) }; },
    appendChild() {},
    set innerHTML(value: string) {
      buttons = [...value.matchAll(/<button [^>]*data-cockpit-dialog-action[^>]*>/g)].map(([tag]) => {
        const button: Button = new Button(tag, () => { document.activeElement = button; });
        return button;
      });
    },
    contains: (node: Button) => buttons.includes(node),
    querySelectorAll: (selector: string) => selector === '.choice-option'
      ? buttons.filter(item => item.getAttribute('class') === 'choice-option') : buttons,
    querySelector: (selector: string) => selector === '.choice-trigger'
      ? buttons.find(item => item.getAttribute('class') === 'choice-trigger') : null,
  };
  const input = { badgeKind: 'antigravity', selectedModel: 'antigravity/gemini-4-neon',
    locale: 'zh-CN', allowChoice: true, formatMoney: () => '—' };
  const root = {
    threadId: 'a6c457df-a1a4-46b2-a24f-e058452a25b9', hostAvailable: true, quotaDetailsOpen: true,
    usageState: { __binding: { binding: 'b'.repeat(64) }, __dialog: {} },
    render: () => dialog.render(root, details, input),
  };
  function button(action: string, value?: string) {
    const result = buttons.find(b => b.getAttribute('data-cockpit-dialog-action') === action
      && (value === undefined || b.getAttribute('data-value') === value));
    assert.ok(result, action + ' ' + value);
    return result;
  }
  function reply(payload: object, request = requests.at(-1)!) {
    root.usageState.__dialog = { [request.requestToken]: { ...request, available: true, ...payload } };
    root.render();
  }
  root.render();
  reply({ accountChoice: auto, session: { ...session, threadId: root.threadId } });
  return { button, reply, root, requests, dialog, details, input, document,
    advance(ms: number) { now += ms; root.render(); },
    click(action: string, value?: string) { button(action, value).onclick!(); },
    html: () => details.__cockpitDialogHtml,
    overview: () => details.__cockpitOverviewHtml.replace(/<[^>]+>/g, ' '),
  };
}

test('recent account remains factual and future choice changes only after the matching save response', () => {
  const f = fixture();
  assert.match(f.overview(), /Recent\s+PRO.*自动选择/);
  f.click('choose');
  assert.equal(f.requests.at(-1)?.choice.driver, 'antigravity');
  f.reply(page);
  assert.match(f.html(), /New &lt;account&gt;.*ULTRA 5X.*周 .*13%.*AI 积分 0/);
  assert.equal(f.button('select', second).disabled, true);
  assert.equal(f.document.activeElement, f.button('select', 'auto'));
  f.button('select', 'auto').onkeydown!({ key: 'ArrowDown', preventDefault() {}, stopPropagation() {} });
  assert.equal(f.document.activeElement, f.button('select', first));
  const stale = f.button('select', first);
  f.click('select', first);
  stale.onclick!();
  assert.equal(f.requests.filter(r => r.choice?.target).length, 1);
  const save = f.requests.at(-1)!;
  assert.deepEqual(save.choice, {driver:'antigravity', page:0, target:first, revision:0});
  assert.match(f.overview(), /Recent\s+PRO.*自动选择/);
  const saved = {revision:1, selected:member};
  f.reply({accountChoice:saved});
  assert.match(f.overview(), /Recent\s+PRO.*New &lt;account&gt;\s+ULTRA 5X/);
  assert.doesNotMatch(f.html(), /g1-(pro|ultra-lite)-tier|choice-popover/);
  f.click('choose');
  f.reply({...page, accountChoice:saved});
  f.click('select','auto');
  assert.equal(f.requests.at(-1)?.choice.revision,1);
  f.reply({accountChoice:{revision:2,selected:null}});
  assert.match(f.overview(), /Recent\s+PRO.*自动选择/);
});

test('a timed-out save is not replayed and switching conversations rejects late responses', () => {
  const f = fixture();
  f.click('choose');
  f.reply(page);
  f.click('select',first);
  const save = f.requests.at(-1)!;
  f.advance(11_000);
  f.advance(30_000);
  assert.match(f.html(), /暂时无法确认账号选择/);
  f.click('retry');
  assert.equal(f.requests.filter(q => q.choice?.target).length, 1);
  assert.equal(f.requests.at(-1)?.choice.target, undefined);
  f.reply(page);
  f.click('select',first);
  f.reply({available:false,unavailableReason:'choice_changed'});
  assert.ok(f.html().includes(labels.choiceChanged));
  f.root.threadId = 'c61fed51-ebc4-405e-962a-eec990bd2586';
  f.root.render();
  f.reply({accountChoice:{revision:1,selected:member}},save);
  assert.doesNotMatch(f.html(), /New &lt;account&gt;|Recent|choice-trigger|choice-popover/);
  f.reply({accountChoice:auto});
  assert.match(f.overview(), /自动选择/);
});

test('clicking blank space in the overview dismisses only the account picker', () => {
  const f = fixture();
  f.click('choose');
  f.reply(page);
  const clickInside = (element: string) => f.details.onclick?.({
    target: { closest: (selector: string) => selector.split(/,\s*/).includes(element) ? {} : null },
  });
  clickInside('.choice-popover');
  clickInside('button');
  assert.match(f.html(), /choice-popover/);
  f.document.activeElement = null;
  clickInside('.panel');
  assert.doesNotMatch(f.html(), /choice-popover/);
  assert.equal(f.document.activeElement, null);
  assert.equal(f.root.quotaDetailsOpen, true);
  assert.equal(f.requests.at(-1)?.view, 'overview');
  assert.equal(f.requests.some(request => request.choice?.target), false);
});

test('pagination and dismissal keep the list out of the overview height at 366 by 600', () => {
  const f = fixture();
  const position = () => f.dialog.place(f.details, {getBoundingClientRect:()=>({top:570,left:80,width:180})});
  position();
  assert.equal(f.details.style.height, '510px');
  assert.equal(f.details.style.width, '342px');
  f.click('choose');
  f.reply(page);
  assert.doesNotMatch(f.details.__cockpitOverviewHtml, /choice-popover|Paused/);
  f.click('account-page', '1');
  assert.equal(f.requests.at(-1)?.choice.page, 1);
  f.reply({accountChoice:auto,members:{items:[],page:1,more:false}});
  position();
  assert.equal(f.details.style.height,'510px');
  assert.equal(f.dialog.dismissPicker(f.root), true);
  assert.equal(f.dialog.dismissPicker(f.root), false);
  assert.doesNotMatch(f.html(), /choice-popover/);
  f.input.allowChoice = false;
  f.root.render();
  assert.doesNotMatch(f.html(), /choice-trigger/);
});
