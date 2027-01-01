import assert from 'node:assert/strict';
import test from 'node:test';
import type { SideNavEntry } from '../layout/useSideNavEntries';
import { MENU_VISIBLE_PLATFORM_IDS, PLATFORM_PAGE_MAP, type PlatformId } from '../../types/platform';
import {
  workspaceQuery, moveWorkspacePin, partitionWorkspaceCatalog, readWorkspacePins, toggleWorkspacePin,
  workspaceCatalog, workspacePlatform, railPlatforms, setWorkspacePins,
  moveLayoutPins, pinsWithRelayPosition, relayLayoutPosition,
} from './workspaceNavigation';
import { accountRows, confirmedCurrent, filterWorkspaceAccounts, selectedWorkspaceAccount, workspaceAccountKey, workspaceMessage, workspaceReadScope, workspaceTagCounts } from './workspaceAccountModel';

function entry(id: PlatformId): SideNavEntry {
  return { id: `platform:${id}`, kind: 'platform', label: id, hidden: false, targetPlatformId: id,
    platformIds: [id], group: null };
}

test('the workspace covers every supported menu platform and aliases resolve to the correct platform shortcut', () => {
  const catalog = workspaceCatalog(MENU_VISIBLE_PLATFORM_IDS.map(entry));
  assert.equal(catalog.length, MENU_VISIBLE_PLATFORM_IDS.length);
  for (const platform of catalog) {
    assert.equal(platform.page, PLATFORM_PAGE_MAP[platform.id]);
    assert.equal(workspacePlatform(platform.page), platform.id);
  }
  assert.equal(workspacePlatform('claude-cli'), 'claude_manager');
  assert.equal(workspacePlatform('instances'), 'antigravity');
  assert.equal(workspacePlatform('antigravity-usage'), 'antigravity');
  assert.equal(workspacePlatform('antigravity-forecast'), 'antigravity');
  assert.equal(workspacePlatform('verification'), 'antigravity');
  assert.equal(workspacePlatform('settings'), undefined);
});

test('the directory preserves custom platform names, collapses duplicate shortcuts and never invents hidden group members', () => {
  const codex = entry('codex');
  const group: SideNavEntry = {
    ...codex, id: 'group:custom', label: 'Servers',
    group: { id: 'custom', name: 'Servers', defaultPlatformId: 'codex',
      iconKind: 'platform', platformIds: ['codex', 'codex_api_service'] },
  };
  const renamed = { ...codex, label: 'North', childIcon: { iconKind: 'custom' as const, iconPlatformId: codex.platformIds[0], iconCustomDataUrl: 'local' } };
  const catalog = workspaceCatalog([group, codex, renamed, entry('workbuddy_ai')]);
  assert.deepEqual(catalog.map(item => item.id), ['codex', 'workbuddy_ai']);
  assert.equal(catalog[0].group, 'Servers');
  assert.equal(catalog[0].entry.childIcon?.iconCustomDataUrl, 'local');
  assert.ok(workspaceQuery(' north  SERVER ')([catalog[0].entry.label, catalog[0].group]));
  assert.ok(!workspaceQuery('north east')([catalog[0].entry.label, catalog[0].group]));
});

test('workspace shortcuts keep unavailable positions, allow an empty list and do not inherit the legacy six-entry cap', () => {
  const ids = readWorkspacePins('["codex","gemini_desktop","antigravity","codex"]');
  const catalog = workspaceCatalog([entry('antigravity'), entry('codex'), entry('kiro')]);
  const { pinned, others } = partitionWorkspaceCatalog(catalog, ids);
  assert.deepEqual(pinned.map(item => item.id), ['codex', 'antigravity']);
  assert.deepEqual(others.map(item => item.id), ['kiro']);
  assert.deepEqual(moveWorkspacePin(ids, 'codex', 'antigravity'), ['antigravity', 'gemini_desktop', 'codex']);
  assert.deepEqual(ids, ['codex', 'gemini_desktop', 'antigravity']);
  assert.deepEqual(toggleWorkspacePin(ids, 'antigravity'), ['codex', 'gemini_desktop']);
  assert.deepEqual(toggleWorkspacePin(ids, 'kiro'), [...ids, 'kiro']);
  assert.deepEqual(readWorkspacePins('[]'), []);
  assert.deepEqual(readWorkspacePins('broken'), readWorkspacePins(null));
  assert.deepEqual(readWorkspacePins('[12]'), readWorkspacePins(null));
  assert.equal(partitionWorkspaceCatalog(workspaceCatalog(MENU_VISIBLE_PLATFORM_IDS.map(entry)), MENU_VISIBLE_PLATFORM_IDS).pinned.length,
    MENU_VISIBLE_PLATFORM_IDS.length);
});

test('a first row is not a current account and stale identities cannot take another account’s place', () => {
  const a = { id: 'a' };
  const b = { id: 'b' };
  assert.equal(confirmedCurrent([a, b]), null);
  assert.equal(confirmedCurrent([a], 'b', a), null);
  assert.equal(confirmedCurrent([a], ' b ', b), b);
  assert.equal(confirmedCurrent([a, b], 'b', { id: 'b' }), b);
  assert.equal(confirmedCurrent([], '  ', a), null);
});

test('the tag picker counts each row once and combines exact tags with platform, fuzzy search and account status', () => {
  const present = () => { throw new Error('search must not read quotas'); };
  const name = (item: { email: string }) => item.email;
  const rows = [
    ...accountRows('codex', [
      { id: 'a', email: 'alex', tags: ['store', 'store', 'east'] },
      { id: 'b', email: 'studio', tags: ['storefront'] },
    ], name, { current: 'a', present }),
    ...accountRows('claude_manager', [
      { id: 'a', email: 'alex', tags: ['store', 'west'] },
    ], name, { current: null, present }),
  ];
  assert.deepEqual([...workspaceTagCounts(rows, '')], [['store', 2], ['east', 1], ['storefront', 1], ['west', 1]]);
  assert.equal(workspaceTagCounts(rows, 'codex').get('store'), 1);
  assert.equal(filterWorkspaceAccounts(rows, new Map(), '', 'all', 'store').items.length, 3);
  const exact = filterWorkspaceAccounts(rows, new Map(), '', 'current', ' ALE ', 'store');
  assert.deepEqual(exact.items.map(workspaceAccountKey), ['codex:a']);
  assert.equal(exact.counts.all, 2);
  assert.equal(filterWorkspaceAccounts(rows, new Map(), 'codex', 'all', 'studio', 'store').items.length, 0);
});

test('search, status filters and comparisons keep platform identity even with the same imported ID', () => {
  const labels = new Map<PlatformId, string>([['codex', 'Codex'], ['claude_manager', 'Claude']]);
  const render = (item: { email: string }) => item.email;
  const present = () => { throw new Error('Filtering should never parse provider quotas'); };
  const rows = [
    ...accountRows('codex', [
      { id: 'a', email: 'alpha@example.test', tags: ['US', 'Work'] },
      { id: 'b', email: 'beta@example.test', requires_reauth: true, quota_error: {} },
    ], render, { current: 'b', recommended: { id: 'a' }, present, name: item => item.id === 'a' ? 'Pilot' : null }),
    ...accountRows('claude_manager', [
      { id: 'a', email: 'alpha@example.test', quota_query_last_error: 'provider offline' },
      { id: 'c', email: 'delta@example.test', quota_query_last_error: '  ' },
    ], render, { current: 'a', recommended: { id: 'a' }, present }),
  ];
  const all = filterWorkspaceAccounts(rows, labels, '', 'all', '');
  assert.deepEqual(all.counts, { all: 4, current: 2, recommended: 1, attention: 2 });
  assert.deepEqual(all.items.map(workspaceAccountKey), ['codex:b', 'claude_manager:a', 'codex:a', 'claude_manager:c']);
  const attention = filterWorkspaceAccounts(rows, labels, '', 'attention', '');
  assert.deepEqual(attention.items.map(row => row.issue), ['authorization', 'quotaError']);
  assert.equal(filterWorkspaceAccounts(rows, labels, 'codex', 'recommended', ' ALPHA  woRK Pilot ').items[0], rows[0]);
  assert.equal(filterWorkspaceAccounts(rows, labels, '', 'current', 'claude alpha').items[0], rows[2]);
  assert.equal(filterWorkspaceAccounts(rows, labels, 'codex', 'attention', 'delta').items.length, 0);
  assert.equal(selectedWorkspaceAccount(all.items, 'codex:a'), rows[0]);
  assert.equal(selectedWorkspaceAccount(all.items.slice(0, 2), 'codex:a'), undefined);
  assert.equal(selectedWorkspaceAccount(all.items, null), undefined);
  assert.equal(selectedWorkspaceAccount([], null), undefined);
  assert.equal(all.items[0].render(), 'beta@example.test');
});

test('filtering a large account list does not evaluate hidden rows or touch unrelated credential fields', () => {
  let projected = 0;
  const accounts = Array.from({ length: 10_000 }, (_, i) => ({
    id: String(i), email: `fixture-${i}@example.test`, tags: [i % 2 ? 'team' : 'home'],
    get token(): never { throw new Error('irrelevant credentials'); },
  }));
  const rows = accountRows('codex', accounts, () => null, {
    current: null,
    present: item => {
      projected++;
      return { id: item.id, displayName: item.email, planLabel: 'Test', planClass: 'test', quotaItems: [] };
    },
  });
  const hits = filterWorkspaceAccounts(rows, new Map([['codex', 'Codex']]), '', 'all', 'team codex');
  assert.equal(projected, 0);
  assert.equal(hits.items.length, 5000);
  hits.items.slice(0, 20).forEach(item => item.present());
  assert.equal(projected, 20);
});

test('a slow or failed read only affects the active platform and its shared data sources', () => {
  const hidden = new Set<PlatformId>(['codex', 'workbuddy_ai', 'trae', 'antigravity_ide']);
  const all = workspaceReadScope('', hidden);
  assert.ok(!all.has('codex') && !all.has('workbuddy_ai'));
  assert.ok(all.has('trae') && all.has('antigravity'));
  assert.deepEqual([...workspaceReadScope('claude_manager', hidden)], ['claude_manager']);
  assert.deepEqual([...workspaceReadScope('trae_solo_cn', hidden)], ['trae']);
  assert.deepEqual([...workspaceReadScope('antigravity_ide', new Set())], ['antigravity']);
  assert.deepEqual([...workspaceReadScope('codex_api_service', new Set())], []);
  assert.deepEqual([...workspaceReadScope('orca', new Set())], []);
});

test('diagnostics keep useful error details while masking embedded email addresses with the shared privacy function', () => {
  const message = 'Retry 2 (HTTP 429) for private+1@team.example.test or second@example.test.';
  assert.equal(workspaceMessage(message, () => 'masked'), 'Retry 2 (HTTP 429) for masked or masked.');
  assert.equal(workspaceMessage(message, address => address), message);
});


test('navigation keeps pin order, appends the current destination once and fills with visible accounts only', () => {
  const menu = workspaceCatalog([
    entry('codex'), entry('kiro'), { ...entry('trae'), hidden: true },
    entry('cursor'), entry('claude_manager'), entry('workbuddy'), entry('t3code'),
  ]);
  const pins = ['workbuddy', 'codex', 'orca'];
  const source = partitionWorkspaceCatalog(menu, pins);
  const available = new Set<PlatformId>(['claude_manager', 'trae', 'kiro', 'cursor']);
  const display = (current?: PlatformId) => railPlatforms(source, current, available, ['cursor']).map(item => item.id);
  assert.deepEqual(display('t3code'), ['workbuddy', 'codex', 't3code', 'kiro', 'claude_manager']);
  assert.deepEqual(display('codex'), ['workbuddy', 'codex', 'kiro', 'claude_manager']);
  assert.deepEqual(display('claude_manager'), display());
  assert.deepEqual(display('kiro'), display());
  assert.deepEqual(display('trae'), ['workbuddy', 'codex', 'trae', 'kiro', 'claude_manager']);
  assert.deepEqual(display('cursor'), ['workbuddy', 'codex', 'cursor', 'kiro', 'claude_manager']);
  assert.deepEqual(display(), ['workbuddy', 'codex', 'kiro', 'claude_manager']);
  assert.deepEqual(setWorkspacePins(pins, ['codex', 'kiro'], true), [...pins, 'kiro']);
  assert.deepEqual(setWorkspacePins(pins, ['workbuddy', 'codex'], false), ['orca']);
  assert.deepEqual(pins, ['workbuddy', 'codex', 'orca']);
});

test('adding any number of destinations changes only the natural list and does not remove the user selection', () => {
  const active = 'codex';
  for (let length = 1; length <= MENU_VISIBLE_PLATFORM_IDS.length; length++) {
    const ids = [...new Set([active, ...MENU_VISIBLE_PLATFORM_IDS.slice(0, length)] as const)];
    const catalog = workspaceCatalog(ids.map(entry));
    const source = partitionWorkspaceCatalog(catalog, [active]);
    for (const current of ids) {
      const positions = railPlatforms(source, current, new Set(ids), []);
      assert.deepEqual(positions.map(item => item.id), ids);
    }
  }
});

test('the relay inherits a previous layout position, including grouped platforms, without being an account source', () => {
  const relay: SideNavEntry = { id: 'feature:api-relay', kind: 'api-relay', label: 'Relay', group: null,
    targetPlatformId: null, platformIds: [], hidden: false };
  const pins = ['codex', 'codex_api_service', 'antigravity'];
  const entries = [entry('codex'), entry('codex_api_service'), entry('antigravity')];
  assert.deepEqual(pinsWithRelayPosition(pins, [relay, ...entries]), ['api-relay', ...pins]);
  assert.deepEqual(pinsWithRelayPosition(pins, entries), pins);
  const old = pinsWithRelayPosition(pins, [...entries.slice(0, 2), relay, entries[2]]);
  assert.deepEqual(old, ['codex', 'codex_api_service', 'api-relay', 'antigravity']);
  assert.equal(relayLayoutPosition(old, [['codex', 'codex_api_service'], ['antigravity']]), 1);
  assert.deepEqual(pinsWithRelayPosition(old, [relay, ...entries]), old);
  assert.deepEqual(workspaceCatalog([relay, ...entries]).map(row => row.id), pins);
});

test('dragging a relay or a neighboring group works in both directions and keeps unrelated pins in order', () => {
  const rows = [['api-relay'], ['codex', 'codex_api_service'], ['kiro'], ['trae'], ['antigravity']];
  for (let from = 0; from < rows.length; from++) {
    for (let to = 0; to < rows.length; to++) {
      const expected = rows.slice();
      expected.splice(to, 0, expected.splice(from, 1)[0]);
      assert.deepEqual(moveLayoutPins(rows.flat(), rows, from, to), expected.flat());
    }
  }
  const pins = ['api-relay', 'gemini_desktop', 'kiro', 'antigravity'];
  assert.deepEqual(moveLayoutPins(pins, rows, 0, 1), pins);
  assert.deepEqual(moveLayoutPins(pins, rows, 0, 3), ['gemini_desktop', 'kiro', 'api-relay', 'antigravity']);
  assert.deepEqual(moveWorkspacePin(pins, 'api-relay', 'kiro'), ['kiro', 'gemini_desktop', 'api-relay', 'antigravity']);
});

test('library sorting can override current-first without mixing platform keys or evaluating quotas', () => {
  const present = () => { throw new Error('sorting must not project provider quotas'); };
  const rows = [
    ...accountRows('codex', [
      { id: 'same', email: 'a', created_at: 1700000001, last_used: 1700000004 },
      { id: 'next', email: 'b', created_at: 1700000002, last_used: null },
    ], () => null, { current: 'next', present, name: account => account.id === 'same' ? 'Team 10' : 'Team 2' }),
    ...accountRows('gemini_desktop', [
      { id: 'same', email: 'Group 3', created_at: 1700000000000, last_used_at: 1700000005000 },
    ], () => null, { current: null, present }),
  ];
  const [first, current, other] = rows.map(workspaceAccountKey);
  const keys = (sort: string, order: string[] = []) => filterWorkspaceAccounts(
    rows, new Map(), '', 'all', '', '', sort, order,
  ).items.map(workspaceAccountKey);
  assert.deepEqual(keys('default'), [current, first, other]);
  assert.deepEqual(keys('platform'), [first, current, other]);
  assert.deepEqual(keys('created'), [current, first, other]);
  assert.deepEqual(keys('recent'), [other, first, current]);
  assert.deepEqual(keys('name'), [other, current, first]);
  assert.deepEqual(keys('custom', ['missing', other, first]), [other, first, current]);
  assert.deepEqual(keys('unknown'), [current, first, other]);
  assert.deepEqual(rows.map(workspaceAccountKey), [first, current, other]);
});
