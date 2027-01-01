import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';
import { mergeIdLists } from '../../utils/userMemory';
import type { PlatformId } from '../../types/platform';
import type { WorkspaceSearchRequest, WorkspaceSelection } from './WorkspaceProvider';
import { accountRows, type WorkspaceAccount } from './workspaceAccountModel';

const fixture = (id: PlatformId, address: string, key = 'same') => accountRows(id, [{
  id: key, email: address, tags: ['team'],
}], account => account.email, {
  current: null,
  present: account => ({
    id: account.id, displayName: account.email, planClass: 'plus', planLabel: 'Plus', quotaItems: [],
  }),
})[0];

const entries = [
  fixture('codex', 'alpha@example.test'),
  fixture('claude_manager', 'beta@example.test'),
  fixture('codex', 'gamma@example.test', 'page-2'),
];

// Inspect the returned elements and exercise their handlers in the in-memory hook scheduler.
function elements(tree: any): any[] {
  if (Array.isArray(tree)) return tree.flatMap(elements);
  if (!tree?.props) return [];
  return [tree, ...elements(tree.props.children)];
}

function workbench(previous: WorkspaceSelection | null = null, initialPrivate = false,
  memory = { sort: 'default', order: [] as string[], fail: false },
  hydrate: () => Promise<void> = async () => {}, scope: 'local' | 'remote' = 'local') {
  const listeners = new Set<() => void>();
  const selection = { current: previous };
  let searchRequest: WorkspaceSearchRequest | null = null;
  let privacy = initialPrivate;
  let accounts = entries;
  let page = 1;
  let pending: PlatformId[] = [];
  let unavailable: PlatformId[] = [];
  const opened: string[] = [];
  const visits: string[] = [];
  const noop = () => {};
  const hook = loadHookModule(new URL('./WorkspaceAccounts.tsx', import.meta.url), {
    '../../hooks/useDurableUiSetting': { useDurableUiSetting: () => memory.sort },
    '../../utils/userMemory': {
      USER_MEMORY_LISTS: { workspaceCustomSort: 'order' }, mergeIdLists,
      hydrateUserMemory: hydrate,
      readUserMemoryList: () => memory.order.slice(),
      subscribeUserMemory: (listener: () => void) => {
        listeners.add(listener);
        return () => listeners.delete(listener);
      },
      async restoreUserMemoryList(id: string, next: string[]) {
        assert.equal(id, 'order');
        if (memory.fail) throw new Error('offline');
        memory.order = [...next];
        listeners.forEach(listener => listener());
      },
    },
    '../../hooks/useStaticCountdownNow': { useStaticCountdownNow: () => 1234 },
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../PaginationControls': { PaginationControls: 'pagination' },
    '../SingleSelectDropdown': { SingleSelectDropdown: 'picker' },
    './WorkspaceSearch': { WorkspaceSearch: 'find' },
    './useWorkspaceCatalog': {
      WorkspaceIcon: 'icon',
      useWorkspaceCatalog: () => ({ catalog: [
        { id: 'codex', entry: { label: 'Office' }, group: 'Clients' },
        { id: 'kiro', entry: { label: 'Kiro' } },
        { id: 'codex_api_service', entry: { label: 'Gateway' } },
      ] }),
    },
    '../../utils/platformMeta': { getPlatformLabel: (id: string) => id, renderPlatformIcon: () => null },
    '../../hooks/usePagination': {
      buildPaginationPageSizeStorageKey: () => 'test',
      usePagination: ({ items }: { items: WorkspaceAccount[] }) => ({
        pageItems: items.slice((page - 1) * 2, page * 2), setPageSize: noop, pageSize: 2,
        setCurrentPage: (index: number) => { page = index; }, currentPage: page,
      }),
    },
    './WorkspaceProvider': {
      useWorkspace: () => ({ selection, scope, save: (_key: string, value: string) => { memory.sort = value; }, visit: (id: string) => visits.push(id), searchRequest, requestSearch: (next: null) => { searchRequest = next; } }),
    },
  });
  hook.render(() => hook.exports.WorkspaceAccounts({
    accounts, pending, unavailable, privacy, mask: (value: string) => privacy ? 'masked' : value,
    platform: '', setPlatform: noop, onBrowse: noop, onNavigate: (page: string) => opened.push(page),
  }));
  const nodes = () => elements(hook.flush());
  const byType = (name: string) => nodes().find(node => node.type === name || node.type.name === name)?.props;
  const byClass = (name: string) => nodes().filter(node => node.props.className?.split(' ').includes(name)).map(node => node.props);
  return {
    selection, opened, visits, byClass, byType, page: () => page, unmount: hook.unmount,
    data: (next: WorkspaceAccount[], loading: PlatformId[] = [], failed: PlatformId[] = []) => {
      accounts = next; pending = loading; unavailable = failed; hook.flush();
    },
    request: (text: string, options?: Omit<WorkspaceSearchRequest, 'text'>) => { searchRequest = { text, ...options }; hook.flush(); },
    hide: () => { privacy = true; hook.flush(); },
  };
}

test('compact meters follow the visible page and yield to expanded details', t => {
  const view = workbench();
  t.after(view.unmount);
  view.data(entries.map((row, index) => ({ ...row, present: () => ({
    ...row.present(), quotaItems: [{ key: 'primary', label: '5h', valueText: '0%', percentage: 0,
      quotaClass: 'low', resetAt: 1800000000 + index }],
  }) })));
  assert.equal(view.byType('WorkspaceMeter').now, 1234);
  assert.equal(view.byType('WorkspaceMeter').reset, 1800000000000);
  view.byClass('workspace-row-btn')[0].onClick();
  assert.equal(view.byType('WorkspaceMeter').reset, null);
  view.byType('pagination').onNextPage();
  assert.equal(view.byType('WorkspaceMeter').reset, 1800000002000);
});

test('comparison starts with the chosen row, survives pagination and never crosses platform IDs', t => {
  const view = workbench();
  t.after(view.unmount);
  assert.equal(view.byType('WorkspaceDetail'), undefined);
  view.byClass('workspace-compare-toggle')[1].onClick();
  assert.equal(view.byType('WorkspaceComparison').first, entries[1]);
  assert.equal(view.byType('WorkspaceComparison').second, undefined);
  view.byClass('workspace-row-btn')[0].onClick();
  assert.equal(view.byType('WorkspaceComparison').second, entries[0]);
  view.byType('pagination').onNextPage();
  assert.equal(view.byType('WorkspaceComparison').first, entries[1]);
  assert.equal(view.byType('WorkspaceComparison').second, undefined);
  view.byClass('workspace-compare-toggle')[0].onClick();
  assert.equal(view.byType('WorkspaceComparison').first, entries[1]);
  assert.equal(view.byType('WorkspaceComparison').second, entries[2]);
  view.byType('WorkspaceComparison').onClear();
  assert.equal(view.byType('WorkspaceComparison'), undefined);
});

test('returning to the list restores the exact identity and filter, including after a reordered read', t => {
  const first = workbench();
  first.byType('find').onChange('team');
  first.byClass('workspace-open-platform')[1].onClick();
  assert.deepEqual(first.opened, ['claude']);
  assert.deepEqual(first.visits, ['claude_manager']);
  first.unmount();
  const resumed = workbench(first.selection.current);
  t.after(resumed.unmount);
  assert.equal(resumed.byType('find').value, 'team');
  assert.equal(resumed.byType('WorkspaceDetail').account, entries[1]);
  resumed.data([entries[0], entries[2], entries[1]]);
  assert.equal(resumed.byType('WorkspaceDetail').account, entries[1]);
  assert.deepEqual(resumed.visits, []);
  resumed.byType('WorkspaceDetail').open();
  assert.deepEqual(resumed.visits, ['claude_manager']);
  assert.deepEqual(resumed.opened, ['claude']);
  resumed.request('alpha');
  assert.equal(resumed.byType('find').value, 'alpha');
  assert.equal(resumed.byType('WorkspaceDetail'), undefined);
  assert.equal(resumed.byClass('workspace-row-btn').length, 1);
});

test('privacy clears previous text and never retains new terms for a future visit', t => {
  const view = workbench();
  t.after(view.unmount);
  view.byType('find').onChange('beta@example.test');
  assert.equal(view.byType('find').value, 'beta@example.test');
  view.hide();
  assert.equal(view.byType('find').value, '');
  view.byType('find').onChange('alpha');
  assert.equal(view.byType('find').value, 'alpha');
  assert.equal(view.selection.current?.query, '');
  const previous = { filter: 'all' as const, query: 'private@example.test', selectedKey: null, reference: null };
  const masked = workbench(previous, true);
  t.after(masked.unmount);
  assert.equal(masked.byType('find').value, '');
});

test('all window widths open a single row in place and do not assign stale actions to another account', t => {
  const view = workbench();
  t.after(view.unmount);
  assert.equal(view.byType('WorkspaceDetail'), undefined);
  view.byClass('workspace-row-btn')[1].onClick();
  assert.equal(view.byType('WorkspaceDetail').account, entries[1]);
  view.data([entries[0]], ['claude_manager']);
  assert.equal(view.byType('WorkspaceDetail'), undefined);
  view.data(entries);
  assert.equal(view.byType('WorkspaceDetail').account, entries[1]);
  view.byClass('workspace-row-btn')[1].onClick();
  assert.equal(view.byType('WorkspaceDetail'), undefined);
});

test('an unfinished read, unavailable data, an empty account list and an empty search have distinct output', t => {
  const view = workbench();
  t.after(view.unmount);
  view.data([], ['codex']);
  assert.equal(view.byClass('workspace-skeleton').length, 1);
  view.data([], [], ['codex']);
  assert.equal(view.byType('h2').children, 'dashboard.readUnavailable');
  view.data([]);
  assert.equal(view.byType('h2').children, 'dashboard.noAccount');
  view.request('missing');
  assert.equal(view.byType('h2').children, 'workspaceUi.noMatches');
});

test('search includes platform aliases and group names, and the picker still offers empty account platforms', t => {
  const view = workbench();
  t.after(view.unmount);
  const options = Array.from(view.byType('picker').options, (option: { label: string }) => option.label);
  assert.ok(options.includes('Kiro') && options.includes('Office'));
  assert.ok(!options.includes('Gateway'));
  view.request('clients office codex gamma');
  assert.equal(view.byClass('workspace-row-btn').length, 1);
  view.byClass('workspace-row-btn')[0].onClick();
  assert.equal(view.byType('WorkspaceDetail').account, entries[2]);
});

test('opening a specific comparison from home resolves both identities even on different pages', t => {
  const view = workbench();
  t.after(view.unmount);
  view.request('', { selectedKey: 'codex:page-2', reference: 'codex:same' });
  assert.equal(view.byType('WorkspaceComparison').first, entries[0]);
  assert.equal(view.byType('WorkspaceComparison').second, entries[2]);
  assert.equal(view.byType('WorkspaceDetail'), undefined);
  view.request('', { filter: 'attention' });
  assert.equal(view.selection.current?.filter, 'attention');
  assert.equal(view.byType('WorkspaceComparison'), undefined);
  assert.equal(view.byType('WorkspaceDetail'), undefined);
  view.request('', { selectedKey: 'claude_manager:same' });
  assert.equal(view.byType('WorkspaceDetail').account, entries[1]);
});

test('a completed attention list is distinct from an unmatched search and an incomplete read', t => {
  const view = workbench();
  t.after(view.unmount);
  view.request('', { filter: 'attention' });
  assert.equal(view.byType('h2').children, 'workspaceUi.noAttention');
  assert.equal(view.byClass('workspace-empty-actions').length, 0);
  view.request('missing', { filter: 'attention' });
  assert.equal(view.byType('h2').children, 'workspaceUi.noMatches');
  assert.equal(view.byClass('workspace-empty-actions').length, 1);
  view.request('', { filter: 'attention' });
  view.data(entries, ['antigravity']);
  assert.equal(view.byClass('workspace-skeleton').length, 1);
  view.data(entries, [], ['antigravity']);
  assert.equal(view.byType('h2').children, 'dashboard.readUnavailable');
  view.data([{ ...entries[0], issue: 'quotaError' }]);
  assert.equal(view.byClass('workspace-row-btn').length, 1);
  assert.equal(view.byClass('workspace-library-clear').length, 0);
});

test('comparison header displays the linked source platform icon and label when planPlatform is set', t => {
  const hook = loadHookModule(new URL('./WorkspaceAccounts.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../PaginationControls': { PaginationControls: 'pagination' },
    '../SingleSelectDropdown': { SingleSelectDropdown: 'picker' },
    './WorkspaceSearch': { WorkspaceSearch: 'find' },
    './useWorkspaceCatalog': {
      WorkspaceIcon: 'icon',
      useWorkspaceCatalog: () => ({ catalog: [] }),
    },
    '../../utils/platformMeta': {
      getPlatformLabel: (id: string) => (id === 'antigravity' ? 'Antigravity' : 'Codex'),
      renderPlatformIcon: () => null,
    },
    '../../hooks/usePagination': {
      buildPaginationPageSizeStorageKey: () => 'test',
      usePagination: () => ({ pageItems: [], setPageSize: () => {}, pageSize: 2, setCurrentPage: () => {}, currentPage: 1 }),
    },
    './WorkspaceProvider': {
      useWorkspace: () => ({ selection: { current: null }, visit: () => {}, searchRequest: null, requestSearch: () => {} }),
    },
  });
  t.after(hook.unmount);

  const linkedAccount: WorkspaceAccount = {
    ...fixture('codex', 'linked@example.test', 'linked-ag'),
    present: () => ({
      id: 'linked-ag',
      displayName: 'linked@example.test',
      planClass: 'pro',
      planLabel: 'PRO',
      planPlatform: 'antigravity',
      quotaItems: [],
    }),
  };

  const sources = new Map<PlatformId, any>([
    ['codex', { id: 'codex', entry: { label: 'Codex' } }],
    ['antigravity', { id: 'antigravity', entry: { label: 'Antigravity' } }],
  ]);

  hook.render(() => hook.exports.WorkspaceComparison({
    first: entries[0],
    second: linkedAccount,
    sources,
    mask: (value: string) => value,
    onClear: () => {},
  }));

  const cols = elements(hook.flush()).filter(node => node.props.className === 'workspace-compare-col');
  assert.equal(cols.length, 2);
  const labels = cols.map(col =>
    elements(col).find(node => node.props.className === 'workspace-account-meta')
      .props.children.find((child: any) => child?.type === 'span')?.props.children
  );
  assert.deepEqual(labels, ['Codex', 'Antigravity']);
  const iconPlatforms = cols.map(col =>
    elements(col).find(node => node.props.className === 'workspace-account-meta')
      .props.children[0].props.platform.id
  );
  assert.deepEqual(iconPlatforms, ['codex', 'antigravity']);
});

test('custom library order persists across pages and skips hidden or unloaded accounts', async t => {
  const memory = { sort: 'default', order: ['codex:same', 'kiro:offline', 'claude_manager:same', 'codex:page-2'], fail: false };
  const view = workbench(null, false, memory);
  t.after(view.unmount);
  view.byClass('workspace-library-sort')[0].onChange('custom');
  assert.equal(view.byClass('workspace-move-up')[0].disabled, true);
  view.byClass('workspace-move-down')[1].onClick();
  await settlePromises();
  assert.equal(view.page(), 2);
  assert.equal(view.byClass('workspace-move-down')[0].disabled, true);
  assert.deepEqual(memory.order, ['codex:same', 'kiro:offline', 'codex:page-2', 'claude_manager:same']);

  view.byType('find').onChange('codex');
  view.byClass('workspace-move-down')[0].onClick();
  await settlePromises();
  assert.deepEqual(memory.order, ['codex:page-2', 'kiro:offline', 'codex:same', 'claude_manager:same']);
  const resumed = workbench(null, false, memory);
  t.after(resumed.unmount);
  assert.equal(resumed.byClass('workspace-library-sort')[0].value, 'custom');
  assert.equal(resumed.byClass('workspace-move-down').length, 0);
  resumed.byClass('workspace-row-btn')[0].onClick();
  assert.equal(resumed.byType('WorkspaceDetail').account, entries[2]);
});

test('a failed manual move leaves the saved library order intact and can be retried', async t => {
  const memory = { sort: 'default', order: [] as string[], fail: true };
  const view = workbench(null, false, memory);
  t.after(view.unmount);
  view.byClass('workspace-library-sort')[0].onChange('custom');
  view.byClass('workspace-move-down')[0].onClick();
  await settlePromises();
  assert.equal(view.byType('p').children, 'workspaceUi.saveFailed');
  assert.deepEqual(memory.order, []);
  memory.fail = false;
  view.byClass('workspace-move-down')[0].onClick();
  await settlePromises();
  assert.equal(view.byType('p'), undefined);
  assert.deepEqual(memory.order, ['claude_manager:same', 'codex:same', 'codex:page-2']);
});

test('first move preserves order loaded from disk after the click', async t => {
  const memory = { sort: 'default', order: [] as string[], fail: false };
  const view = workbench(null, false, memory, async () => {
    memory.order = ['codex:same', 'kiro:offline', 'codex:page-2', 'claude_manager:same'];
  });
  t.after(view.unmount);
  view.byClass('workspace-library-sort')[0].onChange('custom');
  view.byClass('workspace-move-down')[0].onClick();
  await settlePromises();
  assert.deepEqual(memory.order, ['claude_manager:same', 'kiro:offline', 'codex:page-2', 'codex:same']);
});

test('remote library does not offer or reset a local custom order', t => {
  const memory = { sort: 'custom', order: ['kiro:offline', 'codex:same'], fail: false };
  const view = workbench(null, false, memory, undefined, 'remote');
  t.after(view.unmount);
  const picker = view.byClass('workspace-library-sort')[0];
  assert.equal(picker.value, 'default');
  assert.equal(picker.options.some((item: { value: string }) => item.value === 'custom'), false);
  assert.equal(view.byClass('workspace-move-up').length, 0);
  assert.equal(memory.sort, 'custom');
});
