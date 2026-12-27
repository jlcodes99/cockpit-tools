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

function fixture(plans = [{plan: 'team', count: 1}]) {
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
    document, window, crypto, setTimeout, clearTimeout, Date: class extends Date { static now() { return now; } },
    antigravityTierBadge, quotaSelection: runInNewContext(source('t3code_app_injection_selection.js'), { labels }),
    accountCount: 1, availableAccountCount: 1, abnormalAccountCount: 0, cooldownAccountCount: 0,
    plans, acpPools: [], balanceLines: [],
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

test('relay quota-only details escape names, show reset times and skip unsupported views', () => {
  const f = fixture([]);
  f.input.allowChoice = false;
  Object.assign(f.input,{formatMoney:(n:number) => '$' + n.toFixed(2)});
  const relay = {product:'cockpit-statusline', serviceName:'Private <Pool>', keyViewsVersion:0,
    quotaDisplay:{balanceUsd:0, planName:'Team & Friends', fiveHourRemainingPercent:0,weeklyRemainingPercent:93,
      weeklyResetsAt:1893456000000}};
  Object.assign(f.root.usageState,{__remoteService:relay, __binding:{binding:'c'.repeat(64)}});
  const count = f.requests.length;
  f.root.render();
  f.dialog.refresh(f.root);
  assert.equal(f.dialog.query(f.root),null);
  assert.equal(f.requests.length,count);
  assert.match(f.html(),/Private &lt;Pool&gt;/);
  assert.match(f.html(),/Team &amp; Friends/);
  assert.match(f.overview(),/余额.*\$0\.00.*5h.*0%.*周.*93%.*\d+:\d+/);
  assert.doesNotMatch(f.html(),/role="tablist"|stats-block|session-block|choice-trigger/);
  relay.quotaDisplay.fiveHourRemainingPercent = 180;
  relay.quotaDisplay.weeklyRemainingPercent = 240;
  f.root.render();
  assert.match(f.overview(),/5h.*180%.*周.*240%/);
  relay.keyViewsVersion = 1;
  f.root.render();
  assert.equal(f.requests.length,count+1);
  assert.match(f.html(),/role="tablist"/);
  assert.match(f.html(),/stats-block/);
  f.click('tab','logs');
  assert.equal(f.requests.at(-1)?.view,'logs');
  relay.keyViewsVersion = 0;
  f.root.render();
  assert.doesNotMatch(f.html(),/logs-view|role="tablist"/);
  assert.match(f.html(),/Private &lt;Pool&gt;/);
});

test('quota read errors replace the empty state, preserve cached plans and clear on recovery', () => {
  const empty = fixture([]);
  empty.input.badgeKind = 'codex';
  Object.assign(empty.root.usageState, { __quotaReadError: 'quotaReadFailed' });
  empty.root.render();
  assert.ok(empty.overview().includes(labels.quotaReadFailed));
  assert.doesNotMatch(empty.html(), /class="empty-state">空/);
  Object.assign(empty.root, { refreshing: true });
  empty.root.render();
  assert.ok(!empty.overview().includes(labels.quotaReadFailed));
  Object.assign(empty.root, { refreshing: false, refreshError: 'accountRefreshFailed' });
  Object.assign(empty.root.usageState, { __quotaReadError: undefined });
  empty.root.render();
  assert.ok(empty.html().includes(labels.accountRefreshFailed));
  assert.match(empty.html(), /class="empty-state">空/);

  const cached = fixture();
  cached.input.badgeKind = 'codex';
  Object.assign(cached.root.usageState, { __quotaReadError: 'quotaReadAfterRefreshFailed' });
  cached.root.render();
  assert.ok(cached.overview().includes(labels.quotaReadAfterRefreshFailed));
  assert.match(cached.html(), /class="plan-table"/);
  assert.ok(!cached.html().includes(labels.accountRefreshFailed));
  cached.click('tab', 'logs');
  assert.ok(cached.html().includes(labels.quotaReadAfterRefreshFailed));
  cached.click('tab', 'overview');
  Object.assign(cached.root.usageState, { __quotaReadError: undefined });
  cached.root.render();
  assert.ok(!cached.overview().includes(labels.quotaReadAfterRefreshFailed));
});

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

test('exhausted pinned quota offers an explicit return to automatic mode without stale poll rollback', () => {
  const f = fixture();
  f.input.badgeKind = 'codex';
  f.input.selectedModel = 'gpt-6.3-astra';
  f.advance(6000);
  const selected = {driver:'codex', reference:first, name:'Pinned', plan:'team', exhausted:true, fiveHour:3, weekly:85};
  const accountChoice = {revision:3,selected};
  Object.assign(f.root.usageState,{[f.root.threadId]:{threadId:f.root.threadId,
    accountChoice:{...accountChoice,binding:f.root.usageState.__binding.binding}}});
  f.reply({accountChoice});
  assert.match(f.overview(), /指定账号的额度已用尽.*恢复自动选择/);
  assert.equal(f.requests.filter(request => request.choice?.target).length, 0);
  const button = f.button('restore-auto');
  button.onclick!();
  button.onclick!();
  assert.equal(f.requests.filter(request => request.choice?.target).length, 1);
  assert.deepEqual(f.requests.at(-1)?.choice, {driver:'codex',page:0,target:'auto',revision:3});
  assert.equal(f.dialog.footerChoice(f.root).selected.name, 'Pinned');
  f.reply({accountChoice:{revision:4, selected:null}});
  assert.doesNotMatch(f.overview(),/指定账号的额度已用尽/);
  assert.equal(f.dialog.footerChoice(f.root).selected, null);
  f.root.threadId = crypto.randomUUID();
  assert.equal(f.dialog.footerChoice(f.root), null);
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

async function draftFixture(skipWithGit = false, workspaceKind = 'local') {
  const f = fixture();
  const threadId = f.root.threadId;
  const events: string[] = [];
  const proto = {};
  const manager = new Proxy(Object.create(proto), {
    get(target, key) {
      if (key in target) return target[key];
      if (key === 'getHostId') return () => 'local';
      if (key === 'startConversation') return async (_params: object, options: any) => {
        const context = {conversationId:threadId, workspaceKind, gitInfo:{branch:'main'}};
        if (!(options.skipBeforeFirstTurnWithProjectGitInfo && workspaceKind !== 'projectless' && context.gitInfo)) {
          await options.beforeFirstTurn(context);
        }
        events.push('sent');
      };
    },
  });
  Object.assign(f.root,{threadId:'',draftPrototype:Promise.resolve(proto)});
  f.root.render();
  f.reply({accountChoice:auto});
  assert.match(f.overview(), /账号\s+自动选择/);
  f.click('choose');
  assert.equal(f.requests.at(-1)?.threadId, null);
  f.reply(page);
  f.click('select',first);
  await Promise.resolve();
  assert.match(f.overview(),/New &lt;account&gt;/);
  assert.equal(f.requests.some(q => q.choice?.target),false);
  const send = () => manager.startConversation({useUserMessageAdmission:false},
    {skipBeforeFirstTurnWithProjectGitInfo:skipWithGit, beforeFirstTurn:()=>events.push('native')});
  return {...f, events, send, threadId};
}

test('home selection waits for the actual thread and binding acknowledgement before the first turn', async () => {
  const f = await draftFixture();
  f.dialog.cancel(f.root);
  f.root.quotaDetailsOpen = false;
  const sent = f.send();
  await new Promise(resolve => setImmediate(resolve));
  assert.deepEqual(f.events,['native']);
  const q = f.requests.at(-1)!;
  assert.equal(q.threadId,f.threadId);
  assert.equal(q.choice.target,'draft:' + first);
  f.root.usageState.__dialog = {[q.requestToken]:{...q,available:true,accountChoice:{revision:1,selected:member}}};
  f.dialog.query(f.root);
  await sent;
  await f.send();
  assert.deepEqual(f.events,['native','sent','native','sent']);
  assert.equal(f.requests.filter(q => q.choice?.target).length,1);
});

test('Git project fast path skips only native setup, never the draft account binding', async () => {
  for (const workspace of ['local', 'projectless']) {
    const f = await draftFixture(true, workspace);
    const sent = f.send();
    await new Promise(resolve => setImmediate(resolve));
    const prior = workspace === 'local' ? [] : ['native'];
    assert.deepEqual(f.events, prior);
    const q = f.requests.at(-1)!;
    assert.equal(q.choice.target, 'draft:' + first);
    assert.equal(q.threadId, f.threadId);
    f.root.usageState.__dialog = {[q.requestToken]:{...q,available:true,accountChoice:{revision:1,selected:member}}};
    f.dialog.query(f.root);
    await sent;
    assert.deepEqual(f.events, [...prior, 'sent']);
  }
});

test('failed draft binding prevents an accidental automatic first turn', async () => {
  const f = await draftFixture();
  const sent = f.send();
  await new Promise(resolve => setImmediate(resolve));
  const q = f.requests.at(-1)!;
  f.root.usageState.__dialog = {[q.requestToken]:{...q,available:false}};
  f.dialog.query(f.root);
  await assert.rejects(sent,/暂时无法确认账号选择/);
  assert.deepEqual(f.events,['native']);
});

test('returning a draft to automatic leaves no preference for the next conversation', async () => {
  const f = await draftFixture();
  f.click('choose');
  f.reply(page);
  f.click('select','auto');
  await Promise.resolve();
  await f.send();
  assert.deepEqual(f.events,['native','sent']);
  assert.equal(f.requests.some(q => q.choice?.target),false);
});

test('leaving the home composer removes the pending first-turn hook', async () => {
  const f = await draftFixture();
  f.dialog.clearDraft(f.root);
  await f.send();
  assert.deepEqual(f.events,['native','sent']);
  assert.equal(f.requests.some(q => q.choice?.target),false);
});

function draftDiscoveryFixture(scripts: string[], loader: (url: string) => Promise<any>) {
  const f = fixture();
  const threadId = f.root.threadId;
  const events: string[] = [];
  const requests: Array<Record<string, any>> = [];
  const document = {
    activeElement: null as Button | null,
    scripts: scripts.map(src => ({ src })),
    createElement: () => ({ setAttribute() {}, remove() {}, getBoundingClientRect: () => ({ height: 900 }) }),
  };
  const window = { innerWidth: 366, innerHeight: 600, __cockpitUsageRequest: (value: string) => {
    if (value !== 'null') requests.push(JSON.parse(value));
  }};
  let buttons: Button[] = [];
  const dialog = runInNewContext(source('codex_app_injection_dialog.js'), {
    document, window, crypto, setTimeout, clearTimeout,
    globalThis: { __cockpitDraftImport: loader },
    Date: class extends Date { static now() { return 10_000; } },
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
  const root: Record<string, any> = {
    threadId: '', hostAvailable: true, quotaDetailsOpen: true,
    usageState: { __binding: { binding: 'b'.repeat(64) }, __dialog: {} },
    render: () => dialog.render(root, details, input),
  };
  const button = (action: string, value?: string) => {
    const result = buttons.find(b => b.getAttribute('data-cockpit-dialog-action') === action
      && (value === undefined || b.getAttribute('data-value') === value));
    assert.ok(result, action + ' ' + value);
    return result;
  };
  const reply = (payload: object, request = requests.at(-1)!) => {
    root.usageState.__dialog = { [request.requestToken]: { ...request, available: true, ...payload } };
    root.render();
  };
  root.render();
  reply({ accountChoice: auto });
  return { root, dialog, details, requests, events, threadId,
    click: (action: string, value?: string) => button(action, value).onclick!(),
    reply,
    html: () => details.__cockpitDialogHtml,
    overview: () => details.__cockpitOverviewHtml.replace(/<[^>]+>/g, ' '),
  };
}

test('draft discovery finds renamed exports inside ZG9f and binds the first turn', async () => {
  class RenamedManager {
    onRpcBroken() {}
    dup() {}
  }
  const imported: string[] = [];
  const f = draftDiscoveryFixture(
    ['app://-/assets/111.aaaa.js', 'app://-/assets/348410.bbbb.js'],
    async url => {
      imported.push(url);
      if (url.includes('/348410.')) {
        return {
          __webpack_require__: {
            c: {
              ZG9f: { exports: { B: RenamedManager } },
              Dgwo: { exports: { m: () => null } },
            },
          },
        };
      }
      return {};
    },
  );
  f.click('choose');
  f.reply(page);
  f.click('select', first);
  await new Promise(resolve => setTimeout(resolve, 20));
  assert.equal(imported[0], 'app://-/assets/348410.bbbb.js');
  assert.match(f.overview(), /New &lt;account&gt;/);

  const manager = new Proxy(Object.create(RenamedManager.prototype), {
    get(target, key) {
      if (key in target) return target[key];
      if (key === 'getHostId') return () => 'local';
      if (key === 'startConversation') return async (_params: object, options: any) => {
        await options.beforeFirstTurn({ conversationId: f.threadId });
        f.events.push('sent');
      };
    },
  });
  const sent = manager.startConversation({ useUserMessageAdmission: false }, { beforeFirstTurn: () => f.events.push('native') });
  await new Promise(resolve => setImmediate(resolve));
  const q = f.requests.at(-1)!;
  assert.equal(q.choice.target, 'draft:' + first);
  f.root.usageState.__dialog = { [q.requestToken]: { ...q, available: true, accountChoice: { revision: 1, selected: member } } };
  f.dialog.query(f.root);
  await sent;
  assert.deepEqual(f.events, ['native', 'sent']);
});

test('draft discovery falls back to unique contract scan when ZG9f id changes', async () => {
  class MovedManager {
    onRpcBroken() {}
    dup() {}
  }
  const f = draftDiscoveryFixture(
    ['app://-/assets/main-chunk.js'],
    async () => ({
      __webpack_require__: {
        c: {
          otherMod: { exports: { get tdz() { throw new ReferenceError('TDZ'); }, helper: () => 1 } },
          newId: { exports: { Manager: MovedManager } },
        },
      },
    }),
  );
  f.click('choose');
  f.reply(page);
  f.click('select', first);
  await new Promise(resolve => setTimeout(resolve, 20));
  assert.match(f.overview(), /New &lt;account&gt;/);
  assert.equal(f.root.dialogState.choiceError, null);
});

test('selecting auto succeeds without draft prototype while selecting account surfaces choiceFailed', async () => {
  const f = draftDiscoveryFixture(['app://-/assets/empty.js'], async () => ({}));
  f.click('choose');
  f.reply(page);
  f.click('select', 'auto');
  await new Promise(resolve => setTimeout(resolve, 20));
  assert.match(f.overview(), /自动选择/);
  assert.equal(f.root.dialogState.choiceError, null);

  f.click('choose');
  f.reply(page);
  f.click('select', first);
  await new Promise(resolve => setTimeout(resolve, 20));
  assert.equal(f.root.dialogState.choiceError, 'choiceFailed');
});
