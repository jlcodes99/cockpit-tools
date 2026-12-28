import assert from 'node:assert/strict';
import test from 'node:test';
import type { CodexAccount } from '../types/codex';
import {
  accountMatchesCodexImageTagFilters,
  collectCodexImageAccountTags,
  imageAccountIdsForTag,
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
    account('b', { tags: ['常用', '生图', '降智'] }),
    account('c', { tags: undefined }),
  ];
  const tags = collectCodexImageAccountTags(accounts);
  assert.deepEqual([...tags].sort(), [...['常用', '生图', '降智']].sort());
  assert.equal(new Set(tags).size, tags.length);
});

test('accountMatchesCodexImageTagFilters uses OR across selected tags and ignores case', () => {
  const target = account('a', { tags: [' 常用 ', '生图'] });
  assert.equal(accountMatchesCodexImageTagFilters(target, []), true);
  assert.equal(accountMatchesCodexImageTagFilters(target, ['生图']), true);
  assert.equal(accountMatchesCodexImageTagFilters(target, ['常用', '降智']), true);
  assert.equal(accountMatchesCodexImageTagFilters(target, ['降智']), false);
  assert.equal(accountMatchesCodexImageTagFilters(account('b'), ['生图']), false);
});

test('imageAccountIdsForTag selects only accounts eligible for the current image model', () => {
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
  const accounts = [oauth, free, api26, api2];
  assert.equal(isImageGenerationEligibleAccount(oauth, 'gpt-image-2.6'), true);
  assert.equal(isImageGenerationEligibleAccount(free, 'gpt-image-2.6'), false);
  assert.deepEqual(imageAccountIdsForTag(accounts, ' 生图 ', 'gpt-image-2.6'), ['oauth', 'api26']);
  assert.deepEqual(imageAccountIdsForTag(accounts, '不存在', 'gpt-image-2.6'), []);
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
