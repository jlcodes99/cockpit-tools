import assert from 'node:assert/strict';
import test from 'node:test';
import vm from 'node:vm';
import path from 'node:path';
import { readFileSync } from 'node:fs';

test('desktop cookie import keeps host scope and continues after a rejected optional cookie', async () => {
  const source = readFileSync(new URL('../scripts/claude-desktop-auth-helper.cjs', import.meta.url), 'utf8');
  const applied: Record<string, unknown>[] = [];
  const errors: string[] = [];
  const noop = () => {};
  const app = {
    setName: noop, setPath: noop, commandLine: { appendSwitch: noop },
    whenReady: () => ({ then: noop }), on: noop, dock: { hide: noop },
  };
  const session = { defaultSession: { cookies: { set: async (detail: Record<string, unknown>) => {
    if (detail.name === 'optional') throw new Error('refused synthetic value');
    applied.push(detail);
  } } } };
  const cookies = [
    { name: 'optional', domain: '.claude.ai' },
    { name: '__Host-flag', domain: 'claude.ai', path: '/account', secure: false },
    { name: 'sessionKey', domain: '.claude.ai' },
    { name: 'local', domain: 'app.claude.ai' },
    { name: 'outside', domain: 'notclaude.ai' },
  ].map(cookie => ({ ...cookie, value: 'synthetic' }));
  const modules: Record<string, unknown> = {
    'node:fs': { mkdirSync: noop, readFileSync: () => JSON.stringify({ cookies }) },
    'node:path': path, electron: { app, session },
  };
  await vm.runInNewContext(source + '\nimportCookiesFromFile("fixture")', {
    require: (id: string) => modules[id],
    process: { argv: ['node', 'helper', '--user-data-dir', 'd', '--status-file', 's', '--export-file', 'e'] },
    console: { error: (message: string) => errors.push(message) },
  });
  assert.deepEqual(applied.map(item => item.name), ['__Host-flag', 'sessionKey', 'local']);
  assert.equal(applied[0].domain, undefined);
  assert.equal(applied[0].secure, true);
  assert.equal(applied[0].path, '/');
  assert.equal(applied[1].domain, '.claude.ai');
  assert.equal(applied[2].domain, undefined);
  assert.equal(errors.length, 1);
  assert.ok(!errors[0].includes('synthetic'));
});
