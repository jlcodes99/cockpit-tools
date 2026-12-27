import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';
import { paginationLayoutKey } from '../../hooks/usePagination';

const modeKey = 'agtools.workspace.enabled.v1';
const previous = 'agtools.side_nav.layout.v1';

function setupCache(initial?: string) {
  const cache = new Map<string, string>();
  if (initial) cache.set('agtools.workspace.boot', initial);
  const localStorage = {
    get length() { return cache.size; },
    key: (index: number) => [...cache.keys()][index] ?? null,
    getItem: (key: string) => cache.get(key) ?? null,
    setItem: (key: string, value: string) => cache.set(key, value),
    removeItem: (key: string) => cache.delete(key),
  };
  const changes: Array<{ key: string; value: string; expectedRevision: number; result: ReturnType<typeof deferred<unknown>> }> = [];
  const api = loadHookModule(new URL('../../utils/durableUiSettings.ts', import.meta.url), {
    '@tauri-apps/api/core': {
      invoke(command: string, args: { key: string; value: string; expectedRevision: number; legacy: Record<string, string> }) {
        if (command === 'migrate_ui_preference_values') {
          assert.equal(args.legacy[modeKey], undefined);
          assert.equal(args.legacy['agtools.workspace.boot'], undefined);
          return Promise.resolve({ values: { [previous]: 'original' } });
        }
        assert.equal(command, 'update_ui_preference');
        const result = deferred<unknown>();
        changes.push({ ...args, result });
        return result.promise;
      },
    },
  }, { localStorage }).exports as typeof import('../../utils/durableUiSettings');
  return { api, cache, changes };
}

test('retired shell choices cannot change the workspace and are not exported', async () => {
  const { api, cache } = setupCache('1');
  await api.hydrateDurableUiSettings();
  api.applyDurableUiSnapshot({ values: {
    [modeKey]: '0', [api.WORKSPACE_GUIDE_KEY]: '1', [api.CODEX_API_ENTRY_GUIDE_KEY]: '1',
    [api.WORKSPACE_PINS_KEY]: '[]', [api.WORKSPACE_COLLAPSE_KEY]: '1',
  } }, true);
  assert.equal(api.readDurableUiSetting(api.WORKSPACE_PINS_KEY), '[]');
  assert.equal(cache.get('agtools.workspace.boot'), '1');
  const backup = await api.exportDurableUiSettings();
  assert.equal(backup[modeKey], undefined);
  assert.equal(backup[api.WORKSPACE_GUIDE_KEY], undefined);
  assert.equal(backup[api.CODEX_API_ENTRY_GUIDE_KEY], undefined);
  assert.equal(backup[api.WORKSPACE_PINS_KEY], '[]');
  assert.equal(backup[api.WORKSPACE_COLLAPSE_KEY], '1');
});

test('missing layout choices inherit the active layout without replacing existing choices or private filters', () => {
  for (const prior of ['0', '1', '2']) {
    const { api } = setupCache();
    const top = '{"order":["providers","overview"]}';
    const base = 'agtools.codex.accounts_overview_filters.';
    const old = {
      [modeKey]: prior,
      'agtools.side_nav.classic_collapsed.v1': '1',
      'agtools.workspace.codex.top_layout.v1': top,
      'agtools.workspace.pins.v1': '["codex"]',
      'agtools.codex.top_layout.v1': '{"order":["sessions"]}',
      'agtools.codex.accounts.overview_layout_mode': 'compact',
      [base + 'workspace_view_mode']: '"list"',
      'agtools.trae.accounts_overview_filters.view_mode': '"grid"',
      'agtools.trae.accounts_overview_filters.workspace_view_mode': '"list"',
      'agtools.dashboard.accounts_page_size': '50',
      'agtools.workspace_dashboard.accounts_page_size': '100',
      'agtools.claude.accounts_view_mode': 'list',
      [api.WORKSPACE_GUIDE_KEY]: '1',
      [api.WORKSPACE_PINS_KEY]: '[]',
      'agtools.trae.accounts_overview_filters.v2_view_mode': '"compact"',
    };
    const snapshot = { values: old };
    api.applyDurableUiSnapshot(snapshot, true);
    const read = api.readDurableUiSetting;
    assert.equal(read(api.WORKSPACE_GUIDE_KEY), '1');
    assert.equal(read(api.WORKSPACE_COLLAPSE_KEY), '1');
    assert.equal(read(api.WORKSPACE_PINS_KEY), '[]');
    assert.equal(read(api.WORKSPACE_CODEX_TOP_KEY), prior === '1' ? top : '{"order":["sessions"]}');
    assert.equal(read('agtools.codex.accounts_overview_filters.v2_view_mode'), prior === '1' ? '"list"' : '"compact"');
    assert.equal(read('agtools.claude.accounts_overview_filters.v2_view_mode'), '"list"');
    assert.equal(read('agtools.trae.accounts_overview_filters.v2_view_mode'), '"compact"');
    const page = paginationLayoutKey('agtools.dashboard.accounts_page_size');
    assert.equal(read(page), prior === '1' ? '100' : '50');
    assert.equal(paginationLayoutKey('codex-image-account-picker-page-size'), 'codex-image-account-picker-page-size');
    api.applyDurableUiSnapshot({ values: { [page]: '20' }, revisions: { [page]: 2 } });
    api.applyDurableUiSnapshot(snapshot, true);
    assert.equal(read(page), '20');
    assert.ok(!Object.prototype.hasOwnProperty.call(old, page));
  }
});

test('pin edits stay ordered through rapid updates and roll back only the failed write', async () => {
  const { api, changes } = setupCache();
  const key = api.WORKSPACE_PINS_KEY;
  api.applyDurableUiSnapshot({ values: { [modeKey]: '1', 'agtools.workspace.pins.v1': '["kiro"]' } }, true);
  assert.equal(api.readDurableUiSetting(key), '["kiro"]');
  const first = api.saveDurableUiSetting(key, '["codex"]', true);
  const second = api.saveDurableUiSetting(key, '["codex","kiro"]', true);
  await settlePromises();
  assert.equal(changes.length, 1);
  assert.equal(changes[0].expectedRevision, 0);
  assert.equal(api.readDurableUiSetting(key), '["codex","kiro"]');
  changes[0].result.resolve({ values: { [key]: '["codex"]' }, revisions: { [key]: 1 } });
  await first;
  assert.equal(changes[1].expectedRevision, 1);
  changes[1].result.reject(new Error('disk unavailable'));
  await assert.rejects(second, /disk unavailable/);
  assert.equal(api.readDurableUiSetting(key), '["codex"]');
  await assert.rejects(api.saveDurableUiSetting(key, '[true]'), /invalid_ui_preference/);
});
