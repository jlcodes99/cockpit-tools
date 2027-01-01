import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { createContext, runInContext } from 'node:vm';

const dir = new URL('../../src-tauri/src/modules/codex_app_enhancements/', import.meta.url);

function renderer(entry = 'app://-/assets/348410.4e0e650c98.js', service?: { apiKey: boolean; enabled?: boolean }) {
  const scripts = [{ src: entry, type: 'module' }];
  const imports: string[] = [];
  const state = { nativePredictions: service?.enabled ?? true, apiKeyAuthVerified: service?.apiKey ?? true,
    apiService: !!service, nativePredictionPatchState: 'pending' };
  const timers = new Map<number, () => Promise<void>>();
  let ticket = 0;
  async function tick() {
    const job = timers.entries().next().value;
    if (!job) return false;
    timers.delete(job[0]);
    await job[1]();
    return true;
  }
  const config = { flag: false, preference: true, auth: 'apikey' as string | null, mounted: false,
    account: undefined as unknown, accountReads: 0 };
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
  const calls: string[] = [];
  const manager = {
    getAuthMethod: () => config.auth,
    getAccount: () => { config.accountReads++; return config.account; },
    getFollowUpContext: () => ({ modelProvider: 'codex_local_access' }),
    getLatestTurnId: () => 'turn',
    getCachedConversationMetadata: () => ({ latestTurnId: 'turn', historyAttached: true }),
    subscribe: () => ({ [Symbol.dispose]() {} }),
    sendRequest(method: string) {
      calls.push(method);
      if (method === 'thread/resume') return {
        model: 'fixture', modelProvider: 'codex_local_access', thread: { id: 'thread', status: { type: 'idle' } },
      };
      if (method !== 'thread/sample') throw Error('Unexpected RPC');
      return Promise.resolve({ sourceTurnId: 'turn', responseId: 'sample', text: '{"suggestion":"Check results"}' });
    },
  };
  // Use synthetic factories so the resolver has to follow actual import and
  // export relationships. No installed client source is needed for this test.
  const sshHost = 'remote-ssh-discovered:example';
  const remoteCalls: string[] = [];
  const remote = { ...manager, getHostId: () => sshHost, sendRequest(method: string) {
    remoteCalls.push(method);
    return manager.sendRequest(method);
  } };
  const managers = { forHost: (host: string) => host === 'local' ? manager : host === sshHost ? remote : undefined };
  function managerForHost(client: any, host: string) {
    const local = managers.forHost(host);
    if (local) return local;
    if (!client.rpc) throw Error('AppServerManager RPC is unavailable for hostId: ' + host);
    const rpc = client.rpc.dup();
    rpc.onRpcBroken(() => {});
    return rpc;
  }
  const cached = {
    GaA7: { appServices: services }, Dgwo: { V: managerForHost }, OMIV: { J: flag },
    OWtl: { u: { id: 'root' } }, dlg1: { S: enabled },
    RxZZ: { C: (get: typeof scope.get, key: string) => get(key) }, B4HU: { W: () => ({ enabled: 'pref' }) },
  };
  const req = {
    j: entry.split('/').at(-1)?.split('.')[0],
    c: Object.fromEntries(Object.entries(cached).map(([id, exports]) => [id, { exports }])),
    m: {
      dlg1: Function('return function(e,t,n){var a=n("OWtl"),b=n("OMIV"),c=n("RxZZ"),d=n("B4HU"),f=n("GaA7");'
        + 'let k="cumberbatch-has-accepted-prediction-1",g=n.u(a.u,({get:x})=>x(b.J,"4290031608")&&c.C(x,d.W().enabled)&&null!=f.appServices.cumberbatch);'
        + 'n.d(t,{},{S:g})}')(),
      B4HU: () => 'composer-predictions-enabled',
      Dgwo: managerForHost,
    },
  };
  const portal = { isConnected: true, getAttribute: () => 'thread', closest: () => ({ contains: () => true, getClientRects: () => [{}] }) };
  const context = createContext({
    MutationObserver: class { observe() {} disconnect() {} },
    Map, Symbol, AbortController, DOMException,
    setTimeout(task: () => Promise<void>) { timers.set(++ticket, task); return ticket; },
    clearTimeout(id: number) { timers.delete(id); },
    __cockpitStartupPreload: { ok: false, reason: 'document-already-started' },
    __cockpitEnhancements: state,
    location: new URL('app://-/index.html'),
    document: {
      readyState: 'complete', scripts,
      body: {}, addEventListener() {}, removeEventListener() {},
      querySelectorAll: (selector: string) => selector.includes('data-above-composer') ? [portal]
        : selector.includes('data-app-action') ? [] : [{ content: "script-src 'self'" }],
      querySelector: () => config.mounted ? editor : null,
    },
    loadEntry(url: string) {
      imports.push(url);
      return url.includes('/' + req.j + '.') ? { __webpack_require__: req } : {};
    },
    addEventListener() {}, removeEventListener() {},
  });
  context.window = context.top = context;
  for (const name of ['predictions', 'predictions_live', 'service_rspack']) {
    const source = readFileSync(new URL(name + '.js', dir), 'utf8');
    runInContext(source.replaceAll('import(url)', 'loadEntry(url)'), context);
  }
  const verify = () => context.__cockpitServiceRspack.verifyRequestedDocument();
  const request = () => services.cumberbatch.requestUserMessagePrediction({
    hostId: 'local', threadId: 'thread', latestTurnId: 'turn', generationTrigger: 'live',
  });
  return { config, services, original, state, verify, scripts, imports, tick, calls, request, sshHost, remoteCalls, runtime: context.__cockpitNativePredictions.runtime };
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

test('resolves a renumbered runtime among 24 declared module scripts', async () => {
  const entry = 'app://-/assets/972604.00c1bec4ea.js';
  const env = renderer(entry);
  env.config.mounted = true;
  for (let i = 0; i < 23; i++) env.scripts.unshift({ type: 'module', src: `app://-/assets/${i}.abcdef.js` });
  assert.equal((await env.verify()).reason, 'native-predictions-live');
  assert.deepEqual(env.imports, env.scripts.map(script => script.src));
  assert.equal((await env.verify()).ok, true);
  assert.equal(env.imports.length, 24);
  assert.equal(env.runtime.status().ready, true);
  env.runtime.dispose();
});

test('a split manifest with a missing or ambiguous runtime never changes the service', async () => {
  const env = renderer();
  env.config.mounted = true;
  env.scripts.push({ type: 'module', src: 'app://-/assets/348410.abcdef.js' });
  for (let i = 0; i < 22; i++) env.scripts.push({ type: 'module', src: `app://-/assets/${i}.abcdef.js` });
  assert.equal((await env.verify()).ok, false);
  assert.equal(env.services.cumberbatch, env.original);
  env.scripts.splice(0, 2);
  assert.equal((await env.verify()).ok, false);
  assert.equal(env.runtime.status().ready, false);
  assert.equal(env.services.cumberbatch, env.original);
});

test('API Service with no OAuth recovers when the document started before the editor mounted', async () => {
  const env = renderer(undefined, { apiKey: true });
  assert.equal(await env.tick(), true);
  assert.equal(env.runtime.status().ready, false);
  env.config.mounted = true;
  assert.equal(await env.tick(), true);
  assert.equal(env.state.nativePredictionPatchState, 'active');
  assert.equal(env.runtime.status().ready, true);
  assert.equal((await env.verify()).ok, true);
  assert.equal((await env.request()).text, 'Check results');
  assert.deepEqual(env.calls, ['thread/resume', 'thread/sample']);
  assert.equal(await env.tick(), false);
  env.runtime.dispose();
  assert.equal(env.services.cumberbatch, env.original);
});

test('both API Service logins wait for matching local auth and respect the composer preference', async () => {
  for (const apiKey of [true, false]) {
    const env = renderer(undefined, { apiKey });
    env.config.mounted = true;
    env.config.auth = apiKey ? 'chatgpt' : 'apiKey';
    assert.equal((await env.verify()).reason, 'prediction-auth-mismatch');
    assert.equal(env.services.cumberbatch, env.original);
    env.config.auth = apiKey ? 'apiKey' : 'chatgpt';
    env.config.preference = false;
    assert.equal((await env.verify()).reason, 'native-predictions-live');
    assert.equal(await env.request(), null);
    assert.deepEqual(env.calls, []);
    env.runtime.dispose();
    assert.equal(await env.tick(), false);
  }
});

test('a disabled, detached or already preloaded API Service never installs a second adapter', async () => {
  const off = renderer(undefined, { apiKey: true, enabled: false });
  assert.equal(await off.tick(), false);
  assert.equal((await off.verify()).reason, 'disabled');
  for (const cause of ['disabled', 'detached', 'ready']) {
    const env = renderer(undefined, { apiKey: true });
    await env.tick();
    env.config.mounted = true;
    if (cause === 'disabled') env.state.nativePredictions = false;
    if (cause === 'detached') env.runtime.dispose();
    if (cause === 'ready') env.state.nativePredictionPatchState = 'active';
    await env.tick();
    assert.deepEqual(env.imports, []);
    assert.equal(env.services.cumberbatch, env.original);
    assert.equal(await env.tick(), false);
  }
});

test('a confirmed direct API without an OpenAI login attaches after a missed preload', async () => {
  const env = renderer();
  env.config.auth = null;
  env.config.account = { account: null, requiresOpenaiAuth: false };
  assert.equal(await env.tick(), true);
  assert.equal(env.config.accountReads, 0);
  env.config.mounted = true;
  assert.equal(await env.tick(), true);
  assert.equal(env.runtime.status().ready, true);
  assert.equal(env.state.nativePredictionPatchState, 'active');
  assert.equal((await env.request()).text, 'Check results');
  assert.deepEqual(env.calls, ['thread/resume', 'thread/sample']);
  assert.equal(await env.tick(), false);
  env.runtime.dispose();
});

test('missing or incompatible identity is distinct from an editor that is not mounted', async () => {
  for (const snapshot of [undefined, {}, { account: null, requiresOpenaiAuth: true },
    { account: { type: 'chatgpt' }, requiresOpenaiAuth: false }]) {
    const env = renderer();
    env.config.auth = null;
    env.config.account = snapshot;
    assert.equal((await env.verify()).reason, 'prediction-editor-pending');
    env.config.mounted = true;
    assert.match((await env.verify()).reason, /^prediction-auth-(unknown|mismatch)$/);
    assert.equal(env.runtime.status().ready, false);
    assert.equal(env.services.cumberbatch, env.original);
    assert.deepEqual(env.calls, []);
    env.runtime.dispose();
  }
});

test('null auth never grants a service, unverified profile, or a user-disabled prediction', async () => {
  for (const cause of ['service', 'unverified', 'disabled', 'preference']) {
    const env = renderer(undefined, cause === 'service' ? { apiKey: true } : undefined);
    env.config.auth = null;
    env.config.account = { account: null, requiresOpenaiAuth: false };
    env.config.mounted = true;
    if (cause === 'unverified') env.state.apiKeyAuthVerified = false;
    if (cause === 'disabled') env.state.nativePredictions = false;
    if (cause === 'preference') env.config.preference = false;
    await env.tick();
    if (cause === 'preference') {
      assert.equal(env.runtime.status().ready, true);
      assert.equal(await env.request(), null);
    } else {
      assert.equal(env.runtime.status().ready, false);
    }
    assert.deepEqual(env.calls, []);
    env.runtime.dispose();
  }
});

test('an account response arriving after detach cannot install a new adapter', async () => {
  const env = renderer();
  env.config.mounted = true;
  env.config.auth = null;
  const late = Promise.withResolvers<unknown>();
  env.config.account = late.promise;
  const pending = env.verify();
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(env.config.accountReads, 1);
  env.runtime.dispose();
  late.resolve({ account: null, requiresOpenaiAuth: false });
  await pending;
  assert.equal(env.services.cumberbatch, env.original);
  assert.equal(env.runtime.status().ready, false);
});

test('late SSH attach uses the target manager, including when the local login is ineligible', async () => {
  const env = renderer();
  Object.assign(env.state, { sshPredictions: true, localPredictions: false, apiKeyAuthVerified: false });
  env.config.mounted = true;
  env.config.auth = null;
  env.config.account = { account: null, requiresOpenaiAuth: false };
  assert.equal((await env.verify()).reason, 'native-predictions-live');
  assert.equal(await env.services.cumberbatch.isEnabledByRemoteConfig(), true);
  assert.equal(await env.request(), null);
  assert.deepEqual(env.calls, []);
  const suggestion = await env.services.cumberbatch.requestUserMessagePrediction({
    hostId: env.sshHost, threadId: 'thread', latestTurnId: 'turn', generationTrigger: 'catch_up',
  });
  assert.equal(suggestion?.hostKind, 'ssh');
  assert.equal(suggestion?.text, 'Check results');
  assert.deepEqual(env.remoteCalls, ['thread/resume', 'thread/sample']);
  env.runtime.dispose();
  assert.equal(env.services.cumberbatch, env.original);
});
