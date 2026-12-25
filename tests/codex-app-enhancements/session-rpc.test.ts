import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { createContext, runInContext } from 'node:vm';

const folder = new URL('../../src-tauri/src/modules/codex_app_enhancements/', import.meta.url);
const script = (name: string) => readFileSync(new URL('session_' + name + '.js', folder), 'utf8');
const id = '01234567-8901-2345-6789-012345678901';
const clientUserMessageId = 'f46a2a8d-87a7-49f0-8456-141a58cc39ec';
const login = (chatgptAccountId = 'workspace-a', userId = 'same-user') => ({
  account: { type: 'chatgpt' }, userId, workspaceRouting: { chatgptAccountId },
});
const receipt = (clientId = clientUserMessageId) => ({
  data: [{ item: { type: 'userMessage', clientId, content: [{ type: 'text', text: 'continue' }] } }],
});
const thread = (type: string, activeFlags: string[] = []) => ({ thread: { id, status: { type, activeFlags } } });

function desktop(send: (method: string, params: any) => any, legacy = false, hidden = false) {
  const calls: string[] = [];
  const coalescible: string[] = [];
  let clockOffset = 0;
  let closed = 0, old = 0;
  const listeners = new Set<(event: any) => void>();
  const manager = {
    sendRequest(method: string, params: any, options?: { coalesce?: boolean }) {
      calls.push(method);
      if (!legacy && options?.coalesce !== false) coalescible.push(method);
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
    Date: { now: () => Date.now() + clockOffset },
    location: new URL('app://-/index.html'), crypto, TextEncoder, Symbol, setTimeout, clearTimeout, MessageEvent,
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
  let authorize = async () => true;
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
    delays, routes, coalescible,
    advanceClock: (ms: number) => { clockOffset += ms; },
    expireRequests: () => {
      // Give synchronous RPC replies their normal microtasks before a hung request times out.
      ctx.setTimeout = (fn: () => void, ms: number) => setTimeout(fn, ms === 3500 || ms === 9000 ? 0 : ms);
    },
    notify: (method: string) => ctx.dispatchEvent({
      data: { type: 'mcp-notification', hostId: 'local', method, params: { threadId: id } },
    }),
    resume: (mode: string, expectedTurn = 'one') =>
      runInContext(script('resume'), ctx)(mode, { prompt: 'go', expectedTurn }, id, rpc),
    setAuthorization: (fn: () => Promise<boolean>) => { authorize = fn; },
    quota: (mode: string, observed?: { turn: string, account: string }, permit: unknown = authorize) =>
      runInContext(script('resume'), ctx)(mode, {
        quota: { enabledAt: 100, observed, expectedUserId: 'same-user', expectedAccountId: 'workspace-a' },
        expectedTurn: observed?.turn, prompt: 'continue', clientUserMessageId,
      }, id, rpc, permit),
    calls, cleanup: () => ({ closed, old, listeners: listeners.size }),
  };
}

test('a quota-failed turn resumes in the background only after its observed account recovers', async () => {
  let status = 'active';
  let latest: Record<string, unknown> = { id: 'one', status: 'inProgress' };
  let workspace = 'workspace-a';
  let allowed: boolean | undefined = true;
  let pending: { id: string }[] = [];
  const sent: unknown[] = [];
  const app = desktop((method, params) => {
    if (method === 'account/read') return login(workspace);
    if (method === 'account/rateLimits/read') {
      return { accountId: workspace, ordinaryUsageAllowed: allowed, rateLimits: { limitId: 'codex' } };
    }
    if (method === 'thread/read' || method === 'thread/resume') return thread(status);
    if (method === 'thread/turns/list') return { data: [latest] };
    if (method === 'thread/queue/list') return { data: pending };
    if (method === 'thread/items/list') return receipt();
    if (method === 'turn/start') {
      sent.push({ threadId: params.threadId, text: params.input[0].text, trigger: params.turnTrigger });
      latest = { id: 'two', status: 'inProgress' };
      return { turn: { id: 'two' } };
    }
    throw Error(`Unexpected request: ${method}`);
  }, false, true);

  const observed = await app.quota('quota');
  assert.equal(observed.status, 'observed');
  assert.equal(observed.turn, 'one');
  workspace = 'workspace-b';
  assert.equal((await app.quota('quota', observed)).status, 'tracking', 'the account stays pinned to the same active turn');
  workspace = 'workspace-a';
  status = 'idle';
  latest = { id: 'one', status: 'failed', completedAt: 118, error: { codexErrorInfo: 'usageLimitExceeded' } };
  assert.equal((await app.quota('quota')).status, 'skipped', 'an unobserved failure is not adopted');
  allowed = false;
  assert.equal((await app.quota('quota', observed)).status, 'waiting');
  allowed = undefined;
  assert.equal((await app.quota('quota', observed)).status, 'notReady');
  allowed = true;
  workspace = 'workspace-b';
  assert.equal((await app.quota('quota', observed)).status, 'waiting');
  workspace = 'workspace-a';
  assert.equal((await app.quota('quota', observed)).status, 'recovered');
  assert.equal((await app.quota('prepare', observed)).status, 'ready');
  allowed = undefined;
  assert.equal((await app.quota('send', observed)).status, 'notReady', 'availability is checked again before sending');
  allowed = true;
  pending = [{ id: 'user-prompt' }];
  assert.equal((await app.quota('send', observed)).stage, 'queue', 'an existing queued prompt takes precedence');
  pending = [];
  assert.equal((await app.quota('send', observed)).status, 'started');
  assert.equal((await app.quota('send', observed)).status, 'changed');
  assert.deepEqual(sent, [{ threadId: id, text: 'continue', trigger: 'cockpit_resume' }]);
  assert.deepEqual(app.routes, []);
});

test('quota recovery ignores cancellation, unrelated failures and new work', async () => {
  let status = 'active';
  let latest: Record<string, unknown> = { id: 'one', status: 'inProgress' };
  const app = desktop(method => {
    if (method === 'account/read') return login();
    if (method === 'account/rateLimits/read') {
      return { accountId: 'workspace-a', ordinaryUsageAllowed: true, rateLimits: {} };
    }
    if (method === 'thread/read') return thread(status);
    if (method === 'thread/turns/list') return { data: [latest] };
    throw Error(`Unexpected request: ${method}`);
  });
  const observed = await app.quota('quota');
  assert.equal(observed.status, 'observed');
  status = 'idle';
  for (const turn of [
    { id: 'one', status: 'interrupted', completedAt: 110 },
    { id: 'one', status: 'failed', completedAt: 110, error: { codexErrorInfo: 'serverOverloaded' } },
    { id: 'one', status: 'failed', completedAt: 80, error: { codexErrorInfo: 'usageLimitExceeded' } },
    { id: 'two', status: 'failed', completedAt: 110, error: { codexErrorInfo: 'usageLimitExceeded' } },
  ]) {
    latest = turn;
    assert.equal((await app.quota('quota', observed)).status, 'skipped');
    assert.notEqual((await app.quota('send', observed)).status, 'started');
  }
  assert.ok(!app.calls.includes('turn/start'));
});

const limitFailure = {
  id: 'one', status: 'failed', completedAt: 118, error: { codexErrorInfo: 'usageLimitExceeded' },
};

function quotaDesktop(legacy: boolean) {
  const state = {
    status: 'active', latest: { id: 'one', status: 'inProgress' } as Record<string, unknown>,
    identity: login() as Record<string, unknown>, workspace: 'workspace-a', allowed: true,
    queued: false, queueReads: 0, loseReply: false, receiptId: clientUserMessageId, hang: '',
    onRead: (_method: string) => {},
  };
  const sent: string[] = [];
  const receipts: string[][] = [];
  const app = desktop((method, params) => {
    state.onRead(method);
    if (method === state.hang && method !== 'turn/start') return new Promise(() => {});
    if (method === 'account/read') return state.identity;
    if (method === 'account/rateLimits/read') return {
      accountId: state.workspace, ordinaryUsageAllowed: state.allowed, rateLimits: { limitId: 'codex' },
    };
    if (method === 'thread/read') return thread(state.status);
    if (method === 'thread/turns/list') return { data: [state.latest] };
    if (method === 'thread/queue/list') {
      state.queueReads++;
      return { data: state.queued ? [{ id: 'human' }] : [], nextCursor: null };
    }
    if (method === 'turn/start') {
      sent.push(params.clientUserMessageId);
      if (method === state.hang) return new Promise(() => {});
      if (state.loseReply) throw Error('lost reply');
      state.latest = { id: 'two', status: 'inProgress' };
      return { turn: { id: 'two' } };
    }
    if (method === 'thread/items/list') {
      receipts.push([params.threadId, params.turnId]);
      return receipt(state.receiptId);
    }
    throw Error('Unexpected request: ' + method);
  }, legacy, true);
  async function prepare() {
    const observed = await app.quota('quota');
    assert.equal(observed.status, 'observed');
    state.status = 'idle';
    state.latest = limitFailure;
    assert.equal((await app.quota('quota', observed)).status, 'recovered');
    assert.equal((await app.quota('prepare', observed)).status, 'ready');
    state.queueReads = 0;
    return () => app.quota('send', observed);
  }
  return { app, state, sent, receipts, prepare };
}

test('quota preflight does not reuse pending manager reads from another operation', async () => {
  const { app, prepare } = quotaDesktop(false);
  const send = await prepare();
  assert.equal((await send()).status, 'started');
  assert.deepEqual(app.coalescible.filter(method => method !== 'turn/start'), []);
});

for (const legacy of [false, true]) {
  const transport = legacy ? 'bridge' : 'manager';
  test(transport + ' ignores an expired quota response or a clock rollback during authorization', async () => {
    for (const shift of [9001, -60000]) {
      const { app, sent, prepare } = quotaDesktop(legacy);
      const send = await prepare();
      app.setAuthorization(async () => { app.advanceClock(shift); return true; });
      assert.equal((await send()).status, 'notReady');
      assert.deepEqual(sent, []);
    }
  });
  test(transport + ' respects a completed user turn during the final queue check', async () => {
    const { state, sent, prepare } = quotaDesktop(legacy);
    const send = await prepare();
    state.onRead = method => {
      if (method === 'thread/queue/list' && state.queueReads === 1) {
        state.latest = { id: 'human', status: 'completed' };
      }
    };
    assert.equal((await send()).status, 'changed');
    assert.deepEqual(sent, []);
  });
  test(transport + ' the CDP continuation cannot submit until approved and is single use', async () => {
    const { app, state, sent } = quotaDesktop(legacy);
    const observed = await app.quota('quota');
    state.status = 'idle';
    state.latest = limitFailure;
    const cancel = await app.quota('send', observed, 'cdp');
    assert.equal(typeof cancel, 'function');
    assert.equal((await cancel(false)).status, 'cancelled');
    assert.deepEqual(sent, []);
    const submit = await app.quota('send', observed, 'cdp');
    assert.deepEqual(sent, []);
    assert.equal((await submit(true)).status, 'started');
    await submit(true);
    assert.deepEqual(sent, [clientUserMessageId]);
    const skipped = await app.quota('send', observed, 'cdp');
    assert.equal(JSON.parse(skipped).status, 'changed');
    assert.equal(app.cleanup().listeners, 0);
  });
  test(transport + ' requires a current claim at the send boundary', async () => {
    const { app, prepare, sent } = quotaDesktop(legacy);
    const send = await prepare();
    app.setAuthorization(async () => false);
    assert.equal((await send()).status, 'cancelled');
    assert.deepEqual(sent, []);
    assert.equal(app.cleanup().listeners, 0);
  });
  test(transport + ' confirms a lost start reply by client ID without a second submission', async () => {
    const { state, prepare, sent, receipts } = quotaDesktop(legacy);
    const send = await prepare();
    state.loseReply = true;
    state.onRead = method => {
      if (method === 'turn/start') state.latest = { id: 'actual', status: 'inProgress' };
    };
    assert.equal((await send()).status, 'started');
    assert.deepEqual(sent, [clientUserMessageId]);
    assert.deepEqual(receipts, [[id, 'actual']]);
  });
  for (const change of ['workspace', 'user', 'missing user', 'missing workspace']) {
    test(transport + ' rejects changed or incomplete identity during observation: ' + change, async () => {
      const { app, state } = quotaDesktop(legacy);
      state.onRead = method => {
        if (method !== 'thread/turns/list') return;
        if (change === 'workspace') {
          state.workspace = 'workspace-b';
          state.identity = login(state.workspace);
        }
        if (change === 'user') state.identity = login(state.workspace, 'new-user');
        if (change === 'missing user') {
          state.identity = { ...login(), account: { type: 'chatgpt', email: 'user@example.test' }, userId: null };
        }
        if (change === 'missing workspace') state.identity = { ...login(), workspaceRouting: null };
      };
      assert.notEqual((await app.quota('quota')).status, 'observed');
      assert.ok(!app.calls.includes('turn/start'));
    });
  }
  for (const change of ['queued', 'active', 'quota', 'workspace', 'queue notification']) {
    test(transport + ' skips quota recovery when the last read races ' + change, async () => {
      const { app, state, sent, prepare } = quotaDesktop(legacy);
      const send = await prepare();
      let raced = false;
      state.onRead = method => {
        if (raced || method !== 'thread/turns/list' || !state.queueReads) return;
        raced = true;
        if (change === 'queued') state.queued = true;
        if (change === 'active') state.status = 'active'; // persisted turn page still lags
        if (change === 'quota') state.allowed = false;
        if (change === 'workspace') state.identity = login('workspace-b'); // same user, old usage snapshot
        if (change === 'queue notification') app.notify('thread/queue/changed');
      };
      await send();
      assert.ok(raced);
      assert.deepEqual(sent, []);
      assert.equal(app.cleanup().listeners, 0);
    });
  }

  test(transport + ' retries an unreadable final quota turn before any submission', async () => {
    const { state, sent, prepare } = quotaDesktop(legacy);
    const send = await prepare();
    state.onRead = method => {
      if (state.queueReads && method === 'thread/turns/list') throw Error('read failed');
    };
    const result = await send();
    assert.ok(['turnNotReady', 'notReady'].includes(result.status), result.status);
    assert.deepEqual(sent, []);
    state.onRead = () => {};
    assert.equal((await send()).status, 'started');
    assert.deepEqual(sent, [clientUserMessageId]);
  });

  for (const method of ['account/rateLimits/read', 'turn/start']) {
    test(transport + ' never resends when ' + method + ' times out during quota recovery', async () => {
      const { app, state, sent, prepare } = quotaDesktop(legacy);
      const send = await prepare();
      app.expireRequests();
      state.hang = method;
      const previous = app.calls.length;
      const result = await send();
      assert.ok(app.calls.slice(previous).includes(method));
      assert.equal(result.status, method === 'turn/start' ? 'uncertain' : 'notReady');
      assert.deepEqual(sent, method === 'turn/start' ? [clientUserMessageId] : []);
      assert.equal(app.cleanup().listeners, 0);
    });
  }

  for (const reply of ['lost', 'mismatched', 'matched']) {
    test(transport + ' correlates the quota message once with a ' + reply + ' receipt', async () => {
      const { app, state, sent, receipts, prepare } = quotaDesktop(legacy);
      const send = await prepare();
      state.loseReply = reply === 'lost';
      if (reply === 'mismatched') state.receiptId = 'someone-else';
      const result = await send();
      assert.equal(result.status, reply === 'lost' ? 'uncertain' : reply === 'matched' ? 'started' : 'submitted');
      assert.deepEqual(sent, [clientUserMessageId]);
      if (reply !== 'lost') {
        assert.ok(receipts.length > 0);
        for (const request of receipts) assert.deepEqual(request, [id, 'two']);
      }
      assert.equal(app.cleanup().listeners, 0);
      assert.deepEqual(app.routes, []);
    });
  }
}

test('ordinary launch identifies the failed quota turn without changing other launch targets', async () => {
  for (const latest of [limitFailure, { id: 'one', status: 'completed' },
    { ...limitFailure, error: { codexErrorInfo: 'serverOverloaded' } }]) {
    const app = desktop(method => method === 'thread/read' ? thread('idle') : { data: [latest] });
    const result = await app.resume('prepare');
    assert.equal(result.status, 'ready');
    assert.equal(Boolean(result.quotaFailed), latest === limitFailure);
    assert.deepEqual(app.calls, ['thread/read', 'thread/turns/list']);
  }
});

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
