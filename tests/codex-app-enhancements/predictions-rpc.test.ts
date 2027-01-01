import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { runInNewContext } from 'node:vm';

const source = readFileSync(new URL(
  '../../src-tauri/src/modules/codex_app_enhancements/predictions.js', import.meta.url,
), 'utf8');
const target = { hostId: 'local', threadId: 'thread', latestTurnId: 'turn', generationTrigger: 'live' };
const result = { responseId: 'response', sourceTurnId: 'turn', text: '{"suggestion":"Show the diff"}' };

function renderer(sampleViaManager = true, ssh = false) {
  const calls: { method: string; params: any; options: any }[] = [];
  const bridge: any[] = [];
  const sample = Promise.withResolvers<typeof result>();
  let released = 0;
  let notify: (message: unknown) => void;
  let receive: (event: unknown) => void;
  const state = { auth: 'apikey' as string | null, provider: 'custom', enabled: true, attached: true };
  const manager = {
    getHostId: () => target.hostId,
    getAuthMethod: () => state.auth,
    getAccount: () => ({ account: null, requiresOpenaiAuth: false }),
    getFollowUpContext: () => ({ modelProvider: state.provider }),
    getLatestTurnId: () => target.latestTurnId,
    getCachedConversationMetadata: () => ({ latestTurnId: target.latestTurnId, historyAttached: state.attached }),
    subscribe(spec: any) {
      if (spec.type === 'notification') notify = spec.listener;
      return { [Symbol.dispose]() {} };
    },
    sendRequest(method: string, params: any, options: any) {
      calls.push({ method, params, options });
      if (method === 'thread/resume') return {
        model: 'current-model', modelProvider: state.provider,
        thread: { id: target.threadId, status: { type: 'idle' } },
      };
      if (method !== 'thread/sample' || 'requestId' in options) throw Error('Unexpected manager request');
      return Object.assign(sample.promise, { [Symbol.dispose]() { released++; } });
    },
  };
  const config = { nativePredictions: true, apiKeyAuthVerified: true, apiService: false, sshPredictions: ssh };
  const active = { host: '', thread: 'thread', observer: undefined as ((records: { type: string }[]) => void) | undefined };
  const anchor = {
    isConnected: true, contains: () => true, getClientRects: () => [{}],
    getAttribute: (name: string) => name === 'data-above-composer-conversation-id' ? active.thread : active.host,
    closest: () => anchor,
  };
  const document = {
    visibilityState: 'visible', body: {}, addEventListener() {}, removeEventListener() {},
    querySelectorAll: (selector: string) => selector.includes('data-above-composer-conversation-id')
      || selector.includes('data-app-action-sidebar-thread-selected') ? [anchor] : [],
  };
  const window: any = {
    __cockpitEnhancements: config, document,
    MutationObserver: class {
      constructor(callback: (records: { type: string }[]) => void) { active.observer = callback; }
      observe() {}
      disconnect() { active.observer = undefined; }
    },
    crypto: { randomUUID: () => 'sample' },
    addEventListener: (_name: string, fn: typeof receive) => { receive = fn; },
    removeEventListener() {},
    electronBridge: { sendMessageFromView(message: any) {
      bridge.push(message);
      if (sampleViaManager) throw Error('Legacy IPC unsupported');
      receive({ data: { type: 'mcp-response', hostId: 'local', message: { id: message.request.id, result } } });
    } },
  };
  runInNewContext(source, { window, Symbol, DOMException, AbortController, setTimeout, clearTimeout });
  const api = window.__cockpitNativePredictions;
  const managers = new Map([['local', manager]]);
  api.runtime.register({ managerForHost: (_: unknown, id: string) => managers.get(id),
    nativeEnabled: () => state.enabled, sampleViaManager });
  api.setReady(true);
  const service = api.runtime.serviceFor({}, 'local');
  const request = (overrides = {}) => service.requestUserMessagePrediction({ ...target, ...overrides });
  const requestHost = (hostId: string, threadId = 'thread') => api.runtime.serviceFor({}, hostId)
    .requestUserMessagePrediction({ ...target, hostId, threadId });
  return { window, request, calls, bridge, config, state, sample, managers, manager, active, requestHost,
    runtime: api.runtime, released: () => released,
    notify: (message: unknown) => notify(message) };
}

test('unified desktop uses the manager once for concurrent live and catch-up samples', async () => {
  const env = renderer();
  const pending = env.request();
  assert.equal(env.request({ generationTrigger: 'catch_up' }), pending);
  env.sample.resolve(result);
  assert.equal((await pending).text, 'Show the diff');
  assert.equal((await env.request()).responseId, result.responseId);
  assert.deepEqual(env.calls.map(call => call.method), ['thread/resume', 'thread/sample']);
  const { params, options } = env.calls[1];
  assert.equal(params.threadId, target.threadId);
  assert.equal(params.expectedTurnId, target.latestTurnId);
  assert.equal(params.disableMcp, true);
  assert.equal(params.turnTrigger, 'composer_predictions');
  assert.equal(params.threadSource, 'composer_predictions');
  assert.equal(options.coalesce, false);
  assert.equal(options.priority, 'background');
  assert.equal('requestId' in options, false);
  assert.equal(env.released(), 1);
  assert.equal(env.bridge.length, 0);
});

test('a new turn releases the pending RPC, discards late results and sends no guessed cancellation ID', async () => {
  const env = renderer();
  const pending = env.request();
  await new Promise<void>(resolve => setImmediate(resolve));
  assert.equal(env.calls.at(-1)?.method, 'thread/sample');
  env.notify({ method: 'turn/started', params: { threadId: 'other' } });
  assert.equal(env.released(), 0);
  env.notify({ method: 'turn/started', params: { threadId: target.threadId } });
  assert.equal(await pending, null);
  env.sample.resolve(result);
  assert.equal(env.released(), 1);
  assert.equal(env.runtime.status().completed, 0);
  assert.equal(env.runtime.status().inFlight, 0);
  assert.deepEqual(env.calls.map(call => call.method), ['thread/resume', 'thread/sample']);
  assert.equal(env.bridge.length, 0);
});

test('a failed manager sample never retries using the bridge or on refocus', async () => {
  const env = renderer();
  const pending = env.request();
  await new Promise<void>(resolve => setImmediate(resolve));
  env.sample.reject(Error('Unavailable'));
  assert.equal(await pending, null);
  assert.equal(await env.request(), null);
  assert.equal(env.calls.length, 2);
  assert.equal(env.released(), 1);
  assert.equal(env.bridge.length, 0);
});

test('manager transport respects native preference, local history and API route checks', async () => {
  const env = renderer();
  assert.equal(await env.request({ hostId: 'remote' }), null);
  env.state.enabled = false;
  assert.equal(await env.request(), null);
  env.state.enabled = true;
  env.state.attached = false;
  assert.equal(await env.request(), null);
  env.state.attached = true;
  env.state.auth = 'chatgpt';
  assert.equal(await env.request(), null);
  assert.equal(env.calls.length, 0);
  env.config.apiService = true;
  env.config.apiKeyAuthVerified = false;
  assert.equal(await env.request(), null);
  assert.deepEqual(env.calls.map(call => call.method), ['thread/resume']);
  assert.equal(env.bridge.length, 0);
});

test('legacy registration still obtains the response from Electron IPC', async () => {
  const env = renderer(false);
  assert.equal((await env.request()).text, 'Show the diff');
  assert.deepEqual(env.calls.map(call => call.method), ['thread/resume']);
  assert.equal(env.bridge.length, 1);
  assert.equal(env.bridge[0].request.method, 'thread/sample');
});

test('runtime disposal revokes live page hooks and cancels the current RPC', async () => {
  const env = renderer();
  let restored = false;
  env.window.__cockpitLivePredictions = { dispose() { restored = true; } };
  const pending = env.request();
  await new Promise<void>(resolve => setImmediate(resolve));
  env.runtime.dispose();
  assert.equal(restored, true);
  assert.equal(env.runtime.status().ready, false);
  assert.equal(await pending, null);
  assert.equal(env.released(), 1);
});

const sshA = 'remote-ssh-discovered:linux-a';
const sshB = 'remote-ssh-codex-managed:linux-b';

function sshRenderer(hostId = sshA) {
  const env = renderer(true, true);
  // SSH uses the remote manager even with no local API identity.
  env.config.apiKeyAuthVerified = false;
  env.active.host = hostId;
  env.managers.set(hostId, { ...env.manager, getHostId: () => hostId });
  env.managers.delete('local');
  return env;
}

test('SSH is opt-in, excludes cloud/WSL, and uses only the matching remote app-server', async () => {
  const off = renderer();
  assert.equal(off.runtime.allow(sshA), false);
  for (const hostId of [sshA, sshB, 'remote-ssh:linux-c']) {
    const env = sshRenderer(hostId);
    for (const denied of ['local', 'remote', 'cloud', 'remote-control:work', 'remote-wsl:ubuntu', 'remote-ssh:']) {
      assert.equal(env.runtime.allow(denied), false);
    }
    assert.equal(env.runtime.allow(hostId), true);
    env.state.auth = null;
    const pending = env.requestHost(hostId);
    env.sample.resolve(result);
    const answer = await pending;
    assert.equal(answer?.text, 'Show the diff');
    assert.equal(answer.hostKind, 'ssh');
    assert.deepEqual(env.calls.map(c => c.method), ['thread/resume', 'thread/sample']);
    assert.equal(env.calls[1].params.model, undefined);
    assert.equal(env.calls[1].params.modelProvider, undefined);
    assert.equal(env.calls[1].params.expectedTurnId, 'turn');
    assert.equal(env.bridge.length, 0);
  }
});

test('SSH rejects the wrong manager, login, hidden conversation and disabled preference before sampling', async () => {
  for (const reason of ['manager', 'login', 'thread', 'host', 'preference', 'master', 'no-account']) {
    const env = sshRenderer();
    if (reason === 'manager') env.managers.set(sshA, env.manager);
    if (reason === 'login') env.state.auth = 'chatgpt';
    if (reason === 'no-account') {
      env.state.auth = null;
      env.managers.get(sshA)!.getAccount = () => ({ account: null, requiresOpenaiAuth: true });
    }
    if (reason === 'master') env.config.nativePredictions = false;
    if (reason === 'host') env.active.host = sshB;
    if (reason === 'thread') env.active.thread = 'elsewhere';
    if (reason === 'preference') env.state.enabled = false;
    env.sample.resolve(result);
    assert.equal(await env.requestHost(sshA), null, reason);
    assert.deepEqual(env.calls, [], reason);
  }
});

test('leaving an SSH conversation retires its pending request even before another sample starts', async () => {
  for (const change of ['thread', 'host', 'dispose', 'login']) {
    const env = sshRenderer();
    const pending = env.requestHost(sshA);
    await new Promise<void>(resolve => setImmediate(resolve));
    assert.equal(env.calls.at(-1)?.method, 'thread/sample');
    if (change === 'dispose') env.runtime.dispose();
    if (change === 'login') env.notify({ method: 'account/updated', params: {} });
    if (change === 'thread') env.active.thread = 'next';
    if (change === 'host') env.active.host = sshB;
    env.active.observer?.([{ type: 'attributes' }]);
    env.sample.resolve(result);
    assert.equal(await pending, null, change);
    assert.equal(env.released(), 1);
    assert.equal(env.runtime.status().inFlight, 0);
    assert.equal(env.active.observer, undefined);
  }
});

test('unsupported remote sampling does not retry, move to local or fall back to another transport', async () => {
  for (const failure of [Object.assign(new Error('Method not found'), { code: -32601 }),
    Error('thread/sample requires experimentalApi capability')]) {
    const env = sshRenderer();
    const pending = env.requestHost(sshA);
    await new Promise<void>(resolve => setImmediate(resolve));
    assert.equal(env.calls.at(-1)?.method, 'thread/sample');
    env.sample.reject(failure);
    assert.equal(await pending, null);
    assert.equal(env.runtime.status().reason, 'ssh-sampling-unsupported');
    assert.equal(await env.requestHost(sshA), null);
    assert.equal(env.calls.length, 2);
    assert.equal(env.bridge.length, 0);
  }
});

test('SSH diagnostics distinguish an unavailable manager, unknown auth, and an unsupported resume', async () => {
  const env = sshRenderer();
  const remote = env.managers.get(sshA)!;
  env.managers.delete(sshA);
  assert.equal(await env.requestHost(sshA), null);
  assert.equal(env.runtime.status().reason, 'ssh-manager-unavailable');
  env.managers.set(sshA, remote);
  env.state.auth = 'other';
  const service = env.runtime.serviceFor({}, sshA);
  assert.equal(await service.isEnabledByRemoteConfig(), false);
  assert.equal(env.runtime.status().reason, 'ssh-auth-unknown');
  env.state.auth = 'apikey';
  const methods: string[] = [];
  remote.sendRequest = (method: string) => {
    methods.push(method);
    throw Object.assign(new Error('Method not found'), { code: -32601 });
  };
  assert.equal(await env.requestHost(sshA), null);
  assert.equal(env.runtime.status().reason, 'ssh-resume-unsupported');
  assert.deepEqual(methods, ['thread/resume']);
  assert.equal(env.runtime.status().inFlight, 0);
});
