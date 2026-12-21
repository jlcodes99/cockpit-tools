import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { runInNewContext } from 'node:vm';

const source = readFileSync(new URL(
  '../../src-tauri/src/modules/codex_app_enhancements/predictions.js', import.meta.url,
), 'utf8');
const target = { hostId: 'local', threadId: 'thread', latestTurnId: 'turn', generationTrigger: 'live' };
const result = { responseId: 'response', sourceTurnId: 'turn', text: '{"suggestion":"Show the diff"}' };

function renderer(sampleViaManager = true) {
  const calls: { method: string; params: any; options: any }[] = [];
  const bridge: any[] = [];
  const sample = Promise.withResolvers<typeof result>();
  let released = 0;
  let notify: (message: unknown) => void;
  let receive: (event: unknown) => void;
  const state = { auth: 'apikey', provider: 'custom', enabled: true, attached: true };
  const manager = {
    getAuthMethod: () => state.auth,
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
  const config = { nativePredictions: true, apiKeyAuthVerified: true, apiService: false };
  const window: any = {
    __cockpitEnhancements: config,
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
  api.runtime.register({ managerForHost: () => manager, nativeEnabled: () => state.enabled, sampleViaManager });
  api.setReady(true);
  const service = api.runtime.serviceFor({}, 'local');
  const request = (overrides = {}) => service.requestUserMessagePrediction({ ...target, ...overrides });
  return { window, request, calls, bridge, config, state, sample, runtime: api.runtime, released: () => released,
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
