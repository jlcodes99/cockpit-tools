import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { createContext, runInContext } from 'node:vm';

const script = readFileSync(new URL(
  '../../src-tauri/src/modules/codex_app_enhancements/service_tier_live.js', import.meta.url,
), 'utf8').replace('import(url)', 'loadEntry(url)');

const old = ['gAqY', 'cyhU', 'ipV4', 'eWgO', 'iU', 'M', 'U', 'W6'];
const repacked = ['a712', '1093', 'f$B', 'K34N', 'T', 'picker', 'x$', 'm'];
const entry = '10.ab123.js';

// Exercise the real resolver, including the factory -> shared import -> export relationships.
// Only these synthetic modules are evaluated, never an installed client or user credentials.
function fixture(names = repacked, hints = names.slice(0, 2)) {
  const [settings, picker, hook, limits, requestKey, pickerKey, hookKey, normalizeKey] = names;
  const runtime = { m: Object.create(null), c: Object.create(null) };
  const state = {
    nativeFast: true, apiKeyAuthVerified: true,
    rspackSpeedAssets: { entryScripts: [entry], liveTargets: hints },
  };
  let listener: Function;
  let reads = 0;
  let notices = 0;
  let native: object | null = null;
  const policy = { fast_mode: true, ultrafast_mode: true };
  const ctx = createContext({
    crypto, Symbol, queueMicrotask, setTimeout, clearTimeout, performance,
    __cockpitEnhancements: state,
    __cockpitServiceTierCaptured: () => notices++,
    location: new URL('app://-/index.html'),
    document: { readyState: 'complete', querySelector: () => true, scripts: [{ src: 'app://-/assets/' + entry }] },
    loadEntry: async () => ({ __webpack_require__: runtime }),
    addEventListener: (_: string, fn: Function) => { listener = fn; }, removeEventListener() {},
    electronBridge: { sendMessageFromView({ request }: any) {
      assert.equal(request.method, 'configRequirements/read');
      reads++;
      listener({ data: { hostId: 'local', type: 'mcp-response', message: {
        id: request.id, result: { requirements: { featureRequirements: policy } },
      } } });
    } },
    current: () => native,
  });
  ctx.window = ctx;
  function load(id: string, code: string) {
    const factory = runInContext('(function(m,out,load){' + code + '})', ctx);
    const mod = { exports: {} };
    runtime.m[id] = factory;
    factory(mod, mod.exports, (key: string) => runtime.c[key]?.exports);
    runtime.c[id] = mod;
  }
  load(limits, `out.${normalizeKey}=function(v){let r=v.requirements?.featureRequirements;
    return {fast:r?.fast_mode!==false,ultrafast:r?.ultrafast_mode!==false}}`);
  load(hook, `let f=load("${limits}");out.${hookKey}=function(p){
    let s=p.authMethod==="chatgpt"?(0,f.${normalizeKey})(p):current();
    return {serviceTierAccess:s,isLoading:!!p.isLoading}}`);
  load(settings, `let $settings=load("${hook}");out.bindRequest=h=>{$settings=h};out.${requestKey}=function(p){
    let{serviceTierAccess:a}=(0,$settings.${hookKey})(p);
    return {availableOptions:p.options,selectedServiceTier:p.selected,
      serviceTierForRequest:a?.[p.selected]?p.selected:null}}`);
  const menu = (dep: string) => `let ui=load("${dep}");out.bindMenu=h=>{ui=h};out.${pickerKey}=function(p){
    let{serviceTierAccess:b}=(0,ui.${hookKey})(p);
    return b!=null&&p.availableOptions.length>1}`;
  load(picker, menu(hook));
  runInContext(script, ctx);
  return { live: ctx.__cockpitServiceTierLive, ctx, runtime, load, menu, policy, state,
    reads: () => reads, notices: () => notices,
    setNative: (value: object) => { native = value; } };
}

for (const names of [old, repacked]) {
  test('identifies native picker and request hooks for build ' + names[1], async () => {
    const env = fixture(names);
    const { live, runtime, state } = env;
    const result = await live.prepare();
    assert.equal(result.state, 'ready');
    assert.deepEqual([...result.bindings], ['$settings', 'ui']);
    assert.equal(live.target(0), runtime.c[names[0]].exports[names[4]]);
    assert.equal(live.target(1), runtime.c[names[1]].exports[names[5]]);
    assert.equal(live.arm(), true);
    const original = runtime.c[names[2]].exports;
    const unrelated = {};
    assert.equal(live.capture(0, unrelated), unrelated);
    const adapted = live.capture(0, original);
    const read = (hostId = 'local', isLoading = false) =>
      adapted[names[6]]({ hostId, isLoading }).serviceTierAccess;
    assert.equal(read(), null);
    assert.equal(live.capture(1, original), adapted);
    await Promise.resolve();
    assert.equal(env.notices(), 1);
    assert.equal(read().fast, true);
    assert.equal(read().ultrafast, true);
    assert.equal(read('remote'), null);
    assert.equal(read('local', true), null);
    state.apiKeyAuthVerified = false;
    assert.equal(read(), null);
    state.apiKeyAuthVerified = true;
    const explicit = { fast: false, ultrafast: false };
    env.setNative(explicit);
    assert.equal(read(), explicit);
    assert.equal((await live.prepare()).state, 'active');
    assert.equal(env.reads(), 1);
  });
}

test('the native controls and same-thread requests follow each selection without changing other hosts', async () => {
  const { live, runtime, state } = fixture();
  const [settings, picker, hook] = repacked;
  const original = runtime.c[hook].exports;
  const p = { hostId: 'local', availableOptions: ['standard', 'fast', 'ultrafast'], selected: 'fast' };
  const selectedTier = () => live.target(0)(p).serviceTierForRequest;
  const visible = () => live.target(1)(p);
  assert.equal((await live.prepare()).state, 'ready');
  assert.equal(visible(), false);
  assert.equal(selectedTier(), null);
  assert.ok(live.arm());
  // Simulate the two imported bindings being assigned at function entry.
  runtime.c[picker].exports.bindMenu(live.capture(1, original));
  assert.equal(visible(), false);
  runtime.c[settings].exports.bindRequest(live.capture(0, original));
  assert.equal(visible(), true);
  const selections = ['fast', 'ultrafast', 'standard', 'fast'];
  assert.deepEqual(selections.map(tier => {
    p.selected = tier;
    return selectedTier();
  }), ['fast', 'ultrafast', null, 'fast']);
  p.availableOptions = ['standard'];
  assert.equal(visible(), false);
  state.nativeFast = false;
  assert.equal(selectedTier(), null);
});

test('rediscovers stale hints and preserves client policy', async () => {
  const env = fixture(repacked, old.slice(0, 2));
  env.policy.ultrafast_mode = false;
  assert.equal((await env.live.prepare()).state, 'ready');
  env.live.arm();
  const orig = env.runtime.c[repacked[2]].exports;
  env.live.capture(0, orig);
  const hook = env.live.capture(1, orig)[repacked[6]];
  assert.equal(hook({hostId:'local'}).serviceTierAccess.ultrafast, false);
});

test('unified desktop uses its local account RPC even when the legacy bridge is gone', async () => {
  const env = fixture();
  delete env.ctx.electronBridge;
  const calls: unknown[][] = [];
  let closed = 0;
  env.ctx.services = {
    appServerManagers: {
      openAccount(host: string) {
        return {
          async sendRequest(method: string, params: unknown, options: { timeoutMs: number }) {
            calls.push([host, method, params, options.timeoutMs]);
            return { requirements: { featureRequirements: { fast_mode: false } } };
          },
          [Symbol.dispose]() { closed++; },
        };
      },
    },
  };
  env.load('new-host', 'out.appServices=services;out.setAppServices=()=>{}');
  assert.equal((await env.live.prepare()).state, 'ready');
  assert.deepEqual(calls, [['local', 'configRequirements/read', undefined, 2000]]);
  assert.equal(closed, 1);
  assert.equal(env.reads(), 0);
  env.live.arm();
  const orig = env.runtime.c[repacked[2]].exports;
  env.live.capture(1, orig);
  const read = env.live.capture(0, orig)[repacked[6]];
  assert.equal(read({ hostId: 'local' }).serviceTierAccess.fast, false);
});

test('a failed or incomplete account RPC never implies a permissive policy', async () => {
  const env = fixture();
  let result: object | undefined;
  env.ctx.services = {
    appServerManagers: {
      openAccount: () => ({
        sendRequest() {
          if (!result) throw new Error('unavailable');
          return result;
        },
      }),
    },
  };
  env.load('other-id', 'out.appServices=services;out.setAppServices=()=>{}');
  assert.equal((await env.live.prepare()).state, 'requirements-unavailable');
  result = {};
  assert.equal((await env.live.prepare()).state, 'requirements-unavailable');
  result = { requirements: { featureRequirements: { fast_mode: false, ultrafast_mode: false } } };
  assert.notEqual((await env.live.prepare()).state, 'ready');
  assert.equal(env.live.arm(), false);
  result = { requirements: null };
  assert.equal((await env.live.prepare()).state, 'ready');
  assert.equal(env.reads(), 0);
});

test('a later lazy route can replace factories without changing the already evaluated closures', async () => {
  const { runtime, live } = fixture();
  const [settings, , hook] = repacked;
  // Rspack replaces the factory table entry on a later import, but returns the
  // original exports from its module cache. The aliases can now name other imports.
  for (const [id, alias] of [[settings, '$settings'], [hook, 'f']]) {
    const source = runtime.m[id].toString()
      .replace('let ' + alias + '=load', 'let ' + alias + '=load("other"),fresh=load')
      .replace('(0,' + alias + '.', '(0,fresh.');
    runtime.m[id] = runInContext('(' + source + ')', createContext({}));
  }
  const result = await live.prepare();
  assert.equal(result.state, 'ready');
  assert.deepEqual([...result.bindings], ['$settings', 'ui']);
});

test('waits for the actual lazy module without invoking unrelated exports', async () => {
  const env = fixture();
  const key = repacked[1];
  const mod = env.runtime.c[key];
  delete env.runtime.c[key];
  env.runtime.m.other = function unrelated() {};
  let touched = false;
  env.runtime.c.other = { exports: { get bad() { touched = true; throw Error('unrelated'); } } };
  assert.equal((await env.live.prepare()).state, 'modules-pending');
  env.runtime.c[key] = mod;
  assert.equal((await env.live.prepare()).state, 'ready');
  assert.equal(touched, false);
});

test('overlapping attempts share one policy read and release the lookup after a failure', async () => {
  const env = fixture();
  const bridge = env.ctx.electronBridge;
  const send = bridge.sendMessageFromView;
  let attempts = 0;
  bridge.sendMessageFromView = () => {
    attempts++;
    throw new Error('not ready');
  };
  const first = env.live.prepare();
  assert.equal(first, env.live.prepare());
  assert.equal((await first).state, 'requirements-unavailable');
  assert.equal(attempts, 1);
  bridge.sendMessageFromView = send;
  assert.equal((await env.live.prepare()).state, 'ready');
  assert.equal(env.reads(), 1);
});

test('mismatched imports, ambiguous native menus, denied policies and OAuth stay native', async () => {
  const env = fixture();
  env.load(repacked[1], env.menu('different'));
  assert.notEqual((await env.live.prepare()).state, 'ready');
  const duplicate = fixture(repacked, []);
  duplicate.load('other', duplicate.menu(repacked[2]));
  assert.equal((await duplicate.live.prepare()).state, 'ambiguous');
  for (const item of [env, duplicate]) {
    assert.equal(item.live.arm(), false);
    assert.equal(item.reads(), 0);
  }
  const denied = fixture();
  denied.policy.fast_mode = denied.policy.ultrafast_mode = false;
  assert.notEqual((await denied.live.prepare()).state, 'ready');
  assert.equal(denied.live.arm(), false);
  const oauth = fixture();
  oauth.state.apiKeyAuthVerified = false;
  assert.notEqual((await oauth.live.prepare()).state, 'ready');
  assert.equal(oauth.reads(), 0);
});

function loadDirectCalls(env: ReturnType<typeof fixture>, menuKey = repacked[6]) {
  const [settings, picker, hook, limits, requestKey, pickerKey, hookKey, normalizeKey] = repacked;
  env.load(hook, `let f=load("${limits}");const retry=()=>"retry";out.${hookKey}=function(p){
    let s=p.authMethod==="chatgpt"?f.${normalizeKey}(p):current();
    return {serviceTierAccess:s,isLoading:!!p.isLoading,retry}}`);
  env.load(settings, `let $settings=load("${hook}");out.bindRequest=h=>{$settings=h};out.${requestKey}=function(p){
    let{serviceTierAccess:a,retry:r}=$settings.${hookKey}(p);
    return {retry:r,availableOptions:p.availableOptions,selectedServiceTier:p.selected,
      serviceTierForRequest:a?.[p.selected]?p.selected:null}}`);
  env.load(picker, `let ui=load("${hook}");out.bindMenu=h=>{ui=h};out.${pickerKey}=function(p){
    let other=p.hostId, {serviceTierAccess:b,retry:t}=ui.${menuKey}(p);
    return typeof t==="function"&&other==="local"&&b!=null&&p.availableOptions.length>1}`);
  return env.runtime.c[hook].exports;
}

test('direct hook and policy calls keep options, retry and permissions working', async () => {
  const env = fixture();
  env.policy.ultrafast_mode = false;
  const original = loadDirectCalls(env);
  const ready = await env.live.prepare();
  assert.equal(ready.state, 'ready');
  assert.deepEqual([...ready.bindings], ['$settings', 'ui']);
  assert.equal(env.reads(), 1);
  assert.equal(env.live.arm(), true);
  const adapted = env.live.capture(0, original);
  env.runtime.c[repacked[0]].exports.bindRequest(adapted);
  assert.equal(env.live.capture(1, original), adapted);
  env.runtime.c[repacked[1]].exports.bindMenu(adapted);

  const p = { hostId: 'local', availableOptions: ['standard', 'fast', 'ultrafast'], selected: 'fast' };
  const request = () => env.live.target(0)(p);
  const visible = () => env.live.target(1)(p);
  assert.equal(request().retry, original[repacked[6]](p).retry);
  assert.equal(request().serviceTierForRequest, 'fast');
  assert.equal(visible(), true);
  p.selected = 'ultrafast';
  assert.equal(request().serviceTierForRequest, null);
  p.selected = 'fast';
  assert.equal(request().serviceTierForRequest, 'fast');
  env.state.nativeFast = false;
  assert.equal(request().serviceTierForRequest, null);
  assert.equal(visible(), false);
  env.state.nativeFast = true;
  p.availableOptions = ['standard'];
  assert.equal(visible(), false);
  p.availableOptions = ['standard', 'fast', 'ultrafast'];
  env.state.apiKeyAuthVerified = false;
  const denied = adapted[repacked[6]](p);
  assert.equal(denied.serviceTierAccess, null);
  assert.equal(denied.retry, original[repacked[6]](p).retry);
  assert.equal(request().serviceTierForRequest, null);
});

test('closures reading different hook keys stay native and never read the policy', async () => {
  const env = fixture(repacked, []);
  loadDirectCalls(env, 'y$');
  assert.equal((await env.live.prepare()).state, 'hook-mismatch');
  assert.equal(env.live.arm(), false);
  assert.equal(env.reads(), 0);
});

test('replaces a stale resolver on reconnect and reuses the current one', async () => {
  const env = fixture();
  loadDirectCalls(env);
  const previous = { resolverVersion: 3 };
  env.ctx.__cockpitServiceTierLive = previous;
  runInContext(script, env.ctx);
  const live = env.ctx.__cockpitServiceTierLive;
  assert.notEqual(live, previous);
  assert.equal((await live.prepare()).state, 'ready');
  runInContext(script, env.ctx);
  assert.equal(env.ctx.__cockpitServiceTierLive, live);
});

test('26.1215 speed menu reuses only the runtime in the split entry list', async () => {
  const { ctx, runtime, live } = fixture();
  const entry = 'app://-/assets/348410.00c1bec4ea.js';
  const imports: string[] = [];
  ctx.document.scripts = Array.from({ length: 23 }, (_, i) => ({ src: `app://-/assets/${i}.abc.js` }));
  ctx.loadEntry = async (url: string) => { imports.push(url); return { __webpack_require__: runtime }; };
  assert.equal((await live.prepare()).state, 'unsupported');
  ctx.document.scripts.push({ src: entry });
  assert.equal((await live.prepare()).state, 'ready');
  assert.deepEqual(imports, [entry]);
});
