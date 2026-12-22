import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { createContext, runInContext } from 'node:vm';

const folder = new URL('../../src-tauri/src/modules/codex_app_enhancements/', import.meta.url);
const script = (name: string) => readFileSync(new URL('session_' + name + '.js', folder), 'utf8');
const id = '01234567-8901-2345-6789-012345678901';
const thread = (type: string, activeFlags: string[] = []) => ({ thread: { id, status: { type, activeFlags } } });

function desktop(send: (method: string, params: any) => any, legacy = false, hidden = false) {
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
      scripts: legacy ? [] : [{ src: 'app://-/assets/123.a4b5c.js' }], visibilityState: hidden ? 'hidden' : 'visible',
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
  const delays: number[] = [];
  const routes: string[] = [];
  ctx.setTimeout = (fn: () => void, ms: number) => {
    if (ms !== 3000) return setTimeout(fn, ms);
    delays.push(ms);
    queueMicrotask(fn);
  };
  const dispatch = ctx.dispatchEvent;
  ctx.dispatchEvent = (event: any) => {
    if (event.data?.type === 'navigate-to-route') routes.push(event.data.path);
    dispatch(event);
  };
  return {
    activity: () => runInContext(script('activity'), ctx)(rpc),
    capture: () => runInContext(script('activity'), ctx)(rpc, true),
    recover: (mode: string, threadId: string, expectedTurn: string, stop = { start: 100, end: 110 }) =>
      runInContext(script('resume'), ctx)(mode, {
        prompt: 'resume', expectedTurn, stop,
      }, threadId, rpc),
    delays, routes,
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

test('active switch captures all pages, leaves the foreground alone and resumes only B and C', async () => {
  const [a, b, c, d, e] = [1, 2, 3, 4, 5].map(n => id.slice(0, -1) + n);
  for (const legacy of [false, true]) {
    let switched = false;
    const sent: string[] = [];
    const app = desktop((method, { threadId, cursor, input }) => {
      if (method === 'thread/loaded/list') return cursor ? { data: [b, c, e] } : { data: [d, a, b], nextCursor: 'page-2' };
      const started = sent.includes(threadId);
      if (method === 'thread/read') {
        const active = threadId !== d && (!switched || threadId === a || started);
        const status = { type: active ? 'active' : 'idle', activeFlags: threadId === e ? ['waitingOnApproval'] : [] };
        return { thread: { id: threadId, name: 'task ' + threadId, status } };
      }
      if (method === 'thread/turns/list') {
        return { data: [{ id: started ? 'new' : 'old-' + threadId,
          status: switched && !started ? 'interrupted' : 'inProgress', completedAt: threadId === b ? 103 : null }] };
      }
      if (method === 'turn/start') {
        assert.equal(input[0].text, 'resume');
        sent.push(threadId);
        return { turn: { id: 'new' } };
      }
      throw Error('unexpected request');
    }, legacy, true);
    assert.equal((await app.resume('prepare')).status, 'pending', 'existing single mode still requires a visible window');
    const snapshot = await app.capture();
    assert.deepEqual(Array.from(snapshot, (s: any) => [s.threadId, s.turn, s.waiting]),
      [[a, 'old-' + a, false], [b, 'old-' + b, false], [c, 'old-' + c, false], [e, undefined, true]]);
    switched = true;
    const outcomes = [];
    for (const session of snapshot) {
      if (session.waiting) continue;
      const recover = (mode: string) => app.recover(mode, session.threadId, session.turn);
      const prepared = await recover('prepare');
      outcomes.push(prepared.status === 'ready' ? (await recover('send')).status : prepared.status);
    }
    assert.deepEqual(outcomes, ['native', 'started', 'started']);
    assert.deepEqual(sent, [b, c]);
    assert.deepEqual(app.delays, [3000, 3000, 3000]);
    assert.deepEqual(app.routes, []);
    assert.equal(app.cleanup().listeners, 0);
  }
});

test('incomplete active snapshots never authorize a partial switch', async () => {
  for (const bad of ['missing', 'stale', 'cycle', 'flags']) {
    const app = desktop(method => {
      if (method === 'thread/loaded/list') return { data: [id], nextCursor: bad === 'cycle' ? 'same' : null };
      if (method === 'thread/read') return thread('active', bad === 'flags' ? ['unknownFlag'] : []);
      if (bad === 'missing') return null;
      return { data: [{ id: 'old', status: bad === 'stale' ? 'completed' : 'inProgress' }] };
    });
    assert.equal(await app.capture(), 'unknown', bad);
    assert.ok(!app.calls.includes('turn/start'));
  }
});

test('terminal, newer, unverified and waiting turns cannot be resumed, even on an individual retry', async () => {
  const cases = [
    ['idle', [], { status: 'completed' }, 'skipped'],
    ['idle', [], { status: 'cancelled' }, 'skipped'],
    ['idle', [], { status: 'failed' }, 'skipped'],
    ['idle', [], { completedAt: 99 }, 'skipped'],
    ['idle', [], { completedAt: 111 }, 'skipped'],
    ['idle', [], { id: 'newer' }, 'changed'],
    ['idle', [], { completedAt: undefined }, 'turnNotReady'],
    ['idle', [], { error: { message: 'budget limited' } }, 'turnNotReady'],
    ['idle', [], { status: 'inProgress' }, 'turnNotReady'],
    ['active', ['waitingOnUserInput'], {}, 'approval'],
    ['active', ['waitingOnApproval'], {}, 'approval'],
    ['active', [], {}, 'native'],
  ] as const;
  for (const [type, flags, change, expected] of cases) {
    const app = desktop(method => method === 'thread/read' ? thread(type, [...flags])
      : { data: [{ id: 'old', status: 'interrupted', completedAt: 105, ...change }] });
    for (const mode of ['prepare', 'send']) {
      assert.equal((await app.recover(mode, id, 'old')).status, expected);
    }
    assert.ok(!app.calls.includes('turn/start'));
  }
});

test('native recovery during resume or the last pre-send read wins over Cockpit', async () => {
  for (const mode of ['prepare', 'send']) {
    let reads = 0;
    const app = desktop(method => {
      if (method === 'thread/read') return thread(++reads === 1 ? (mode === 'send' ? 'idle' : 'notLoaded') : 'active');
      if (method === 'thread/resume') return thread('active');
      return { data: [{ id: 'old', status: 'interrupted', completedAt: null }] };
    });
    assert.equal((await app.recover(mode, id, 'old')).status, 'native');
    assert.ok(!app.calls.includes('turn/start'));
  }
});

test('a native turn that finishes during the last read still prevents a duplicate prompt', async () => {
  let reads = 0;
  const app = desktop(method => {
    if (method === 'thread/read') {
      reads++;
      return thread('idle');
    }
    if (method === 'thread/turns/list') return { data: [reads < 2
      ? { id: 'old', status: 'interrupted', completedAt: null }
      : { id: 'native', status: 'completed', completedAt: 112 }] };
    throw Error('already resumed');
  });
  assert.equal((await app.recover('send', id, 'old')).status, 'changed');
  assert.ok(!app.calls.includes('turn/start'));
});

test('a lost or unverified send never reports a confirmed start', async () => {
  for (const reply of ['lost', 'old', 'unconfirmed']) {
    const app = desktop(method => {
      if (method === 'thread/read') return thread('idle');
      if (method === 'turn/start') {
        if (reply === 'lost') throw Error('lost response');
        return { turn: { id: reply } };
      }
      return { data: [{ id: 'old', status: 'interrupted', completedAt: null }] };
    });
    assert.equal((await app.recover('send', id, 'old')).status, reply === 'unconfirmed' ? 'submitted' : 'uncertain');
    assert.equal(app.calls.filter(m => m === 'turn/start').length, 1);
  }
});

test('batch recovery never falls back to a recent thread or resumes an approval that races capture', async () => {
  let reads = 0;
  const app = desktop(method => {
    if (method === 'thread/loaded/list') return { data: [id] };
    if (method === 'thread/read') return thread('active', ++reads === 1 ? [] : ['waitingOnUserInput']);
    return { data: [{ id: 'old', status: 'inProgress' }] };
  });
  assert.equal((await app.recover('prepare', '', 'old')).status, 'missingThread');
  assert.equal((await app.recover('send', id, 'old', { start: 102, end: 101 })).status, 'turnNotReady');
  assert.deepEqual(app.calls, []);
  const snapshot = await app.capture();
  assert.equal(snapshot[0].waiting, true);
  assert.equal(snapshot[0].turn, undefined);
});

test('delayed turn persistence is confirmed by reads only, including on the older RPC', async () => {
  for (const legacy of [false, true]) {
    let polls = 0, starts = 0;
    const app = desktop(method => {
      if (method === 'thread/read') return thread('idle');
      if (method === 'turn/start') {
        starts++;
        return { turn: { id: 'next' } };
      }
      return { data: [starts && ++polls > 1 ? { id: 'next' } :
        { id: 'old', status: 'interrupted', completedAt: 101 }] };
    }, legacy);
    assert.equal((await app.recover('send', id, 'old')).status, 'started');
    assert.equal(starts, 1);
    assert.equal(polls, 2);
    assert.equal(app.cleanup().listeners, 0);
  }
});

test('only an explicit pre-execution rejection can offer retry after a send', async () => {
  for (const code of [-32602, -32603, -32099]) {
    const app = desktop(method => {
      if (method === 'thread/read') return thread('idle');
      if (method === 'turn/start') throw Object.assign(Error('request failed'), { code });
      return { data: [{ id: 'old', status: 'interrupted', completedAt: null }] };
    });
    assert.equal((await app.recover('send', id, 'old')).status, code === -32602 ? 'rejected' : 'uncertain');
    assert.equal(app.calls.filter(m => m === 'turn/start').length, 1);
  }
});

test('captures subagent attribution from current and legacy thread sources without mistaking forks', async () => {
  const parent = id.slice(0, -1) + '2';
  for (const info of [
    { parentThreadId: parent, agentNickname: 'Scout' },
    { source: { subAgent: { thread_spawn: { parent_thread_id: parent, agent_nickname: 'Scout' } } } },
    { forkedFromId: parent },
  ]) {
    const app = desktop(method => method === 'thread/loaded/list' ? { data: [id] } :
      { thread: { id, ...info, status: { type: 'active', activeFlags: ['waitingOnApproval'] } } });
    const [row] = await app.capture();
    assert.equal(row.parentThreadId ?? null, 'forkedFromId' in info ? null : parent);
    assert.equal(row.name, 'forkedFromId' in info ? null : 'Scout');
  }
});

test('delayed resume confirmation only reads a new turn started after the stop', async () => {
  for (const [turn, startedAt, expected] of [['old', 130, false], ['new', 99, false], ['new', null, false], ['new', 121, true]]) {
    const app = desktop((method, params) => {
      assert.equal(method, 'thread/turns/list');
      assert.equal(params.limit, 1);
      return { data: [{ id: turn, startedAt }] };
    });
    const result = await app.recover('observe', id, 'old');
    assert.equal(result.status, expected ? 'observed' : 'uncertain');
    assert.deepEqual(app.calls, ['thread/turns/list']);
    assert.deepEqual(app.routes, []);
  }
});
