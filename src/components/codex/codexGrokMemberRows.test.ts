import assert from 'node:assert/strict';
import test from 'node:test';
import type { CodexAccount } from '../../types/codex';
import type { GrokAccount } from '../../types/grok';
import { groupLegacyGrokMemberBindings, selectCodexLocalAccessMemberRows } from './codexGrokMemberRows';

const codex = { id: 'codex', auth_mode: 'apikey' } as CodexAccount;
const source = { id: 'source' } as GrokAccount;
const proxy = { id: 'proxy', auth_mode: 'apikey', upstream_grok_account_id: source.id } as CodexAccount;
const row = { ...proxy, id: 'grok:source' };
const input = {
  codexAccounts: [codex, proxy], grokRows: [row], grokAccounts: [source],
  manageGrok: true, showCodexPlatform: true, showGrokPlatform: true,
  restrictFreeAccounts: false, isSelected: (account: CodexAccount) => account.id === proxy.id,
};
const ids = (rows: CodexAccount[]) => rows.map((account) => account.id);

test('Grok rows loaded after the Codex list are immediately selectable without duplicating proxies', () => {
  assert.deepEqual(ids(selectCodexLocalAccessMemberRows({ ...input, grokRows: [], grokAccounts: [] })), ['codex', 'proxy']);
  assert.deepEqual(ids(selectCodexLocalAccessMemberRows(input)), ['codex', 'grok:source']);
});

test('platform changes independently filter the latest Codex and Grok rows', () => {
  assert.deepEqual(ids(selectCodexLocalAccessMemberRows({ ...input, showCodexPlatform: false })), ['grok:source']);
  assert.deepEqual(ids(selectCodexLocalAccessMemberRows({ ...input, showGrokPlatform: false })), ['codex']);
});

test('a proxy remains removable when its Grok source has been deleted', () => {
  assert.deepEqual(ids(selectCodexLocalAccessMemberRows({ ...input, grokAccounts: [], grokRows: [] })), ['codex', 'proxy']);
});

test('legacy Grok bindings with the same email show once and retain all saved member IDs', () => {
  const first = { ...proxy, id: 'first', email: 'Person@example.com' };
  const second = { ...first, id: 'second', email: 'person@example.com', upstream_grok_account_id: 'other-old-source' };
  const distinct = { ...second, id: 'distinct', email: 'distinct@example.com' };
  const codexAccounts = [first, second, distinct];
  const legacyGrokBindings = groupLegacyGrokMemberBindings(codexAccounts, []);
  const selectedEndpointIds = new Set([second.id]);
  const options = { ...input, codexAccounts, grokAccounts: [], grokRows: [], legacyGrokBindings, selectedEndpointIds };
  assert.deepEqual(ids(selectCodexLocalAccessMemberRows(options)), ['second', 'distinct']);
  assert.deepEqual(legacyGrokBindings.get(second.id), ['first', 'second']);
  assert.deepEqual(ids(selectCodexLocalAccessMemberRows({ ...options, showGrokPlatform: false })), []);
});

test('matching email does not merge available Grok sources or bindings whose sources have not loaded', () => {
  const first = { ...proxy, email: 'person@example.com' };
  const second = { ...first, id: 'other', upstream_grok_account_id: 'other-source' };
  const accounts = [first, second];
  assert.equal(groupLegacyGrokMemberBindings(accounts, null).size, 0);
  assert.equal(groupLegacyGrokMemberBindings(accounts, [source, { ...source, id: 'other-source' }]).size, 0);
  const apiRows = accounts.map(({ upstream_grok_account_id, ...account }) => ({ ...account, api_base_url: 'https://shared.example.com/v1' }));
  assert.deepEqual(ids(selectCodexLocalAccessMemberRows({ ...input, codexAccounts: apiRows, grokRows: [] })), ['proxy', 'other']);
});

test('filtering a source row does not bring back its hidden proxy', () => {
  assert.deepEqual(ids(selectCodexLocalAccessMemberRows({ ...input, grokRows: [] })), ['codex']);
});

test('the Free filter hides non-members and keeps joined Free accounts visible', () => {
  const free = { ...input.codexAccounts[0], id: 'free', plan_type: 'free' };
  const joined = { ...free, id: 'joined-free' };
  const members = {
    ...input, codexAccounts: [free, joined], grokRows: [],
    restrictFreeAccounts: true, isSelected: (account: CodexAccount) => account.id === joined.id,
  };
  assert.deepEqual(ids(selectCodexLocalAccessMemberRows(members)), [joined.id]);
  assert.deepEqual(
    ids(selectCodexLocalAccessMemberRows({ ...members, restrictFreeAccounts: false })),
    [free.id, joined.id],
  );
});
