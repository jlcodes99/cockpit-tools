import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { GeminiDesktopAccount } from '../../types/geminiDesktop';
import {
  filterGeminiAccounts,
  GEMINI_NO_TAG,
  GEMINI_UNKNOWN_PLAN,
  groupGeminiAccounts,
  readGeminiOverviewPreferences,
  type GeminiOverviewPreferences,
} from './geminiAccountOverviewModel';

function makeAccount(overrides: Partial<GeminiDesktopAccount> & { id: string }): GeminiDesktopAccount {
  return {
    email: `${overrides.id}@example.com`,
    display_name: null,
    user_alias: overrides.id,
    plan_tier: null,
    source_antigravity_plan: null,
    is_workspace_user: false,
    auth_source: 'oauth',
    pending_oauth: false,
    needs_reauth: false,
    has_refresh_token: true,
    has_local_snapshot: true,
    tags: [],
    note: null,
    usage: null,
    created_at: 1700000000,
    updated_at: 1700000000,
    last_switched_at: null,
    ...overrides,
  };
}

test('multi-plan and multi-tag filtering supports unknown plans and untagged accounts', () => {
  const accounts = [
    makeAccount({ id: 'a1', plan_tier: 'TIER1', tags: ['work'] }),
    makeAccount({ id: 'a2', plan_tier: 'TIER2', tags: ['personal'] }),
    makeAccount({ id: 'a3', plan_tier: null, tags: [] }),
  ];

  const basePrefs: GeminiOverviewPreferences = {
    view: 'cards',
    plans: [],
    tags: [],
    sort: 'default',
    groupByTag: false,
  };

  assert.deepEqual(
    filterGeminiAccounts(accounts, { ...basePrefs, plans: ['TIER1', GEMINI_UNKNOWN_PLAN] }, '', (v) => v, {})
      .map((a) => a.id),
    ['a1', 'a3'],
  );

  assert.deepEqual(
    filterGeminiAccounts(accounts, { ...basePrefs, tags: ['work', GEMINI_NO_TAG] }, '', (v) => v, {})
      .map((a) => a.id),
    ['a1', 'a3'],
  );
});

test('groupGeminiAccounts splits accounts by tag and puts untagged accounts in GEMINI_NO_TAG', () => {
  const accounts = [
    makeAccount({ id: 'a1', tags: ['alpha', 'beta'] }),
    makeAccount({ id: 'a2', tags: [] }),
  ];

  const grouped = groupGeminiAccounts(accounts, {
    view: 'cards',
    plans: [],
    tags: [],
    sort: 'default',
    groupByTag: true,
  });

  assert.deepEqual(
    grouped.map((g) => [g.tag, g.accounts.map((a) => a.id)]),
    [
      ['alpha', ['a1']],
      ['beta', ['a1']],
      [GEMINI_NO_TAG, ['a2']],
    ],
  );
});

test('readGeminiOverviewPreferences migrates legacy single-string plan and tag filters', () => {
  const storage = new Map<string, string>();
  const originalStorage = globalThis.localStorage;
  Object.defineProperty(globalThis, 'localStorage', {
    configurable: true,
    value: {
      getItem: (key: string) => storage.get(key) ?? null,
      setItem: (key: string, value: string) => storage.set(key, value),
    },
  });
  try {
    storage.set(
      'agtools.gemini_desktop.overview.v1',
      JSON.stringify({ view: 'list', plan: 'TIER1', tag: 'work', sort: 'created', groupByTag: true }),
    );
    assert.deepEqual(readGeminiOverviewPreferences(), {
      view: 'list',
      plans: ['TIER1'],
      tags: ['work'],
      sort: 'created',
      groupByTag: true,
    });
  } finally {
    Object.defineProperty(globalThis, 'localStorage', {
      configurable: true,
      value: originalStorage,
    });
  }
});
