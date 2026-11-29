import assert from 'node:assert/strict';
import { webcrypto } from 'node:crypto';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { runInNewContext } from 'node:vm';

const script = readFileSync(new URL(
  '../../src-tauri/src/modules/codex_app_enhancements/session_resume.js', import.meta.url,
), 'utf8');
const threadId = 'e1191028-f024-4ce8-bf32-526ce8b46653';
const otherThread = '01ac0180-1b9d-4dc8-a61d-4124171b9aad';

type Request = { id: string; method: string; params: { threadId: string } };
type Started = (id?: string, thread?: string, hostId?: string) => void;
interface DesktopOptions {
  currentTurn?: string;
  status?: { type: string; activeFlags?: string[] };
  onStart?: (reply: (result: object) => void, started: Started) => void;
  onLatest?: (started: Started) => void;
}

function desktop({ currentTurn = 'old-turn', status = { type: 'idle' }, onStart, onLatest }: DesktopOptions = {}) {
  const events = new EventTarget();
  const requests: Request[] = [];
  const dispatch = (data: object) => events.dispatchEvent(new MessageEvent('message', { data }));
  const started = (id = 'new-turn', thread = threadId, hostId = 'local') => dispatch({
    type: 'mcp-notification', hostId, method: 'turn/started', params: { threadId: thread, turn: { id } },
  });
  const window = Object.assign(events, { electronBridge: {
    sendMessageFromView({ request }: { request: Request }) {
      requests.push(request);
      const reply = (result: object) => dispatch({ type: 'mcp-response', hostId: 'local', message: { id: request.id, result } });
      if (request.method === 'thread/read') reply({ thread: { id: request.params.threadId, status } });
      if (request.method === 'thread/turns/list') {
        onLatest?.(started);
        reply({ data: [{ id: currentTurn }] });
      }
      if (request.method === 'turn/start') onStart?.(reply, started);
    },
  } });
  const run = runInNewContext(script, {
    window, MessageEvent, crypto: webcrypto,
    location: { protocol: 'app:', hostname: '-', pathname: '/index.html' },
    document: { visibilityState: 'visible', querySelector: () => true },
    setTimeout: (callback: () => void, delay: number) => setTimeout(callback, delay === 2500 ? 15 : 100),
    clearTimeout,
  }) as (mode: string, settings: { prompt: string; expectedTurn: string }, thread: string) => Promise<{ status: string }>;
  return { requests, run: (mode = 'send') => run(mode, { prompt: 'Continue', expectedTurn: 'old-turn' }, threadId) };
}

for (const order of ['before', 'after']) {
  test(`verifies the exact turn when the notification arrives ${order} the reply`, async () => {
    const { requests, run } = desktop({
      onStart(reply, started) {
        if (order === 'before') started();
        reply({ turn: { id: 'new-turn' } });
        if (order === 'after') setTimeout(started, 1);
      },
    });
    assert.equal((await run()).status, 'started');
    assert.deepEqual(requests.filter(({ method }) => method === 'turn/start').map(({ params }) => params.threadId), [threadId]);
  });
}

test('does not confirm notifications from another thread, turn, or host', async () => {
  const { run } = desktop({
    onStart(reply, started) {
      started('new-turn', otherThread);
      started('unrelated-turn');
      started('new-turn', threadId, 'remote');
      reply({ turn: { id: 'new-turn' } });
    },
  });
  assert.equal((await run()).status, 'submitted');
});

test('an unanswered request is uncertain and is sent only once', async () => {
  const { requests, run } = desktop({ onStart: (_, started) => started() });
  assert.equal((await run()).status, 'uncertain');
  assert.equal(requests.filter(({ method }) => method === 'turn/start').length, 1);
});

test('a newer turn blocks preparation and submission', async () => {
  const { requests, run } = desktop({ currentTurn: 'user-turn' });
  assert.equal((await run('prepare')).status, 'changed');
  assert.equal((await run()).status, 'changed');
  assert.equal(requests.some(({ method }) => method === 'turn/start'), false);
});

test('a conversation waiting for approval is not eligible for continuation', async () => {
  const { requests, run } = desktop({ status: { type: 'active', activeFlags: ['waitingOnApproval'] } });
  assert.equal((await run()).status, 'approval');
  assert.equal(requests.some(({ method }) => method === 'turn/start'), false);
});

test('a newer turn beginning while history is loading prevents submission', async () => {
  const { requests, run } = desktop({ onLatest: (started) => started('user-turn') });
  assert.equal((await run()).status, 'changed');
  assert.equal(requests.some(({ method }) => method === 'turn/start'), false);
});

test('an unloaded conversation returns a retryable result before turn/start', async () => {
  const { requests, run } = desktop({ status: { type: 'notLoaded' } });
  assert.equal((await run()).status, 'notReady');
  assert.equal(requests.some(({ method }) => method === 'turn/start'), false);
});
