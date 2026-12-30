import assert from 'node:assert/strict';
import test from 'node:test';
import type { CodexAccount } from '../types/codex';
import { refreshCodexApiServiceQuotas } from './codexApiServiceQuotaRefresh';

test('mixed pools keep Codex eligibility and refresh each platform identity once', async () => {
  const calls: string[] = [];
  const accounts = [
    { id: 'team', plan_type: 'TEAM' },
    { id: 'new', auth_mode: 'apikey', api_provider_id: 'cockpit_api' },
    { id: 'plain', auth_mode: 'apikey' },
    { id: 'pending', authorization_status: 'pending' },
    { id: 'unrelated' },
  ] as CodexAccount[];
  const result = await refreshCodexApiServiceQuotas(
    ['team', 'pending', 'plain', 'new', 'workbuddy-oauth:a', 'antigravity-oauth:a', 'workbuddy-oauth:a', 'team'],
    accounts, {
      codex: async ids => { calls.push(ids.join(',')); return ids.length; },
      workbuddy: async id => { calls.push('wb:' + id); },
      antigravity: async id => { calls.push('ag:' + id); },
      reloadWorkbuddy: async () => { calls.push('reload'); },
    },
  );
  assert.deepEqual(calls, ['team,new', 'wb:a', 'ag:a', 'reload']);
  assert.deepEqual(result, { success: 4, total: 4 });
});

test('platform-only pools limit concurrency and collect partial failures without skipping remaining members', async () => {
  let running = 0;
  let peak = 0;
  let reloaded = 0;
  const result = await refreshCodexApiServiceQuotas(
    Array.from({ length: 14 }, (_, i) => 'workbuddy-oauth:' + i), [], {
      codex: async () => assert.fail('no Codex accounts selected'),
      antigravity: async () => assert.fail('no Antigravity accounts selected'),
      workbuddy: async id => {
        peak = Math.max(peak, ++running);
        await Promise.resolve();
        running--;
        if (id === '1') throw new Error('quota unavailable');
      },
      reloadWorkbuddy: async () => { reloaded++; },
    },
  );
  assert.equal(peak, 5);
  assert.equal(reloaded, 1);
  assert.deepEqual(result, { success: 13, total: 14 });
});

test('all failed refreshes preserve the error and reload the affected WorkBuddy store', async () => {
  let reloaded = false;
  await assert.rejects(refreshCodexApiServiceQuotas(['workbuddy-oauth:a'], [], {
    codex: async () => 0,
    antigravity: async () => {},
    workbuddy: async () => { throw new Error('offline'); },
    reloadWorkbuddy: async () => { reloaded = true; },
  }), /offline/);
  assert.equal(reloaded, true);
});

test('bound WorkBuddy service refresh waits for CLI results and only unbound members use desktop', async () => {
  const calls: string[] = [];
  const refresh = {
    codex: async () => 0,
    antigravity: async () => {},
    workbuddy: async (id: string) => { calls.push('desktop:' + id); },
    workbuddyCli: (id: string) => {
      if (id === 'other') return undefined;
      calls.push('cli:' + id);
      return Promise.resolve(id === 'active');
    },
    reloadWorkbuddy: async () => { calls.push('reload'); },
  };
  const result = await refreshCodexApiServiceQuotas(
    ['active', 'denied', 'active', 'other'].map(id => 'workbuddy-oauth:' + id), [], refresh,
  );
  assert.deepEqual(result, { success: 2, total: 3 });
  assert.deepEqual(calls, ['cli:active', 'cli:denied', 'desktop:other', 'reload']);
  calls.length = 0;
  assert.deepEqual(await refreshCodexApiServiceQuotas(['workbuddy-oauth:denied'], [], refresh),
    { success: 0, total: 1 });
  assert.deepEqual(calls, ['cli:denied']);
});
