import assert from 'node:assert/strict';
import test from 'node:test';
import type { CodexAccount } from '../../../types/codex';
import type { CodexWakeupModelPreset } from '../../../types/codexWakeup';
import { useCodexPelicanStore } from '../../../stores/useCodexPelicanStore';
import { pelicanAccountRows, filterPelicanAccounts, togglePelicanVisible } from './pelicanSetupModel';
import { parsePelicanModels, sortedPelicanModels } from './pelicanModelDefaults';

const accounts = [
  { id:'a', email:'a@example.test', account_alias:'Office', tags:['Project'], account_note:'For testing' },
  { id:'b', email:'b@example.test' },
] as CodexAccount[];
const groups = [{ id:'g', name:'Team X', sortOrder: 1, createdAt: 1, quotaAutoRefreshMinutes:-1, accountIds:['a'] }];

test('Pelican filtering and selection stay scoped and never expose a masked search term', () => {
  const rows = pelicanAccountRows(accounts, groups, value => value);
  for (const keyword of ['team x','Office','example.test','testing','Project']) {
    assert.deepEqual(filterPelicanAccounts(rows, keyword, 'g', 'Project').map(row => row.account.id), ['a']);
  }
  assert.equal(rows[0].disabledRefresh, true);
  assert.deepEqual(filterPelicanAccounts(rows, '', '__ungrouped__', '').map(row => row.account.id), ['b']);
  const selected = togglePelicanVisible(new Set(['b']), ['a']);
  assert.deepEqual([...selected], ['b','a']);
  assert.deepEqual([...togglePelicanVisible(selected, ['a'])], ['b']);
  const masked = pelicanAccountRows(accounts, groups, () => '***');
  assert.equal(filterPelicanAccounts(masked, 'office', '', '').length, 0);
  assert.doesNotMatch([masked[0].name, ...masked[0].context, ...masked[0].details].join(), /Office|Team X|Project|testing|example/);
});

test('Pelican presets sort independently and manual IDs survive a mode switch', t => {
  const original = ['old','gpt-6.3','gpt-6.10','gpt-5.4'].map(model => ({model})) as CodexWakeupModelPreset[];
  assert.equal(sortedPelicanModels(original)[0].model, 'gpt-6.10');
  assert.equal(original[0].model, 'old');
  const saved = parsePelicanModels('{"pinned":{"model":"custom","effort":"low"},"last":{"model":"last","effort":"high"}}');
  assert.equal(saved.pinned?.model, 'custom');
  assert.equal(saved.last?.effort, 'high');
  const store = useCodexPelicanStore;
  t.after(() => store.setState(store.getInitialState(), true));
  store.getState().updateDraft({model:'benchmark-custom',effort:'medium'});
  store.getState().setTestMode('fingerprint');
  store.getState().updateDraft({model:'fp-custom'});
  store.getState().setFingerprintEffort('minimal');
  store.getState().setTestMode('benchmark');
  assert.equal(store.getState().draft.model, 'benchmark-custom');
  assert.equal(store.getState().draft.effort, 'medium');
  store.getState().setTestMode('fingerprint');
  assert.equal(store.getState().draft.model, 'fp-custom');
  assert.equal(store.getState().fingerprintEffort, 'minimal');
});
