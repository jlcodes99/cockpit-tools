import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { createContext, runInContext } from 'node:vm';

const folder = new URL('../../src-tauri/src/modules/codex_app_enhancements/', import.meta.url);
const script = (name: string) => readFileSync(new URL('session_' + name + '.js', folder), 'utf8');
const id = '01234567-8901-2345-6789-012345678901';
const thread = (type: string, activeFlags: string[] = []) => ({ thread: { id, status: { type, activeFlags } } });

function desktop(send: (method: string, params: any) => any, legacy = false) {
  const calls: string[] = [];
  let closed = 0, old = 0;
  const listeners = new Set<(event: any) => void>();
  const manager = {
    sendRequest(method: string, params: any) {
      calls.push(method);
      return send(method, params);
    },
    [Symbol.dispose]() { closed++; },
  };
  const appServerManagers = {
    open: async (host: string) => host === 'local' ? { status: 'ready', manager } : null,
  };
  const runtime = {
    c: { 1: { exports: { appServices: { appServerManagers }, setAppServices() {} } } },
    m: { 1: function setAppServices() {} },
  };
  const ctx = createContext({
    location: new URL('app://-/index.html'), crypto, Symbol, setTimeout, clearTimeout, MessageEvent,
    document: {
      scripts: legacy ? [] : [{ src: 'app://-/assets/123.a4b5c.js' }], visibilityState: 'visible',
      querySelector: () => true,
    },
    loadEntry: async () => ({ __webpack_require__: runtime }),
    addEventListener: (_: string, fn: (event: any) => void) => listeners.add(fn),
    removeEventListener: (_: string, fn: (event: any) => void) => listeners.delete(fn),
    dispatchEvent: (event: any) => listeners.forEach(fn => fn(event)),
    electronBridge: { async sendMessageFromView({ request }: any) {
      old++;
      if (!legacy) throw Error('mcp-request is not implemented in Electron');
      const result = await manager.sendRequest(request.method, request.params);
      ctx.dispatchEvent({ data: { type: 'mcp-response', hostId: 'local', message: { id: request.id, result } } });
    } },
  });
  ctx.window = ctx;
  const rpc = runInContext(script('rpc').replace('import(url)', 'loadEntry(url)'), ctx);
  return {
    activity: () => runInContext(script('activity'), ctx)(rpc),
    resume: (mode: string, expectedTurn = 'one') =>
      runInContext(script('resume'), ctx)(mode, { prompt: 'go', expectedTurn }, id, rpc),
    calls, cleanup: () => ({ closed, old, listeners: listeners.size }),
  };
}

test('new desktop uses its local manager and old desktop retains the message bridge', async () => {
  for (const legacy of [false, true]) {
    const app = desktop(method => method === 'thread/loaded/list' ? { data: [id] } : thread('idle'), legacy);
    assert.equal(await app.activity(), 'idle');
    assert.deepEqual(app.cleanup(), { closed: legacy ? 0 : 1, old: legacy ? 2 : 0, listeners: 0 });
  }
});

test('an unloading thread requires confirmation and newly loaded work blocks switching', async () => {
  for (const [second, status] of [[[], 'idle'], [[id], 'unknown'], [['new'], 'busy']] as const) {
    let listed = false;
    const app = desktop((method, params) => {
      if (method === 'thread/loaded/list') {
        const data = listed ? second : [id];
        listed = true;
        return { data };
      }
      return params.threadId === id ? thread('notLoaded') : { thread: { id: 'new', status: { type: 'active' } } };
    });
    assert.equal(await app.activity(), status);
  }
});

test('restore an unloaded thread, verify its last turn and send only once', async () => {
  let loaded = false, started = false;
  const views: string[] = [];
  const app = desktop((method, params) => {
    if (method === 'thread/resume') loaded = true;
    if (method === 'thread/turns/list') {
      views.push(params.itemsView);
      return { data: [{ id: started ? 'two' : 'one' }] };
    }
    if (method === 'turn/start') {
      started = true;
      return { turn: { id: 'two' } };
    }
    return thread(loaded ? 'idle' : 'notLoaded');
  });
  assert.equal((await app.resume('prepare')).status, 'ready');
  assert.equal((await app.resume('send')).status, 'started');
  assert.equal((await app.resume('send')).status, 'changed');
  assert.deepEqual(views, Array(4).fill('notLoaded'));
  assert.equal(app.calls.filter(m => m === 'turn/start').length, 1);
  assert.deepEqual(app.cleanup(), { closed: 3, old: 0, listeners: 0 });
});

test('a lost send response never triggers a second transport or another turn', async () => {
  const app = desktop(method => {
    if (method === 'turn/start') throw Error('connection lost');
    return method === 'thread/read' ? thread('idle') : { data: [{ id: 'one' }] };
  });
  assert.equal((await app.resume('send')).status, 'uncertain');
  assert.deepEqual(app.calls, ['thread/read', 'thread/turns/list', 'turn/start']);
  assert.deepEqual(app.cleanup(), { closed: 1, old: 0, listeners: 0 });
});

test('active, approval and malformed turn records never start work', async () => {
  for (const [info, status] of [[thread('active'), 'busy'], [thread('active', ['waitingOnApproval']), 'approval'],
    [thread('idle'), 'notReady']] as const) {
    const app = desktop(method => method === 'thread/read' ? info : { data: [{}] });
    assert.equal((await app.resume('send')).status, status);
    assert.ok(!app.calls.includes('turn/start'));
  }
});

test('a previously idle thread may start work while a stale list is being rechecked', async () => {
  let pass = 0;
  const app = desktop((method, params) => {
    if (method === 'thread/loaded/list') return { data: ++pass === 1 ? [id, 'stale'] : [id] };
    if (params.threadId === 'stale') return null;
    return thread(pass === 1 ? 'idle' : 'active');
  });
  assert.equal(await app.activity(), 'busy');
});

test('older turn-list implementations may read the last recorded turn without replaying work', async () => {
  const app = desktop(method => {
    if (method === 'thread/turns/list') throw Object.assign(new Error('unsupported'), { code: -32601 });
    return { thread: { id, turns: [{ id: 'first' }, { id: 'last' }] } };
  });
  const captured = await app.resume('snapshot');
  assert.equal(captured.status, 'captured');
  assert.equal(captured.turn, 'last');
  assert.deepEqual(app.calls, ['thread/turns/list', 'thread/read']);
});
