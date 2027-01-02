import assert from 'node:assert/strict';
import test from 'node:test';
import type { CodexAccount } from '../types/codex';
import {
  accountMatchesCodexImageTagFilters,
  collectCodexImageAccountTags,
  groupImageAccountIdsByTag,
  toggleMatchingImageAccounts,
  isImageGenerationEligibleAccount,
} from './codexImageAccounts';
import {
  createCodexOverviewAccountComparator,
  filterAndSortCodexOverviewAccounts,
} from './codexAccountOverview';

function account(id: string, overrides: Partial<CodexAccount> = {}): CodexAccount {
  return {
    id,
    email: `${id}@example.com`,
    auth_mode: 'oauth',
    plan_type: 'plus',
    tokens: { id_token: '', access_token: '' },
    created_at: 1,
    last_used: 1,
    ...overrides,
  } as CodexAccount;
}

test('collectCodexImageAccountTags trims, lowercases and deduplicates tags', () => {
  const accounts = [
    account('a', { tags: [' 生图 ', '常用', ''] }),
    account('b', { tags: ['常用', '生图', '草稿'] }),
    account('c', { tags: undefined }),
  ];
  const tags = collectCodexImageAccountTags(accounts);
  assert.deepEqual([...tags].sort(), [...['常用', '生图', '草稿']].sort());
  assert.equal(new Set(tags).size, tags.length);
});

test('accountMatchesCodexImageTagFilters uses OR across selected tags and ignores case', () => {
  const target = account('a', { tags: [' 常用 ', '生图'] });
  assert.equal(accountMatchesCodexImageTagFilters(target, new Set([])), true);
  assert.equal(accountMatchesCodexImageTagFilters(target, new Set(['生图'])), true);
  assert.equal(accountMatchesCodexImageTagFilters(target, new Set(['常用', '草稿'])), true);
  assert.equal(accountMatchesCodexImageTagFilters(target, new Set(['草稿'])), false);
  assert.equal(accountMatchesCodexImageTagFilters(account('b'), new Set(['生图'])), false);
});

test('tag selection follows model eligibility and excludes filtered pins', () => {
  const oauth = account('oauth', { tags: ['生图'], plan_type: 'plus' });
  const free = account('free', { tags: ['生图'], plan_type: 'free' });
  const api26 = account('api26', {
    auth_mode: 'apikey',
    tags: ['生图'],
    api_model_catalog: ['gpt-image-2.6'],
  });
  const api2 = account('api2', {
    auth_mode: 'apikey',
    tags: ['生图'],
    api_model_catalog: ['gpt-image-2'],
  });
  const hidden = account('hidden', { pinned: true, tags: ['生图', 'hidden'] });
  const accounts = [oauth, free, api26, api2, hidden];
  assert.equal(isImageGenerationEligibleAccount(oauth, 'gpt-image-2.6'), true);
  assert.equal(isImageGenerationEligibleAccount(free, 'gpt-image-2.6'), false);
  const eligible = accounts.filter((item) => isImageGenerationEligibleAccount(item, 'gpt-image-2.6'));
  const groups = groupImageAccountIdsByTag(eligible.filter((item) => item.id !== hidden.id));
  assert.deepEqual(groups.get('生图'), ['oauth', 'api26']);
  assert.equal(groups.has('hidden'), false);
});

test('batch toggles are idempotent across duplicate tags, pages and hidden selections', () => {
  const matches = Array.from({ length: 51 }, (_, i) => account(String(i), { tags: [' Work ', 'work'] }));
  const ids = groupImageAccountIdsByTag(matches).get('work')!;
  assert.equal(ids.length, 51);
  const result = toggleMatchingImageAccounts(['outside', '0'], ids);
  assert.deepEqual(result, ['outside', ...ids]);
  assert.deepEqual(toggleMatchingImageAccounts(result, ids), ['outside']);
  assert.deepEqual(toggleMatchingImageAccounts(result, []), result);
});

test('pinned accounts sort first under normal and custom sort modes', () => {
  const a = account('a', { created_at: 100 });
  const pinned = account('b', { created_at: 1, pinned: true });
  const c = account('c', { created_at: 200 });
  const compareCreated = createCodexOverviewAccountComparator({
    sortBy: 'created_at',
    sortDirection: 'desc',
    customSortOrder: [],
    currentAccountId: null,
    resolveSubscriptionTimestamp: () => null,
  });
  assert.deepEqual([a, c, pinned].sort(compareCreated).map((item) => item.id), ['b', 'c', 'a']);

  const compareCustom = createCodexOverviewAccountComparator({
    sortBy: 'custom',
    sortDirection: 'desc',
    customSortOrder: ['a', 'c'],
    currentAccountId: null,
    resolveSubscriptionTimestamp: () => null,
  });
  assert.deepEqual([a, c, pinned].sort(compareCustom).map((item) => item.id), ['b', 'a', 'c']);
});

test('ungrouped overview respects other filters and reuses the resolved account id', () => {
  const ungrouped = account('free', { tags: ['tag'] });
  const grouped = account('view', { tags: ['tag'] });
  const run = (activeGroupId: string | null) => filterAndSortCodexOverviewAccounts({
    accounts: [grouped, ungrouped, account('other', { pinned: true })],
    groups: [{ id: 'g', name: 'Group', accountIds: ['source', 'removed'], createdAt: 1,
      sortOrder: 0, quotaAutoRefreshMinutes: null }],
    activeGroupId,
    searchQuery: '',
    filterTypes: [],
    tagFilter: ['tag'],
    groupFilter: [],
    resolveAccountId: item => item.id === 'view' ? 'source' : item.id,
    resolveDisplayName: item => item.email,
    compareAccounts: () => 0,
  }).map(item => item.id);
  assert.deepEqual(run('__ungrouped__'), ['free']);
  assert.deepEqual(run('g'), ['view']);
  assert.deepEqual(run('missing'), []);
  assert.deepEqual(run(null), ['view', 'free']);
});

test('account overview filters still exclude pinned accounts that do not match', () => {
  const pinned = account('pinned', { tags: ['生图'], pinned: true });
  const other = account('other', { tags: ['正常'] });
  const result = filterAndSortCodexOverviewAccounts({
    accounts: [pinned, other],
    groups: [],
    searchQuery: '',
    filterTypes: [],
    tagFilter: ['正常'],
    groupFilter: [],
    activeGroupId: null,
    resolveDisplayName: (item) => item.email,
    compareAccounts: () => 0,
  });
  assert.deepEqual(result.map((item) => item.id), ['other']);
});
