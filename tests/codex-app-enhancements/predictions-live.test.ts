import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { createContext, runInContext } from 'node:vm';

const dir = new URL('../../src-tauri/src/modules/codex_app_enhancements/', import.meta.url);

function renderer(entry = 'app://-/assets/348410.4e0e650c98.js') {
  const scripts = [{ src: entry }];
  const imports: string[] = [];
  const state = { nativePredictions: true, apiKeyAuthVerified: true, apiService: false };
  const config = { flag: false, preference: true, auth: 'apikey', mounted: false };
  const flag = { resolve() {} }, enabled = {};
  const scope = {
    chain: new Map([['root', {}]]), watch() {},
    get(key: unknown) {
      if (key === enabled) return config.flag && config.preference;
      if (key === flag) return config.flag;
      if (key === 'pref') return config.preference;
      throw Error('Unexpected signal');
    },
    set(key: unknown, id: string, value: boolean) {
      assert.equal(key, flag);
      assert.equal(id, '4290031608');
      config.flag = value;
    },
  };
  const editor = { isConnected: true, __reactFiber$test: { tag: 10, memoizedProps: { value: scope } } };
  const original = Object.assign(() => {}, { other: 42 });
  const services: any = { cumberbatch: original };
  const manager = { getAuthMethod: () => config.auth };
  const cached = {
    GaA7: { appServices: services }, Dgwo: { V: () => manager }, OMIV: { J: flag },
    OWtl: { u: { id: 'root' } }, dlg1: { S: enabled },
    RxZZ: { C: (get: typeof scope.get, key: string) => get(key) }, B4HU: { W: () => ({ enabled: 'pref' }) },
  };
  const req = {
    j: '348410', c: Object.fromEntries(Object.entries(cached).map(([id, exports]) => [id, { exports }])),
    m: { dlg1: '"4290031608" appServices.cumberbatch', B4HU: 'composer-predictions-enabled' },
  };
  const context = createContext({
    Map, Symbol, setTimeout, clearTimeout, AbortController, DOMException,
    __cockpitStartupPreload: { ok: false, reason: 'document-already-started' },
    __cockpitEnhancements: state,
    location: new URL('app://-/index.html'),
    document: {
      readyState: 'complete', scripts,
      querySelectorAll: () => [{ content: "script-src 'self'" }],
      querySelector: () => config.mounted ? editor : null,
    },
    loadEntry(url: string) { imports.push(url); assert.equal(url, entry); return { __webpack_require__: req }; },
    addEventListener() {}, removeEventListener() {},
  });
  context.window = context.top = context;
  for (const name of ['predictions', 'predictions_live', 'service_rspack']) {
    const source = readFileSync(new URL(name + '.js', dir), 'utf8');
    runInContext(source.replaceAll('import(url)', 'loadEntry(url)'), context);
  }
  const verify = () => context.__cockpitServiceRspack.verifyRequestedDocument();
  return { config, services, original, state, verify, scripts, imports, runtime: context.__cockpitNativePredictions.runtime };
}

test('late 26.1212 attach waits for the editor and restores the original service on detach', async () => {
  const env = renderer();
  assert.equal((await env.verify()).reason, 'prediction-editor-pending');
  assert.equal(env.runtime.status().ready, false);
  env.config.mounted = true;
  assert.equal((await env.verify()).reason, 'native-predictions-live');
  assert.equal(env.runtime.status().ready, true);
  assert.equal(env.config.flag, true);
  assert.equal(await env.services.cumberbatch.isEnabledByRemoteConfig(), true);
  assert.equal(env.services.cumberbatch.other, 42);
  env.runtime.dispose();
  assert.equal(env.config.flag, false);
  assert.equal(env.runtime.status().ready, false);
  assert.equal(env.services.cumberbatch, env.original);
});

test('late attach respects native preference, preexisting flag and account identity', async () => {
  const env = renderer();
  env.config.mounted = true;
  env.config.auth = 'chatgpt';
  assert.equal((await env.verify()).ok, false);
  assert.equal(env.services.cumberbatch, env.original);
  env.config.auth = 'apikey';
  env.config.preference = false;
  env.config.flag = true;
  assert.equal((await env.verify()).ok, true);
  assert.equal(env.config.preference, false);
  env.runtime.dispose();
  assert.equal(env.config.flag, true);
  assert.equal(env.services.cumberbatch, env.original);
});

test('26.1215 resolves just the runtime from 24 scripts, independent of the build hash', async () => {
  const entry = 'app://-/assets/348410.00c1bec4ea.js';
  const env = renderer(entry);
  env.config.mounted = true;
  for (let i = 0; i < 23; i++) env.scripts.unshift({ src: `app://-/assets/${i}.abcdef.js` });
  assert.equal((await env.verify()).reason, 'native-predictions-live');
  assert.deepEqual(env.imports, [entry]);
  assert.equal(env.runtime.status().ready, true);
  env.runtime.dispose();
});

test('a split manifest with a missing or ambiguous runtime never changes the service', async () => {
  const env = renderer();
  env.config.mounted = true;
  env.scripts.push({ src: 'app://-/assets/348410.abcdef.js' });
  for (let i = 0; i < 22; i++) env.scripts.push({ src: `app://-/assets/${i}.abcdef.js` });
  assert.equal((await env.verify()).ok, false);
  env.scripts.splice(0, 2);
  assert.equal((await env.verify()).ok, false);
  assert.deepEqual(env.imports, []);
  assert.equal(env.services.cumberbatch, env.original);
});
