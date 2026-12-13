import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import antigravityTierBadge from '../src/utils/antigravityTier.mjs';
import { runInNewContext } from 'node:vm';

const labels = {
  platform: 'WorkBuddy', credits: '积分', aiCredits: 'AI 积分', quotaTitle: '额度', missing: '—',
  fiveHour: '5h', weekly: '周', weeklyRemaining: '周剩余', unknownPlan: '未知', accountMismatch: '账号不匹配',
};
const read = (file: string) => readFileSync(new URL('../src-tauri/src/modules/' + file, import.meta.url), 'utf8');
const selection = runInNewContext(read('t3code_app_injection_selection.js'), { labels });
// Codex builds the selection module before it receives the locale for each render.
const codexSelection = runInNewContext(read('t3code_app_injection_selection.js'));
const adapt = runInNewContext(read('codex_app_injection_acp.js'));
const formatContextUsage = runInNewContext(read('composer_context_usage.js'));

test('ACP context uses the active model and a separate window from account credits', () => {
  for (const driver of ['workbuddy', 'antigravity']) {
    const binding = {
      driver, locale: 'en-US', models: [{ id: 'model-id', name: 'Example' }],
      source: driver === 'workbuddy'
        ? { windows: [{ id: 'credits', remainingAmount: 77 }] }
        : { credits: 77 },
      fallbackWindow: 272000,
    };
    const text = { ...labels, context: 'Context', contextWindowPending: 'Pending', token: 'tokens', noData: 'Unavailable' };
    const render = (model: string, context: object) =>
      adapt(binding, 'Example High', codexSelection, text, { model, context }, formatContextUsage);
    const result = render('model-id', { usedTokens: 152, maxTokens: 2000 });
    assert.equal(result.context.value, '8%');
    assert.equal(result.context.amount, '152 / 2,000');
    assert.equal(result.fields[0].value, driver === 'workbuddy' ? '77' : '—');
    assert.equal(render('other', { usedTokens: 152, maxTokens: 2000 }).context.percent, null);
    assert.equal(render('model-id', {}).context.percent, null);
    assert.equal(render('model-id', { usedTokens: 0, maxTokens: 2000 }).context.value, '0%');
    const pending = render('model-id', { usedTokens: 136000 }).context;
    assert.equal(pending.percent, null);
    assert.equal(pending.value, 'Pending');
    assert.ok(pending.amount.includes('136,000'));
    assert.ok(!pending.amount.includes('272,000'));
    assert.equal(render('model-id', { usedTokens: 136000, maxTokens: 272000 }).context.value, '50%');
    assert.equal(render('model-id', { usedTokens: 100, maxTokens: 2000, estimated: true }).context.amount, '≈ 100 / 2,000');
  }
});
function quota(driver: string, model: string, source: object | null) {
  const models = [
    { id: 'gemini-4-neon', name: 'Gemini 4 Neon' },
    { id: 'gemini-pro-orchestrator-carbon', name: 'Orchestrator (Carbon)' },
    { id: 'claude-sonnet', name: 'Claude Sonnet' },
  ];
  return adapt({ driver, models, source, locale: 'en-US' }, model, codexSelection, { ...labels, platform: driver });
}

test('WorkBuddy keeps the same credit balance across model providers, including zero', () => {
  for (const model of ['DeepSeek-V4.1-Flash 高', 'workbuddy/gpt-5', 'Grok', 'hy4std']) {
    const source = { name: 'wb', plan: 'FREE', windows: [{ id: 'credits', remainingAmount: 7500.42 }] };
    const result = quota('workbuddy', model, source);
    assert.equal(result.fields[0].label, '积分');
    assert.equal(result.fields[0].value, '7,500.42');
    assert.equal(result.direct.plan, 'FREE');
    assert.equal(result.direct.account, 'workbuddy · wb');
    assert.equal(result.direct.windows[0].amount, '7,500.42');
  }
  assert.equal(quota('workbuddy', 'DeepSeek', { windows: [{ id: 'credits', remainingAmount: 0 }] }).fields[0].value, '0');
  assert.equal(quota('workbuddy', 'DeepSeek', null).fields[0].value, '—');
});

test('Antigravity follows the selected model, exposes reset times and keeps AI credits separate', () => {
  const source = {
    name: 'ag', plan: 'g1-pro-tier', credits: 12.25,
    windows: [
      { id: 'gemini:5h', remainingPercent: 0, resetTime: '2028-01-01T02:00:00Z' },
      { id: 'gemini:weekly', remainingPercent: 74 },
      { id: 'claude:weekly', remainingPercent: 85 },
      { id: 'gemini-carbon-wtu-weekly', remainingPercent: 23 },
    ],
  };
  const neon = quota('antigravity', 'Gemini 4 Neon 高', source);
  assert.equal(neon.direct.model, 'Gemini 4 Neon');
  assert.equal(neon.fields.map((item: any) => item.label + ' ' + item.value).join(' · '), '5h 0% · 周 74%');
  assert.ok(neon.direct.windows[0].resetTitle);
  assert.equal(neon.direct.balances[0].value, '12.25');
  assert.equal(quota('antigravity', 'Orchestrator (Carbon) 中', source).fields[0].value, '23%');
  assert.equal(quota('antigravity', 'antigravity/claude-sonnet', source).fields[0].value, '85%');
  assert.equal(quota('antigravity', 'new-model', { windows: source.windows }).fields[0].value, '—');
  const missing = quota('antigravity', 'new-model', { credits: 0 });
  assert.equal(missing.fields[0].value, '—');
  assert.equal(missing.direct.balances[0].value, '0');
  const unscoped = quota('antigravity', 'Gemini 4 Neon', { windows: [{id:'gemini-4-neon', remainingPercent:66}] });
  assert.equal(unscoped.fields[0].value, '—');
  assert.equal(unscoped.direct.windows[0].remainingPercent, 66);
});

test('Antigravity honors model membership reported in quota groups', () => {
  const source = {
    windows: [{ id: 'gemini:weekly', remainingPercent: 72 }],
    groups: [{ id: 'specific', name: 'Model group', models: ['gemini-4-neon'],
      windows: [{ id: 'specific:weekly', period: 'weekly', percentage: 12 }] }],
  };
  const result = quota('antigravity', 'antigravity/gemini-4-neon', source);
  assert.equal(result.fields[0].value, '12%');
  assert.equal(result.fields[0].label, '周');
  const windows = selection.relevantWindows(source.windows, {driver:'antigravity', model:'gemini-4-neon'}, source.groups);
  assert.equal(selection.capsuleWindows({windows}, 'zh-CN')[0].text, '周 12%');
});

test('the Codex footer measures the available gap beside long model names', () => {
  const layout = runInNewContext(read('codex_app_injection_layout.js'));
  const place = (width: number) => layout.findPlacement(
    { left: 0, right: 600 }, { top: 480, right: 100, height: 32 },
    [{ top: 480, bottom: 512, left: 245, right: 590 }], { width, height: 28 }, { width: 620, height: 600 },
  );
  assert.equal(place(180), null);
  assert.equal(place(90).left, 172.5);
});

test('long progress text fits the free gap and releases the width when quotas return', () => {
  const layout = runInNewContext(read('codex_app_injection_layout.js'), {
    window:{innerWidth:620, innerHeight:600}, getComputedStyle:()=>({}),
  });
  const rect = (left:number, right:number) => ({
    getClientRects:()=>[{}],
    getBoundingClientRect:()=>({left,right,width:right-left,height:32,top:480,bottom:512}),
  });
  const model = {...rect(245,590),closest:()=>null,matches:()=>true};
  const footer = {...rect(0,600),querySelectorAll:()=>[model],hasAttribute:()=>false};
  const permissions = rect(0,100);
  const host = {style:{maxWidth:'',display:''},getBoundingClientRect:()=>({width:520,height:28})};
  assert.equal(layout.place({},host,footer,permissions,true).left,172.5);
  assert.equal(host.style.maxWidth,'129px');
  assert.equal(layout.place({},host,footer,permissions),null);
  assert.equal(host.style.maxWidth,'');
  assert.equal(host.style.display,'none');
  host.getBoundingClientRect = () => ({width:92,height:28});
  assert.equal(layout.place({},host,footer,permissions).left,172.5);
  assert.equal(host.style.display,'flex');
  footer.hasAttribute = () => true;
  assert.equal(layout.place({},host,footer,permissions,true),null);
  assert.equal(host.style.display,'none');
});

const poolFixtures = [
  {driver: 'antigravity', name: 'Antigravity', count: 3, available: 2, abnormal: 0, cooling: 1,
    plans: { 'g1-pro-tier': 2, 'g1-ultra-lite-tier': 1 }, reported: 0, windows: [
      {id: 'gemini-5h', remainingPercent: 65, label: 'Gemini', count: 3, resetTime:'2027-04-02T10:00:00Z'},
      {id: '3p-weekly', remainingPercent: 12, label: 'Claude', count: 2},
    ]},
  {driver: 'workbuddy', name: 'WorkBuddy', count: 2, available: 2, abnormal: 0, cooling: 0,
    plans: { FREE: 2 }, credits: 15517.83001, reported: 2, windows: []},
];

function poolDialog(mixed: boolean, pools: unknown[] = poolFixtures) {
  const dialog = runInNewContext(read('codex_app_injection_dialog.js'), {
    acpPools: pools, quotaSelection: selection, antigravityTierBadge, document: {activeElement: null},
    accountCount: mixed ? 1 : 0, availableAccountCount: 1, abnormalAccountCount: 0, cooldownAccountCount: 0,
    closeLabel: 'Close', missingLabel: '—', quotaOverviewLabel: 'Quota', quotaEmptyLabel: 'Empty',
    accountPoolLabel: 'Accounts', planLabel: 'Plan', weeklyLabel: 'Week', fiveHourLabel: '5h',
    plans: mixed ? [{plan:'team', count:1, fiveHourRemainingPercent:100}] : [],
    usageLabels: {...labels, accountPool:'Account Pool', poolAverage:'Average {{value}}%', nextReset:'Next reset', recentAccount:'Recent',
      available:'Available',issues:'Abnormal',cooling:'Cooling',averageRemaining:'Average remaining',model:'Model'},
  });
  const details = {innerHTML:'', querySelector:()=>null, querySelectorAll:()=>[], contains:()=>false};
  const root = {threadId:'chat', usageState:{}, dialogState:{threadId:'chat', binding:null, tab:'overview',
    session:{accountPlatform:'WorkBuddy', accountDisplayName:'<latest>'}}};
  dialog.render(root, details, {badgeKind:'antigravity',locale:'en-US'});
  return {dialog, html:details.innerHTML, root, details};
}

test('T3 Code and Codex ACP use the same Antigravity plan badges on direct accounts', () => {
  const {dialog, root, details} = poolDialog(false, []);
  const driver = 'antigravity';
  const email = 'ag@example.test';
  const current = {driver, environmentId:'local', instanceId:'ag', snapshot:{auth:{email}, badgeLabel:'g1-ultra-lite-tier'}};
  const instance = {driver, instanceId:'ag', boundAccountId:'ag-1', boundAccountEmail:email, boundAccountPlan:''};
  const state = {environmentId:'local', workspace:{providerInstances:[instance]}};
  for (const plan of ['g1-ultra-lite-tier', 'g1-ultra-tier', 'gcp-ge-edu-pro-tier', 'ge-business-tier', 'UNKNOWN']) {
    const direct = quota(driver, 'Gemini 4 Neon', {name:email, plan}).direct;
    const expected = dialog.accountBadge(direct.plan, driver);
    instance.boundAccountPlan = plan;
    const native = {...current, snapshot:{auth:{email}, badgeLabel:plan}};
    for (const source of [selection.quotaSource(state, current), selection.quotaSource({}, native)]) {
      const accountBadge = selection.accountBadge(source, current, dialog, 'mono');
      assert.equal(accountBadge, expected, plan);
      dialog.render(root, details, {badgeKind:driver, direct, accountBadge});
      assert.ok(details.innerHTML.includes(expected), plan);
    }
  }
  instance.boundAccountEmail = 'different@example.test';
  assert.equal(selection.accountBadge(selection.quotaSource(state, current), current, dialog), '');
});

test('T3 Code keeps Codex plan variants and the chosen badge style', () => {
  const {dialog} = poolDialog(false, []);
  const instance = {boundAccountId:'codex', boundAccountPlan:'PRO', boundAccountPlanBadgeKind:'pro-100'};
  const badge = selection.accountBadge({instance}, {driver:'codex'}, dialog, 'outline');
  assert.match(badge, /codex-pro-lite t3-plan-outline.*>PRO 100</);
  const viaCodex = { ...instance, boundAccountPlan:'G1-ULTRA-LITE-TIER', boundAccountPlanBadgeKind:'antigravity' };
  assert.equal(selection.accountBadge({instance:viaCodex}, {driver:'codex'}, dialog, 'outline'),
    dialog.accountBadge(viaCodex.boundAccountPlan, 'antigravity'));
});

test('mixed pool keeps ChatGPT counts separate and shows platform quotas and the latest source', () => {
  const {html,dialog} = poolDialog(true);
  for (const expected of ['TEAM','1/1','WorkBuddy','2/2','Antigravity','2/3','15,517.83','Average 65%','PRO','ULTRA 5X',
    'WorkBuddy · &lt;latest&gt;']) assert.ok(html.includes(expected),expected);
  assert.doesNotMatch(html,/UNKNOWN|1\/6|<latest>|Invalid Date/);
  assert.equal(dialog.platformKind('workbuddy/deepseek-v4.1-flash'), 'workbuddy');
  assert.equal(dialog.platformKind('WorkBuddy · DeepSeek-V4.1-Flash'), 'workbuddy');
  assert.equal(dialog.platformKind('personal/antigravity/gemini-4-neon'), 'antigravity');
  assert.equal(dialog.platformKind('deepseek-v4.1-flash'), null);
  assert.equal(dialog.poolFields('workbuddy','workbuddy/deepseek-v4.1-flash','en-US')[0].value, '15,517.83');
  assert.equal(dialog.poolFields('workbuddy','workbuddy/deepseek-v4.1-flash','en-US')[0].label,'Account Pool · AI 积分');
  assert.equal(dialog.poolFields('antigravity','Antigravity · Gemini 4 Neon','en-US')[0].value,'Average 65%');
  assert.equal(dialog.poolFields('antigravity','antigravity/claude-sonnet-5-5','en-US')[0].value,'Average 12% (2/3)');
});

test('platform-only pools keep a reported zero distinct from missing quota', () => {
  const {html,dialog} = poolDialog(false, [{...poolFixtures[1], credits:0,reported:1}]);
  assert.match(html,/WorkBuddy/);
  assert.match(html,/0 \(1\/2\)/);
  assert.doesNotMatch(html,/ChatGPT|Empty|UNKNOWN/);
  assert.equal(dialog.poolFields('antigravity','antigravity/gemini-4-neon','en-US')[0].unknown,true);
});

test('Codex pool footer matches the active model and leaves credits in the overview', () => {
  const windows = ['gemini-4-neon', 'gemini-4-carbon'].flatMap((model, index) =>
    ['weekly','5h'].map(period => ({id:model + ':' + period, remainingPercent:period === '5h' ? 100 : 8 + index,
      count:1, group:{id:model, name:model, models:[model], period}})));
  const {dialog, html} = poolDialog(true,[{...poolFixtures[0], windows, credits:42, reported:3}]);
  const footer = (model: string) => dialog.poolFields('antigravity', model, 'en-US', true)
    .map((item: any) => item.label + ' ' + item.value).join(' · ');
  assert.equal(footer('Antigravity · Gemini 4 Neon 极高'), '5h Average 100% (1/3) · Week Average 8% (1/3)');
  assert.equal(footer('antigravity/gemini-4-carbon'), '5h Average 100% (1/3) · Week Average 9% (1/3)');
  assert.match(html,/AI 积分 42/);
});

test('quota overview pairs distinct windows by group ID and keeps coverage separate from availability', () => {
  const windows = [
    {id:'g1:weekly',remainingPercent:13,count:3,group:{id:'g1',name:'Gemini Models',period:'weekly'}},
    {id:'g2:5h',remainingPercent:97,count:3,group:{id:'g2',name:'Claude and GPT models',period:'5h'}},
    {id:'g1:5h',remainingPercent:100,count:2,resetTime:'2028-01-01T10:00:00Z',group:{id:'g1',name:'Gemini Models',period:'5h'}},
    {id:'older',label:'Other model',remainingPercent:0,count:3},
  ];
  const pool = {...poolFixtures[0], available:3,cooling:0,credits:0,reported:3,windows};
  const {html, dialog} = poolDialog(true,[pool]);
  const visible = html.replace(/<[^>]*>/g,' ');
  assert.doesNotMatch(visible,/g1-pro-tier|g1-ultra-lite-tier|Cooling|Abnormal/);
  assert.match(visible,/PRO\s+× 2.*ULTRA 5X\s+× 1/);
  assert.match(visible,/Gemini Models\s+100%\s+\(2\/3\).*13%/);
  assert.equal(visible.split('Gemini Models').length, 2);
  assert.match(visible,/Claude and GPT models\s+97%\s+—/);
  assert.match(visible,/Other model\s+0%/);
  assert.match(visible,/3\/3/);
  assert.match(html,/data-value="antigravity" aria-expanded="true"/);
  assert.match(html,/data-value="codex" aria-expanded="false"/);
  assert.match(html,/<time>[^<]+<\/time>/);
  assert.match(dialog.accountBadge('g1-ultra-tier','antigravity'),/>ULTRA 20X</);
  assert.match(dialog.accountBadge('new-tier','antigravity'),/>new-tier</);
  assert.match(dialog.accountBadge('g1-pro-tier','workbuddy'),/>g1-pro-tier</);
});
