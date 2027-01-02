import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { createContext, runInContext, runInNewContext } from 'node:vm';

const source = (name: string) => readFileSync(new URL('../src-tauri/src/modules/' + name, import.meta.url), 'utf8');

// Bind the same static layout and usage helpers as the Rust installer.
function balanceScript() {
  const definition = source('codex_app_injection_balance.js')
    .replace('__COCKPIT_BADGE_LAYOUT__', () => source('codex_app_injection_layout.js'))
    .replace('__COCKPIT_USAGE_METRICS__', () => source('codex_app_injection_usage.js'));
  return `(${definition})({ balance: null }, {})`;
}

function statuslineFactory(acp = false, helpers: { BADGE_LAYOUT?: string; USAGE_METRICS?: string } = {}) {
  const assets = {
    BADGE_LAYOUT: source('codex_app_injection_layout.js'),
    USAGE_METRICS: source('codex_app_injection_usage.js'),
    ANTIGRAVITY_TIER: '(() => null)',
    FOOTER_STYLES: JSON.stringify(source('codex_app_injection_footer.css')),
    DIALOG_STYLES: JSON.stringify(source('codex_app_injection_dialog.css')),
    QUOTA_SELECTION: source('t3code_app_injection_selection.js'),
    FOOTER_ACTIVITY: source('codex_app_injection_activity.js'),
    ACP_ADAPTER: acp ? source('codex_app_injection_acp.js') : 'null',
    CONTEXT_USAGE: acp ? source('composer_context_usage.js') : 'null',
    USAGE_DIALOG: source('codex_app_injection_dialog.js'),
    STATUSLINE: source('codex_app_injection_statusline.js'),
    ...helpers,
  };
  return source('codex_app_injection_statusline_factory.js').replace(
    /__COCKPIT_(\w+)__/g, (_, key: keyof typeof assets) => assets[key],
  );
}

test('one static Codex renderer accepts successive quota payloads and acknowledgement tokens', () => {
  const window = {
    addEventListener() {}, removeEventListener() {},
    setInterval: () => 1, clearInterval() {},
    __cockpitCodexInjection: {} as Record<string, any>,
  };
  const document = {
    querySelectorAll: () => [],
    querySelector: (selector: string) => selector === '[data-cockpit-quota-style]' ? {} : null,
  };
  const context = { window, document, MutationObserver: class { observe() {} disconnect() {} } };
  const update = runInNewContext(statuslineFactory(), context);
  const labels = { usageLabels: {} };
  const state = { providerName: 'fixture-provider', weeklyPercent: 32, acpPools: [],
    usageState: {}, refreshInProgress: false };
  assert.equal(update(state, labels).refreshRequestToken, null);
  const root = window.__cockpitCodexInjection;
  root.refreshRequestToken = 'click-1';
  assert.equal(update(state, labels).refreshRequestToken, 'click-1');
  assert.equal(root.refreshing, true);
  assert.equal(update({ ...state, weeklyPercent: 82, handledRefreshToken: 'click-1' }, labels)
    .refreshRequestToken, null);
  assert.equal(root.weeklyPercent, 82);
  assert.equal(root.refreshing, false);
  const updateAcp = runInNewContext(statuslineFactory(true), context);
  assert.equal(updateAcp({ ...state, usageState: { __acp: {} } }, labels).dialogRequest, null);
});

test('a removed Codex quota button schedules one redraw without looping on internal layout changes', () => {
  let notify!: (mutations: object[]) => void;
  let attributes: string[] = [];
  const frames: Array<() => void> = [];
  const document = {
    querySelectorAll: () => [],
    querySelector: (key: string) => key === '[data-cockpit-quota-style]' ? {} : null,
  };
  const window = { addEventListener() {}, setInterval: () => 1 };
  const update = runInNewContext(statuslineFactory(), {
    window, document,
    requestAnimationFrame: (fn: () => void) => frames.push(fn),
    MutationObserver: class {
      constructor(callback: typeof notify) { notify = callback; }
      observe(_: unknown, options: { attributeFilter: string[] }) { attributes = options.attributeFilter; }
    },
  });
  update({ usageState: {}, acpPools: [] }, { usageLabels: {} });
  const button = { nodeType:1, isConnected:true, matches:(key:string) => key.includes('data-cockpit-quota-footer') };
  const change = { type:'childList', target:{}, removedNodes:[button], addedNodes:[] };
  notify([change]); // Reparented but still connected.
  notify([{ ...change, target:{ closest:() => button }, removedNodes:[{nodeType:1}] }]);
  assert.equal(frames.length, 0);
  button.isConnected = false;
  notify([change]);
  notify([change]);
  assert.equal(frames.length, 1);
  frames.shift()!();
  assert.equal(frames.length, 0);
  assert.ok(attributes.includes('data-composer-navigation-target'));
});

test('Antigravity switches quotas and shows only matching chat speed and cache when they fit', () => {
  let modelId = '';
  const model = {textContent:'Gemini 4 Neon 极高', getClientRects:() => [{}],
    getAttribute:(key:string) => key === 'data-model-selection-label' ? modelId : null};
  const trigger = { ...model, querySelector:() => model, querySelectorAll:() => [], getAttribute:() => null };
  const footer = {querySelectorAll:(key:string) => key.includes('reasoning') ? [trigger] : key.includes('permissions') ? [model] : []};
  const children: any[] = [];
  const host = {style:{}, children, limit:4, attrs:new Map(),
    setAttribute(k:string,v:string){this.attrs.set(k,v);},
    insertBefore(node: any, next: any) {
      node.remove();
      children.splice(next ? children.indexOf(next) : children.length, 0, node);
    }};
  const document = {
    querySelectorAll:() => [],
    querySelector:(key:string) => key.endsWith('-footer]') ? host : {style:{}},
    createElement:() => ({
      attrs: new Map(), style:{setProperty(){}},
      setAttribute(key:string, value:string) { this.attrs.set(key, value); },
      removeAttribute(key:string) { this.attrs.delete(key); },
      remove() { if (children.includes(this)) children.splice(children.indexOf(this),1); },
    }),
  };
  let now = Date.now();
  let tick!: () => void;
  let notify!: (changes: object[]) => void;
  const update = runInNewContext(statuslineFactory(true, {
    BADGE_LAYOUT: '({place:(_,host)=>host.children.length <= host.limit,bindOutsideDismiss(){}})',
    USAGE_METRICS: '({visibleCard:()=>({}),composerFooter:()=>footer,threadId:()=>"chat"})',
  }), {
    Date: class extends Date { static now() { return now; } },
    window: {addEventListener(){}, setInterval:(fn:()=>void)=>{tick=fn;return 1;}}, document, footer,
    requestAnimationFrame:(callback:() => void) => callback(),
    MutationObserver: class { constructor(callback: typeof notify) { notify = callback; } observe() {} },
  });
  const models = [{id:'gemini-4-neon',name:'Gemini 4 Neon'}, {id:'gemini-4-carbon',name:'Gemini 4 Carbon'}];
  const groups = models.map(({id},i) => ({id, models:[id], windows:[
    {id:id+'-week',period:'weekly',percentage:i ? 0 : 8},
    {id:id+'-hours',period:'5h',percentage:i ? 40 : 100},
  ]}));
  const state = {acpPools:[], providerName:'Antigravity', usageState:{
    __acp:{driver:'antigravity',models,source:{credits:0,groups,windows:[]}},
    __binding:{binding:'account'},
    chat:{threadId:'chat',model:models[0].id,context:{usedTokens:12,maxTokens:100},outputSpeed:{
      threadId:'chat',binding:'account',tokensPerSecond:24,samples:2,observedAtMs:Date.now(),totalInputTokens:12,totalCachedTokens:5,
    }},
  }};
  const labels = {acpProgressLabels: {
    unavailable:'{{platform}} 环境不可用 · 点击处理', antigravity:'检查 CLI 路径',
    starting:'启动 {{platform}}', connecting:'连接 {{platform}}', waiting:'等待 {{platform}}', resuming:'恢复 {{platform}}',
    reading:'读取对话历史', rebuilding:'重建会话',
    reviewQuota:'审批已限额',reviewRetry:'审批已限额 · {{time}} 后重试',reviewFailed:'自动审批失败',reviewHint:'可切换请求批准',
    auth:'授权失效', quota:'额度不足', switching:'切换 {{platform}} 账号', seconds:'{{count}} 秒',
  },usageLabels:{cacheShort:'缓存',accountPool:'账号池',aiCredits:'AI 积分',poolAverage:'平均 {{value}}%',
    remoteBudget:'预算'},weeklyLabel:'周',fiveHourLabel:'5h',missingLabel:'—',balanceLabel:'余额'};
  const render = () => update(state, labels);
  render();
  const summary = () => children.map(node => node.attrs.get('aria-label')).join(' · ');
  assert.equal(summary(), '5h 100% · 周 8% · 24 tok/s · 缓存 41.6%');
  assert.deepEqual(children.slice(0,2).map(node => node.attrs.get('data-cockpit-quota-tone')), ['high','critical']);
  model.textContent = 'Gemini 4 Carbon 高';
  notify([{type:'childList',target:{closest:(key:string) => key.includes('reasoning') ? trigger : null},
    addedNodes:[{nodeType:3}],removedNodes:[{nodeType:3}]}]);
  const carbon = '5h 40% · 周 0%';
  assert.equal(summary(), carbon + ' · 24 tok/s · 缓存 41.6%');
  host.limit = 3;
  render();
  assert.equal(summary(), carbon + ' · 24 tok/s');
  host.limit = 2;
  render();
  assert.equal(summary(), carbon);
  host.limit = 4;
  const sample = state.usageState.chat.outputSpeed;
  sample.threadId = 'other';
  render();
  assert.equal(summary(), carbon);
  sample.threadId = 'chat';
  sample.binding = 'other';
  render();
  assert.equal(summary(), carbon);
  sample.binding = 'account';
  sample.samples = 0;
  sample.totalCachedTokens = 0;
  render();
  assert.equal(summary(), carbon + ' · 缓存 0%');
  sample.samples = 2;
  sample.totalInputTokens = 0;
  render();
  assert.equal(summary(), carbon + ' · 24 tok/s');

  model.textContent = 'Antigravity · Gemini 4 Neon';
  const pool = {driver:'antigravity', count:1, credits:80, windows:[
    {id:'gemini-5h',remainingPercent:95,count:1}, {id:'gemini-weekly',remainingPercent:32,count:1},
  ]};
  const {chat, __binding} = state.usageState;
  sample.totalInputTokens = 100;
  sample.totalCachedTokens = 86;
  sample.tokensPerSecond = 45;
  modelId = 'antigravity/gemini-4-hydrogen';
  model.textContent = 'Antigravity · Gemini 4 Hydrogen 极高Antigravity · Gemini 4 Hydrogen 极高低中高极高';
  const member = {driver:'antigravity', windows:[
    {id:'gemini-5h',remainingPercent:72,group:{id:'gemini',models:['Gemini 4 Hydrogen'],period:'5h'}},
    {id:'gemini-weekly',remainingPercent:89,group:{id:'gemini',models:['Gemini 4 Hydrogen'],period:'weekly'}},
  ]};
  const show = (accountQuota:unknown, binding = 'account') =>
    update({acpPools:[pool],usageState:{chat:{...chat,outputSpeed:{...sample,accountQuota,binding}},__binding}}, labels);
  assert.equal(show(member).selectedModel,modelId);
  assert.equal(summary(), '5h 72% · 周 89% · 45 tok/s · 缓存 86%');
  show({...member,windows:member.windows.map(w=>({...w, remainingPercent:0}))});
  assert.equal(summary(), '5h 0% · 周 0% · 45 tok/s · 缓存 86%');
  show(member,'old-binding');
  assert.equal(summary(), 'Antigravity —');
  modelId = 'workbuddy/deepseek-v4.1-flash';
  show(member);
  assert.doesNotMatch(summary(), /72%|89%|95%/);
  show({driver:'workbuddy',credits:55,windows:[]});
  assert.equal(summary(), 'AI 积分 55 · 45.0 tok/s · 缓存 86.0%');
  const wbPool = {driver:'workbuddy', count:2, reported:2, credits:15291.06, windows:[]};
  const mixed = {acpPools:[wbPool,{...pool,count:3}],balanceLines:[{currency:'USD',totalBalance:0.25}],
    grokBadgeProduct:'Grok Build',grokBadgePercent:0,weeklyPercent:78,fiveHourPercent:0};
  const preview = (accountQuota?:unknown) => update({...mixed,usageState:{__binding,
    chat:{...chat,outputSpeed:{...sample,accountQuota,samples:0,totalInputTokens:1000,totalCachedTokens:305}}}},labels);
  model.textContent = 'WorkBuddy · DeepSeek-V4.1-Flash MaxWorkBuddy · DeepSeek-V4.1-Flash Max';
  preview(member);
  assert.equal(summary(),'账号池 · AI 积分 15,291.06 · 缓存 30.5%');
  preview({driver:'workbuddy',credits:0,windows:[]});
  assert.equal(summary(),'AI 积分 0 · 缓存 30.5%');
  modelId = 'antigravity/gemini-4-hydrogen';
  preview({driver:'workbuddy',credits:55,windows:[]});
  assert.equal(summary(),'5h 平均 95% (1/3) · 周 平均 32% (1/3) · 缓存 30.5%');
  modelId = 'workbuddy/deepseek-v4.1-flash';
  update({...state,providerName:'WorkBuddy',usageState:{chat,__binding,__acp:{driver:'workbuddy',
    models:[{id:'deepseek-v4.1-flash',name:'DeepSeek-V4.1-Flash'}],
    source:{windows:[{id:'credits',remainingAmount:77}]}}}},labels);
  assert.match(summary(),/77.*45.0 tok\/s.*86.0%/);
  for (const [id,expected] of [['gpt-5','5h 0% · 周 78%'],['deepseek-chat','余额 $0.25'],['grok-code','Build 0%']]) {
    modelId = id;
    preview();
    assert.equal(summary(),expected + ' · 缓存 30.5%');
  }
  modelId = 'gpt-5';
  const quotaLabels = { ...labels, usageLabels: {...labels.usageLabels,
    choicePinned:'已指定', choicePool:'池合计', choiceExhausted:'额度耗尽', choiceExhaustedHint:'指定账号的额度已用尽',
    choiceFailed:'读取失败',choiceUnavailable:'账号不可用',choicePaused:'已暂停',
  }};
  const scoped = (selected:unknown, binding = 'account', threadId = 'chat', readFailed = false) =>
    update({ fiveHourPercent:99, weeklyPercent:184, accountCount:2, usageState: { __binding,
      chat:{threadId,accountChoice:{revision:2,selected,binding,readFailed}} } }, quotaLabels);
  const pinned = {driver:'codex', fiveHour:3, weekly:85};
  scoped(pinned);
  assert.equal(summary(),'已指定 · 5h 3% · 周 85%');
  assert.equal(children[0].attrs.get('data-cockpit-quota-tone'),'critical');
  scoped({...pinned,exhausted:true});
  assert.equal(summary(),'已指定 额度耗尽');
  assert.equal(children[0].attrs.get('title'),'指定账号的额度已用尽');
  assert.equal(children[0].attrs.get('data-cockpit-quota-tone'),'critical');
  scoped({...pinned, reserveExhausted:true});
  assert.equal(summary(),'已指定 · 5h 3% · 周 85%');
  scoped({...pinned, paused:true});
  assert.equal(summary(),'已指定 已暂停');
  scoped({driver:'codex'});
  assert.equal(summary(),'已指定 —');
  scoped({...pinned,stale:true});
  assert.equal(children[1].attrs.has('data-cockpit-quota-tone'),false);
  scoped(pinned,'account','chat',true);
  assert.equal(summary(),'—');
  for (const [selection, key, thread] of [[null,'account','chat'],[pinned,'foreign','chat'],[pinned,'account','other']] as const) {
    scoped(selection,key,thread);
    assert.equal(summary(),'池合计 · 5h 99% · 周 184%');
  }
  host.limit = 1;
  scoped(pinned);
  assert.equal(summary(),'已指定 · 5h 3%');
  host.limit = 4;
  const readFailure = { ...labels, usageLabels: { ...labels.usageLabels, quotaReadFailed: '读取失败' } };
  const failedState = { __binding, __quotaReadError: 'quotaReadFailed' };
  update({ ...mixed, usageState: failedState }, readFailure);
  assert.equal(summary(), '5h 0% · 周 78%');
  assert.ok(children.every(node => node.attrs.get('data-stale') === 'true' && node.attrs.get('title') === '读取失败'));
  update({ ...mixed, fiveHourPercent: null, weeklyPercent: null, usageState: failedState }, readFailure);
  assert.equal(summary(), '5h — · 周 —');
  assert.ok(children.every(node => node.attrs.get('title') === '读取失败'));
  preview();
  assert.ok(children.every(node => !node.attrs.has('data-stale') && node.attrs.get('title') !== '读取失败'));
  update({...mixed,usageState:{__binding,__remoteService:{product:'cockpit-tools',
    budget:{remainingMicrousd:1250000}}}},labels);
  assert.equal(summary(),'预算 $1.25');
  const relay = { product:'cockpit-statusline', serviceName:'Private Pool', keyViewsVersion:1,
    quotaDisplay:{balanceUsd:128.56, fiveHourRemainingPercent:89, weeklyRemainingPercent:93} };
  const relayState = { ...mixed, usageState:{__binding, __remoteService:relay, chat:{...chat,
    outputSpeed:{...sample,tokensPerSecond:142.9,totalInputTokens:100,totalCachedTokens:93}}}};
  host.limit = 5;
  update(relayState,labels);
  assert.equal(summary(),'余额 $128.56 · 5h 89% · 周 93% · 142.9 tok/s · 缓存 93.0%');
  host.limit = 1;
  update(relayState,labels);
  assert.equal(summary(),'余额 $128.56');
  host.limit = 4;
  update({...mixed,usageState:{__binding,__remoteService:{...relay,quotaDisplay:{fiveHourRemainingPercent:0,weeklyRemainingPercent:100}}}},labels);
  assert.equal(summary(),'5h 0% · 周 100%');
  update({...mixed,usageState:{__binding,__remoteService:{...relay,quotaDisplay:{fiveHourRemainingPercent:180,weeklyRemainingPercent:240}}}},labels);
  assert.equal(summary(),'5h 180% · 周 240%');
  update({...mixed,usageState:{...failedState,__remoteService:{...relay,quotaDisplay:{balanceUsd:0}}}},readFailure);
  assert.equal(summary(),'余额 $0.00');
  assert.equal(children[0].attrs.get('title'),'读取失败');

  modelId = '';
  model.textContent = 'Antigravity · Gemini 4 Neon';
  // Exercise the same quota button with both a dedicated account and API Service.
  const api = {acpPools:[pool],usageState:{chat:{...chat,outputSpeed:{...sample,accountQuota:pool}},__binding}};
  for (const client of [state, api]) {
    update(client, labels);
    const original = summary();
    const renderStatus = (phase:string, change:string | null, warm = false, thread = 'chat') => {
      const progress = {phase, change, warm, started:now, platform:'Antigravity', model:models[0].id};
      return update({...client,usageState:{...client.usageState,__acpProgress:{[thread]:progress}}},labels);
    };
    renderStatus('reviewFailed',null);
    assert.equal(summary(),'自动审批失败');
    renderStatus('reviewQuota',null);
    assert.equal(summary(),'审批已限额');
    update({...client,usageState:{...client.usageState,__acpProgress:{chat:{phase:'reviewQuota',retryAt:'22:23'}}}},labels);
    assert.equal(summary(),'审批已限额 · 22:23 后重试');
    renderStatus('platform','platform');
    assert.equal(summary(), 'WorkBuddy → Antigravity 0 秒');
    const metric = children[0];
    renderStatus('rebuilding','rebuilding');
    assert.equal(summary(), '重建会话 0 秒');
    renderStatus('reading','platform');
    assert.equal(summary(), 'WorkBuddy → Antigravity · 读取对话历史 0 秒');
    assert.equal(children[0],metric);
    for (const phase of ['starting','connecting','resuming','waiting']) {
      renderStatus(phase,'platform');
      assert.equal(children.length,1);
      assert.equal(children[0],metric);
      assert.match(summary(), /WorkBuddy → Antigravity/);
    }
    now += 2000;
    tick();
    assert.match(summary(), /2 秒$/);
    renderStatus('waiting','quota');
    assert.match(summary(), /额度不足/);
    renderStatus('starting','auth');
    assert.match(summary(), /授权失效/);
    renderStatus('connecting','switching');
    assert.match(summary(), /切换 Antigravity 账号/);
    assert.equal(renderStatus('unavailable','platform').runtimeHelp,false);
    assert.equal(summary(),'Antigravity 环境不可用 · 点击处理');
    assert.equal(host.attrs.get('data-cockpit-activity'),'help');
    (host as typeof host & {onclick:()=>void}).onclick();
    assert.equal(renderStatus('unavailable',null).runtimeHelp,true);
    assert.equal(renderStatus('unavailable',null).runtimeHelp,false);
    renderStatus('waiting',null,false,'other');
    assert.equal(summary(),original);
    renderStatus('waiting',null,true);
    assert.equal(summary(),original);
    now += 2000;
    tick();
    assert.equal(summary(),'等待 Antigravity 2 秒');
    update(client,labels);
    assert.equal(summary(),original);
    assert.equal(host.attrs.get('data-cockpit-activity'),'false');
    renderStatus('waiting',null);
    now += 10000;
    tick();
    assert.equal(summary(),original);
  }
  update({acpPools:[pool],usageState:{__binding}}, labels);
  assert.equal(summary(), '5h 95% · 周 32%');
});

test('desktop picker keeps declared audio independent of image input and both metadata shapes in sync', () => {
  const context = createContext({
    window: { electronBridge: { sendMessageFromView: (message: unknown) => message } },
    document: { querySelector: () => null },
  });
  runInContext(`
    const install = (${source('codex_app_injection_model_picker.js')});
    install({payload:{models:[
      {id:'audio-only',audio:true,vision:false}, {id:'both',audio:true,vision:true},
      {id:'off',audio:false,vision:true}, {id:'auto',vision:true}, {id:'unset'}
    ]}}, []);
  `, context);
  const models = runInContext(`JSON.parse('{"models":[{"slug":"off","display_name":"Off","input_modalities":["text","audio"]},{"slug":"auto","display_name":"Auto","inputModalities":["text","audio"]}]}').models`, context);
  const expected: Record<string,string[]> = {
    'audio-only':['text','audio'], both:['text','image','audio'], off:['text','image'],
    auto:['text','image','audio'], unset:['text'],
  };
  assert.equal(models.length, Object.keys(expected).length);
  for (const model of models) {
    assert.deepEqual([...model.input_modalities], expected[model.id]);
    assert.deepEqual([...model.inputModalities], expected[model.id]);
  }
});

test('DeepSeek keeps its native picker hook current when the model payload changes', () => {
  const context = createContext({
    window: { electronBridge: { sendMessageFromView: (message: unknown) => message } },
    document: { querySelector: () => null },
  });
  runInContext(`
    const install = (${source('codex_app_injection_model_picker.js')});
    const update = (model) => install({ payload: { models: [{id:model}], selectedModel:model } }, []);
    update('deepseek-old');
    const parse = JSON.parse;
    update('deepseek-new');
    update('deepseek-new');
    const rewrite = window.__cockpitCodexInjection.officialPickerHooks.rewriteOutgoing;
    for (const [method, id, expected] of [
      ['thread/resume', 'deepseek-old', 'deepseek-new'],
      ['thread/resume', 'external-model', 'external-model'],
      ['turn/start', 'deepseek-old', 'deepseek-old'],
      ['thread/resume', 'deepseek-new', 'deepseek-new'],
    ]) {
      const params = {model:id};
      rewrite(method, params);
      if (params.model !== expected) throw new Error(method + ' model mismatch');
      const bridge = window.electronBridge;
      const wrapped = bridge.sendMessageFromView({method, params:{model:id}});
      if (wrapped.params.model !== expected) throw new Error(method + ' bridge model mismatch');
      const request = bridge.sendMessageFromView({type:'request', request:{method,params:{model:id}}});
      if (request.request.params.model !== expected) throw new Error(method + ' request model mismatch');
    }
    if (parse !== JSON.parse) throw new Error('picker hook was installed twice');
  `, context);
  const models = runInContext(`JSON.parse('{"models":[{"slug":"deepseek-old","display_name":"Old"}]}').models`, context);
  assert.equal(models[0].id, 'deepseek-new');
});

test('Codex usage and standalone balance dismiss on outside press across reinjection and switching', () => {
  const listeners = new Set<(event: object) => void>();
  const window = {
    addEventListener(type: string, fn: (event: object) => void, capture: boolean) {
      if (type === 'pointerdown' && capture) listeners.add(fn);
    },
    removeEventListener(type: string, fn: (event: object) => void, capture: boolean) {
      if (type === 'pointerdown' && capture) listeners.delete(fn);
    },
    setInterval: () => 1, clearInterval() {},
    __cockpitCodexInjection: {} as Record<string, any>,
    __cockpitDeepSeekBalance: {} as Record<string, any>,
  };
  const footer = { style: {}, isConnected: true, focus: () => assert.fail('outside press should keep its own focus') };
  const document = {
    querySelectorAll: () => [],
    querySelector(selector: string) {
      if (selector === '[data-cockpit-quota-footer]') return footer;
      return selector.endsWith('-style]') ? {} : null;
    },
  };
  const context = {
    window, document, MutationObserver: class { observe() {} disconnect() {} },
    badgeLayout: runInNewContext(source('codex_app_injection_layout.js'), { window }),
    usageMetrics: runInNewContext(source('codex_app_injection_usage.js'), { document }),
    usageDialog: runInNewContext(source('codex_app_injection_dialog.js'), { window }),
    labels: {}, acpPools: [], footerActivity: runInNewContext(source('codex_app_injection_activity.js'), { document }),
    providerName: '', weeklyPercent: null, fiveHourPercent: null, refreshInProgress: false,
    handledRefreshToken: null, refreshError: null, usageState: {}, acpQuota: null, footerStyles: '', dialogStyles: '',
  };
  const press = (selector: string) => {
    const parent = { matches: (selectors: string) => selectors.split(/,\s*/).includes(selector) };
    for (const listener of listeners) listener({ composedPath: () => [{}, parent, document, window] });
  };
  const usage = source('codex_app_injection_statusline.js');
  const balance = balanceScript();
  for (const script of [usage, balance, usage]) {
    runInNewContext(script, context);
    runInNewContext(script, context);
    assert.equal(listeners.size, 1);
    const isUsage = script === usage;
    const root = isUsage ? window.__cockpitCodexInjection : window.__cockpitDeepSeekBalance;
    const open = isUsage ? 'quotaDetailsOpen' : 'detailsOpen';
    let renders = 0;
    root.render = () => { renders++; };
    root[open] = true;
    if (isUsage) root.dialogState = { pending: {}, picker: {} };
    press(isUsage ? '[data-cockpit-quota-details]' : '[data-cockpit-deepseek-balance-details]');
    press(isUsage ? '[data-cockpit-quota-footer]' : '[data-cockpit-deepseek-balance]');
    assert.equal(root[open], true);
    press('body');
    assert.equal(root[open], false);
    if (isUsage) {
      assert.equal(root.dialogState.pending, null);
      assert.equal(root.dialogState.picker, null);
    }
    press('body');
    assert.equal(renders, 1);
  }
});

test('WebSocket stage time is separate from total connection wait', () => {
  const render = runInNewContext(source('codex_app_injection_activity.js'), { Date: { now: () => 200_000 } });
  const labels = { reconnecting: 'Reconnecting', switchingExit: 'Changing route',
    seconds: '{{count}}s', waitTotal: 'Total {{count}}s' };
  const row = { phase: 'switchingExit', platform: 'Codex', started: 193_000, totalStarted: 10_000 };
  assert.equal(render(row, labels).value, '7s');
  assert.equal(render(row, labels).label, 'Changing route');
  assert.match(render(row, labels).hint, /Total 190s/);
  assert.equal(render({ ...row, phase: 'reconnecting' }, labels).label, 'Reconnecting');
});

test('Codex quota footer hover keeps surface-secondary override with theme-aware color-mix fallback', () => {
  // 校验胶囊 hover 规则保留 --color-token-main-surface-secondary 优先级（兼容 T3 Code / Antigravity），
  // 并在 Codex 宿主未定义该变量时通过 color-mix 跟随当前主题，避免回退到硬编码浅色 #fafafa。
  const footerCss = source('codex_app_injection_footer.css');
  const hoverMatch = footerCss.match(/\[data-cockpit-quota-footer\]:hover\{([^}]+)\}/);
  assert.ok(hoverMatch, 'expected [data-cockpit-quota-footer]:hover rule in footer CSS');
  const hoverDecl = hoverMatch[1];
  assert.doesNotMatch(hoverDecl, /#fafafa/i);
  assert.match(
    hoverDecl,
    /background:var\(--color-token-main-surface-secondary,\s*color-mix\(in srgb,\s*var\(--color-token-text-primary,\s*currentColor\)\s+8%,\s*var\(--color-token-main-surface-primary,\s*transparent\)\)\)/,
  );

  // 同时通过 statuslineFactory 实跑注入，确认生成的 style 节点文本包含修复后的 hover 样式。
  const styleNode = { textContent: '' };
  const window = {
    addEventListener() {}, removeEventListener() {},
    setInterval: () => 1, clearInterval() {},
    __cockpitCodexInjection: {} as Record<string, any>,
  };
  const document = {
    querySelectorAll: () => [],
    querySelector: (selector: string) => selector === '[data-cockpit-quota-style]' ? styleNode : null,
  };
  const update = runInNewContext(statuslineFactory(), {
    window, document, MutationObserver: class { observe() {} disconnect() {} },
  });
  update({ usageState: {}, acpPools: [] }, { usageLabels: {} });
  assert.ok(styleNode.textContent.includes(hoverMatch[0]));
  assert.doesNotMatch(styleNode.textContent, /\[data-cockpit-quota-footer\]:hover\{[^}]*#fafafa/i);
});
