import assert from 'node:assert/strict';
import test from 'node:test';
import type { InstanceProfile } from '../../../types/instance';
import type { CodexModelProvider, CodexModelProviderApiKey } from '../../../services/codexModelProviderService';
import { selectionPair } from './selectionPair';
import { instanceStatusIndex } from './instanceStatus';
import { providerModels, protocolIndex } from './providerDirectory';

test('only a real current account or two explicit checked rows produce an in-place comparison', () => {
  const rows = [{ id: 'active' }, { id: 'dup-name' }, { id: 'second' }];
  assert.deepEqual(selectionPair(rows, new Set(['second']), 'active'), [rows[0], rows[2]]);
  assert.deepEqual(selectionPair(rows, ['second', 'dup-name'], 'active'), [rows[2], rows[1]]);
  assert.deepEqual(selectionPair(rows, ['dup-name', 'active']), [rows[1], rows[0]]);
  for (const checked of [[], ['active'], ['missing'], ['second', 'missing'], ['second', 'second'], rows.map(r => r.id)]) {
    assert.equal(selectionPair(rows, checked, 'active'), null);
  }
  assert.equal(selectionPair(rows, ['second'], ''), null);
  assert.equal(selectionPair(rows, ['second'], 'deleted'), null);
});

test('running desktop instances and previously prepared CLI commands are counted separately during transitions', () => {
  const items: InstanceProfile[] = ['live', 'fresh', 'cli', 'busy', 'closed'].map(id => ({
    id, name: id, userDataDir: id, extraArgs: '', createdAt: 1, running: id === 'live',
    launchMode: ['cli', 'fresh'].includes(id) ? 'cli' : 'app', lastLaunchedAt: id === 'fresh' ? null : 2,
  }));
  const isCli = (row: InstanceProfile) => row.launchMode === 'cli';
  const starting = new Set(['busy']);
  const result = instanceStatusIndex(items, isCli, starting, false);
  assert.deepEqual(result.counts, { running: 1, stopped: 2, ready: 1, starting: 1, restarting: 0 });
  assert.deepEqual([...result.statuses.values()], ['running', 'stopped', 'ready', 'starting', 'stopped']);
  assert.equal(instanceStatusIndex(items, isCli, starting, true).counts.restarting, items.length);
});

test('provider filters use effective protocols and only the selected key’s model catalog', () => {
  const keys: CodexModelProviderApiKey[] = ['a', 'b', 'c'].map(id => ({
    id, apiKey: id, name: 'same display name', createdAt: 1, updatedAt: 1,
  }));
  keys[0].modelCatalog = ['key-a'];
  keys[1].modelCatalog = [];
  const provider: CodexModelProvider = {
    id: 'provider', name: 'example', baseUrl: '', supportsWebsockets: false,
    createdAt: 1, updatedAt: 1, modelCatalog: ['inherited'], apiKeys: keys,
  };
  assert.deepEqual(providerModels(provider, keys[0]), ['key-a']);
  assert.deepEqual(providerModels(provider, keys[1]), []);
  assert.deepEqual(providerModels(provider, keys[2]), ['inherited']);
  assert.deepEqual(providerModels(provider, null), ['inherited']);
  const claude = { ...provider, id: 'claude', wireApi: 'anthropic' as const };
  const chat = { ...provider, id: 'chat', wireApi: 'chat_completions' as const };
  const results = protocolIndex([provider, chat, claude], row => row.wireApi ?? 'responses');
  assert.deepEqual(results, { responses: [provider], chat_completions: [chat], anthropic: [claude] });
});
