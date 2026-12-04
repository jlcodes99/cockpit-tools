import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { runInContext, createContext } from 'node:vm';

const runtimeDir = new URL('../../src-tauri/src/modules/codex_app_enhancements/', import.meta.url);
const entry = '123.abcdef.js';
const csp = "script-src 'self'";
const html = `<meta http-equiv="Content-Security-Policy" content="${csp}"><script type="module" src="/assets/${entry}"></script>`;

const chunkBodies = {
  100: `initial(module,t,n){
    var g=n("gate"),u=n("RxZZ"),i=n("eEqo"),s=n("services");
    t.enabled=e=>e(g.JW,"4290031608")&&(0,u.CN)(e,(0,i.W)().enabled)&&null!=s.appServices.cumberbatch;
  }`,
  200: `composer(module,t,n){
    var u=n("hooks"),C=n("scope"),j=n("chat"),a=n("services");
    t.render=function Composer({hostId:h,pluginHostId:p,roots:r}){let s=(0,u.gh)(C.PR),b=(0,u.Ul)(j.bz),g=(0,u.Ul)(j.Jn),y=a.appServices.cumberbatch;
      return {service:y,generationTrigger:"catch_up"};
    };
  }`,
  300: `Dgwo:(function(module,t,n){var m=n("manager");n.d(t,{},{V:function(s,h){return m.V(s,h)}})}),
  host(module,t,n){
    var f=n("gate"),a=n("services");
    t.run=async function(s,m,target,guard){let b=a.appServices?.cumberbatch;if(!(0,f.ie)(s,"4290031608"))return null;
      if(!(0,f.ie)(s,"4290031608"))throw Error("Cumberbatch background prediction did not finish");
      return b;
    };
  }`,
  400: `settings(module,t,n){
    var h=n("hooks"),O=n("scope"),f=n("gate"),a=n("services");
    t.read=function(){let s=(0,h.gh)(O.u);let g=(0,f.Zj)("4290031608"),y=a.appServices.cumberbatch;
      return {key:"cumberbatch-availability",gate:g,service:y};
    };
  }`,
};

type ResponseModule = { url: string; source: string };

function mockRenderer(apiKey: boolean, apiService: boolean, missingResponse = false) {
  const names = Object.keys(chunkBodies).map(id => `${id}.abcdef.js`);
  const chunks = new Map(Object.entries(chunkBodies).map(([id, body]) => [
    `app://-/assets/async/${id}.abcdef.js`,
    `export const __rspack_esm_ids=[${id}];export const __webpack_modules__={${body}};`,
  ]));
  const entrySource = 'r.u=e=>"assets/async/"+e+"."+({' +
    Object.keys(chunkBodies).map(id => `${id}:"abcdef"`).join(',') + '}[e])+".js";';
  let setting = true;
  let preferenceReads = 0;
  const scope = { get: (_signal: string, _gate: string) => false };
  const require = Object.assign((id: string) => ({
    gate: { JW: 'flag', ie: (s: typeof scope, gate: string) => s.get('flag', gate), Zj: () => false },
    services: { appServices: {} },
    RxZZ: { CN: (get: typeof scope.get, preference: string) => {
      preferenceReads++;
      return preference === 'preference' && get('setting', preference);
    } },
    eEqo: { W: () => ({ enabled: 'preference' }) },
    manager: { V: (s: typeof scope, host: string) => {
      assert.equal(s, scope);
      assert.equal(host, 'local');
      return { getAuthMethod: () => apiKey ? 'apiKey' : 'chatgpt' };
    } },
    hooks: { gh: () => scope, Ul: () => null },
    scope: {},
    chat: {},
  }[id]), { d: (target: object, _getters: object, values: object) => Object.assign(target, values) });
  scope.get = (signal: string, gate: string) => signal === 'setting' && gate === 'preference' && setting;

  const loaded: Record<string, any> = {};
  const responses = new Map<string, string>();
  const state = {
    nativePredictions: true,
    apiKeyAuthVerified: apiKey,
    apiService,
    owner: 'launch-owner',
    rspackSpeedAssets: { entryScripts: [entry], predictions: names },
  };
  const pageListeners = new Map<string, () => void>();
  const context = createContext({
    URL, AbortController, DOMException, setTimeout, clearTimeout,
    DOMParser: class {
      parseFromString(source: string) {
        assert.equal(source, html);
        return { querySelectorAll: () => [{ content: csp }] };
      }
    },
    Blob: class { constructor() { assert.fail('strict CSP path attempted to create a Blob'); } },
    addEventListener: (name: string, listener: () => void) => pageListeners.set(name, listener),
    __cockpitEnhancements: state,
  });
  context.window = context;
  for (const name of ['predictions.js', 'predictions_rspack.js', 'service_rspack.js']) {
    runInContext(readFileSync(new URL(name, runtimeDir), 'utf8'), context);
  }
  const read = (url: string) => {
    if (url.endsWith(entry)) return entrySource;
    const source = chunks.get(url);
    assert.ok(source, url);
    return source;
  };
  const load = async (url: string) => {
    const patched = !missingResponse || !url.endsWith('400.abcdef.js');
    const source = patched ? responses.get(url) : read(url);
    assert.ok(source);
    const factories = runInContext('(() => {' + source.replace(/export const/g, 'const') + '\nreturn __webpack_modules__})()', context);
    for (const [name, factory] of Object.entries(factories)) {
      const exports: Record<string, unknown> = {};
      (factory as (...args: unknown[]) => void)({}, exports, require);
      loaded[name] = exports;
    }
    return { __cockpitPredictionChunk: patched };
  };
  const preload = () => context.__cockpitServiceRspack.preload(html, read, (modules: ResponseModule[]) => {
    for (const { url, source } of modules) responses.set(url, source);
  }, load);
  const runtime = context.__cockpitNativePredictions.runtime;
  return {
    state, context, responses, loaded, runtime, preload, scope, pageListeners,
    setPreference: (value: boolean) => { setting = value; },
    preferenceReads: () => preferenceReads,
  };
}

for (const [label, apiKey, apiService] of [['API key', true, false], ['API Service', false, true]] as const) {
  test(`strict CSP activates native local predictions for ${label} and restores native gates after dispose`, async () => {
    const env = mockRenderer(apiKey, apiService);
    const result = env.preload();
    assert.equal(result.ok, true);
    assert.equal(result.reason, 'prediction-preloading');
    assert.equal(env.responses.size, 4);
    await new Promise<void>(resolve => setImmediate(resolve));
    assert.equal(env.context.__cockpitEnhancements.nativePredictionPatchState, 'active');
    assert.equal(env.runtime.status().ready, true);

    assert.equal(env.loaded.initial.enabled(env.scope.get), true);
    assert.equal(env.loaded.settings.read().gate, true);
    const proxy = env.loaded.composer.render({ hostId: 'local' }).service;
    assert.equal(env.loaded.settings.read().service, proxy);
    assert.equal(await env.loaded.host.run(env.scope, null, { hostId: 'local' }), proxy);
    assert.equal(await proxy.isEnabledByRemoteConfig(), true);
    assert.equal(env.loaded.composer.render({ hostId: 'remote' }).service, undefined);
    assert.equal(await env.loaded.host.run(env.scope, null, { hostId: 'remote' }), null);

    env.setPreference(false);
    assert.equal(env.loaded.initial.enabled(env.scope.get), false);
    const previousReads = env.preferenceReads();
    assert.equal(await proxy.requestUserMessagePrediction({
      hostId: 'local', threadId: 'thread', latestTurnId: 'turn', generationTrigger: 'catch_up',
    }), null);
    assert.ok(env.preferenceReads() > previousReads, 'the adapter consulted RxZZ and eEqo');
    env.setPreference(true);
    env.state.nativePredictions = false;
    env.pageListeners.get('pagehide')?.();
    assert.equal(env.runtime.status().ready, false);
    assert.equal(await proxy.isEnabledByRemoteConfig(), false);
    assert.equal(env.loaded.initial.enabled(env.scope.get), false);
    assert.equal(env.loaded.settings.read().gate, false);
    assert.equal(env.loaded.composer.render({ hostId: 'local' }).service, undefined);
  });
}

test('a missed same-origin response disables all prediction adapters', async () => {
  const env = mockRenderer(true, false, true);
  assert.equal(env.preload().ok, true);
  await new Promise<void>(resolve => setImmediate(resolve));
  assert.equal(env.context.__cockpitEnhancements.nativePredictionPatchState, 'unsupported');
  assert.equal(env.context.__cockpitEnhancements.nativePredictionPatchReason, 'prediction-chunk-response-missed');
  assert.equal(env.runtime.status().ready, false);
});

test('unverified ChatGPT does not publish scripts or use a local prediction adapter', () => {
  const env = mockRenderer(false, false);
  assert.equal(env.preload().ok, false);
  assert.equal(env.responses.size, 0);
  assert.equal(env.context.__cockpitEnhancements.nativePredictionPatchState, 'disabled');
});

test('an ownership change during preloading cannot activate a revoked adapter', async () => {
  const env = mockRenderer(true, false);
  assert.equal(env.preload().ok, true);
  env.runtime.dispose();
  env.context.__cockpitEnhancements = { ...env.state, owner: 'successor', nativePredictionPatchState: 'disabled' };
  await new Promise<void>(resolve => setImmediate(resolve));
  assert.equal(env.context.__cockpitEnhancements.nativePredictionPatchState, 'disabled');
  assert.equal(env.runtime.status().ready, false);
});

test('a different entry manifest cannot publish prediction chunks', () => {
  const env = mockRenderer(true, false);
  env.state.rspackSpeedAssets.entryScripts[0] = '456.abcdef.js';
  const result = env.preload();
  assert.equal(result.reason, 'prediction-assets-build-mismatch');
  assert.equal(env.responses.size, 0);
  assert.equal(env.runtime.status().ready, false);
});
