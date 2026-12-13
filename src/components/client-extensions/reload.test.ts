import assert from 'node:assert/strict';
import test from 'node:test';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';
import type { ClientReloadResult } from '../../types/clientExtensions';
import { channelNotices, createReloadQueue, type ReloadNotices } from './reload';

const done = () => new Promise<void>((resolve) => setImmediate(resolve));
const success = (targetId: string): ClientReloadResult => ({
  targetId, desktop: 'accepted', cli: 'absent',
});

test('one reload per destination, rapid edits supersede stale acknowledgements without dropping another target', async () => {
  const sends: string[][] = [];
  const replies: ((r: ClientReloadResult[]) => void)[] = [];
  let view: ReloadNotices = new Map();
  const queue = createReloadQueue('mcp', async (_, ids) => {
    sends.push(ids);
    return new Promise((resolve) => replies.push(resolve));
  }, (v) => { view = v; });
  const clients = new Map([['one', 'codex']]);
  queue.apply(clients);
  queue.apply(clients);
  queue.apply(new Map([...clients, ['two', 'codex']]));
  assert.deepEqual(sends, [['one']]);
  replies.shift()!([success('one')]);
  await done();
  assert.deepEqual(sends, [['one'], ['one', 'two']]);
  assert.equal(view.get('one')?.[0].state, 'pending');
  replies.shift()!([success('two'), { ...success('one'), desktop: 'failed' }]);
  await done();
  assert.equal(view.get('one')?.[0].state, 'failed');
  assert.equal(view.get('two')?.[0].state, 'mcpAccepted');
  queue.retry();
  assert.deepEqual(sends[2], ['one']);
  queue.dismiss();
  replies.shift()!([success('one')]);
  await done();
  assert.equal(view.size, 0);
});

test('manual, watcher, absent and partially connected profiles never get a false success', async () => {
  let view: ReloadNotices = new Map();
  const queue = createReloadQueue('skills', async (_, ids) => {
    assert.deepEqual(ids, ['codex:1']);
    return [{...success('codex:1'), cli: 'unavailable'}];
  }, (v) => { view = v; });
  queue.apply(new Map([['codex:1', 'codex'], ['a', 'claude_code'], ['k', 'other']]));
  await done();
  assert.deepEqual(view.get('codex:1'), [
    { channel: 'desktop', state: 'skillsRefreshed' },
    { channel: 'cli', state: 'manual' },
  ]);
  assert.equal(view.get('a')?.[0].state, 'automatic');
  assert.equal(view.get('k')?.[0].state, 'manual');
  assert.equal(channelNotices('mcp', { ...success('x'), desktop: 'absent' })[0].state, 'nextStart');
  assert.equal(channelNotices('mcp')[0].state, 'failed');
  assert.deepEqual(channelNotices('mcp', { ...success('x'), cli: 'accepted' }),
    [{ state: 'mcpAccepted', channel: 'both' }]);
  assert.deepEqual(channelNotices('mcp', { ...success('x'), cli: 'failed' }), [
    { state: 'mcpAccepted', channel: 'desktop' },
    { state: 'failed', channel: 'cli' },
  ]);
});

test('desktop bridge checks origin, local request ID, method errors, timeout and skill scan results', async () => {
  const script = readFileSync('src-tauri/src/modules/codex_app_enhancements/extension_reload.js', 'utf8');
  async function exercise(method: string, reply: object | null) {
    let handler: ((e: unknown) => void) | undefined;
    let expire = () => {};
    const run = runInNewContext(script, {
      document: { scripts: [] },
      crypto: { randomUUID: () => 'test' },
      location: { protocol: 'app:', hostname: '-' },
      setTimeout(fn: () => void) { expire = fn; },
      clearTimeout() {},
      window: {
        addEventListener(_: string, fn: typeof handler) { handler = fn; },
        removeEventListener() { handler = undefined; },
        electronBridge: {
          sendMessageFromView({ request, hostId }: { request: { id: string; method: string }; hostId: string }) {
            assert.equal(hostId, 'local');
            assert.equal(request.method, method);
            const message = { id: request.id, ...reply };
            handler?.({ data: { type: 'mcp-response', hostId: 'remote', message: { id: request.id, result: {} } } });
            handler?.({ data: { type: 'mcp-response', hostId, message: { id: 'stale', result: {} } } });
            if (reply) handler?.({ data: { type: 'mcp-response', hostId, message } });
            else expire();
          },
        },
      },
    });
    const result = await run({ method });
    assert.equal(handler, undefined);
    return result;
  }
  assert.equal(await exercise('config/mcpServer/reload', { result: {} }), 'accepted');
  assert.equal(await exercise('config/mcpServer/reload', { error: {code:-32601} }), 'unavailable');
  assert.equal(await exercise('config/mcpServer/reload', null), 'timeout');
  assert.equal(await exercise('skills/list', { result: {} }), 'unconfirmed');
  assert.equal(await exercise('skills/list', { result: {data:[{skills:[], errors:[]}]}}), 'accepted');
});

test('unified desktop opens the live local manager once and releases only that handle, including on error', async () => {
  const script = readFileSync('src-tauri/src/modules/codex_app_enhancements/extension_reload.js', 'utf8');
  for (const method of ['config/mcpServer/reload', 'skills/list']) {
    for (const reject of [true, false]) {
      const calls: string[] = [];
      const manager = {
        sendRequest(name: string) {
          calls.push(name);
          if (reject) return Promise.reject({code:-32601});
          return method === 'skills/list' ? {data:[{skills:[],errors:[]}]} : {};
        },
        [Symbol.dispose]() { calls.push('dispose'); },
      };
      const managers = { open(host: string) { calls.push(host); return {status:'ready',manager}; } };
      const runtime = {
        c: { entry: {exports: {appServices:{appServerManagers:managers}, setAppServices(){}}} },
        m: { entry: function setAppServices() {} },
      };
      const run = runInNewContext(script.replace('import(url)', 'nativeEntry(url)'), {
        Symbol, location: { protocol: 'app:', hostname: '-' },
        document: { scripts: [{src:'app://-/assets/12.aabbcc11.js'}] },
        nativeEntry: () => ({__webpack_require__:runtime}), setTimeout, clearTimeout,
      });
      assert.equal(await run({method}),reject ? 'unavailable' : 'accepted');
      assert.deepEqual(calls,['local',method,'dispose']);
    }
  }
});

test('native config detection does not claim an RPC reply or run tools in a new session', () => {
  let view: ReloadNotices = new Map();
  const queue = createReloadQueue('mcp', async () => {
    assert.fail('A client with native file detection needs no external command');
  }, v => { view = v; });
  queue.apply(new Map([['k', 'kiro'], ['v', 'vscode'], ['d', 'claude_desktop']]));
  assert.equal(view.get('k')?.[0].state, 'automatic');
  assert.equal(view.get('v')?.[0].state, 'automatic');
  assert.equal(view.get('d')?.[0].state, 'manual');
});
