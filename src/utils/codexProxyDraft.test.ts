import assert from 'node:assert/strict';
import test from 'node:test';
import type { CodexAccount } from '../types/codex';
import { codexProxyAccountName, filterProxyAccounts, proxyAccountLabels, proxyLocationFilters } from './codexProxyDraft';
import { maskSensitiveValue } from './privacy';

const accounts = ['alice', 'bob'].map((id) => ({
  id, account_name: 'Same team', email: `${id}@example.com`, account_note: `note-${id}`,
} as CodexAccount));

test('same-name proxy targets are searchable by login and note without bypassing exit filters', () => {
  const find = (search: string, filter: 'bound' | 'all' = 'all') => filterProxyAccounts(accounts, {
    search, filter, saved: (account) => account.id === 'bob' ? { protocol: 'http' } : null,
  }).map((account) => account.id);
  assert.deepEqual(find(' same TEAM '), ['alice', 'bob']);
  assert.deepEqual(find('ALICE@EXAMPLE.COM'), ['alice']);
  assert.deepEqual(find('note-bob'), ['bob']);
  assert.deepEqual(find('alice@', 'bound'), []);
  assert.deepEqual(find('team', 'bound'), ['bob']);
});

test('proxy confirmation labels resolve each part through privacy and never duplicate a login', () => {
  const account = accounts[0];
  assert.equal(proxyAccountLabels(account, codexProxyAccountName).full, 'Same team · alice@example.com');
  const masked = proxyAccountLabels(account, (entry) => maskSensitiveValue(codexProxyAccountName(entry), true));
  assert.equal(masked.full, [account.account_name, account.email].map((s) => maskSensitiveValue(s, true)).join(' · '));
  assert.doesNotMatch(JSON.stringify(masked), /Same team|alice@example/);
  for (const change of [{ account_name: 'Alice@example.com' }, { account_name: '' },
    { email: '' }, { auth_mode: 'apikey' }, { id: '__api_service__' }]) {
    assert.equal(proxyAccountLabels({ ...account, ...change }, codexProxyAccountName).secondary, '');
  }
});

test('locating a failure matches its ID and clears only filters that hide that account', () => {
  const saved = (account: CodexAccount) => account.id === 'bob' ? { protocol: 'http' } : null;
  const locate = (id: string, search: string, filter: 'bound' | 'unbound') =>
    proxyLocationFilters(accounts, id, search, filter, saved);
  assert.deepEqual(locate('bob', 'team', 'bound'), { search: 'team', filter: 'bound' });
  assert.deepEqual(locate('bob', 'alice@', 'bound'), { search: '', filter: 'bound' });
  assert.deepEqual(locate('bob', 'note-bob', 'unbound'), { search: 'note-bob', filter: 'all' });
  assert.deepEqual(locate('alice', 'bob@', 'bound'), { search: '', filter: 'all' });
  assert.equal(locate('removed', 'team', 'bound'), null);
});
