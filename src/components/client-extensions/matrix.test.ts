import test from 'node:test';
import assert from 'node:assert/strict';
import { Children, isValidElement, type ReactNode } from 'react';
import { loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';
import {
  buildPlan,
  byPlatform,
  menuOrder,
  expandImpact,
  filterRows,
  groupCounts,
  physicalGroups,
  readLayout,
  rowsFor,
  matrixColumnLimit,
  splitMatrixTitle,
  visibleWindow,
  type Row,
  type Target,
} from './matrix';
import { changedClients } from './reload';
import { buildSpec, editValues, parseMap, parseMcpJson } from './mcpForm';
import {
  COCKPIT_LIBRARY_SOURCE,
  type McpSnapshot,
  type SkillsSnapshot,
} from '../../types/clientExtensions';

function target(id: string, platform = 'codex', detected = true): Target {
  return {
    targetId: id,
    platformKey: platform,
    displayName: id,
    isInstance: true,
    isDefaultInstance: id === 'default',
    detected,
    supportsMcp: true,
    mcpReadOnly: false,
    mcpLocalDisable: false,
    mcpFormat: 'toml',
    mcpConfigPath: '/fixture/' + id + '/config.toml',
    skillsDirPath: '/fixture/' + id + '/skills',
    resolvedSkillsDirPath: '/fixture/' + id + '/skills',
    supportsSkills: true,
    skillsReadOnly: false,
    sharedSkillsGroupKey: id,
    sharedSkillsTargetIds: [id],
    readsAgentSkills: false,
  };
}
const targets = [
  target('default'),
  target('work'),
  target('test'),
  target('Claude', 'claude_code'),
  target('Kiro', 'kiro', false),
];
const spec = {
  transport: 'stdio' as const,
  command: 'node',
  args: ['-r', 'x'],
  cwd: null,
  url: null,
  bearerTokenEnvVar: null,
  env: { TEAM: 'A' },
  headers: {},
  disabled: false,
};
const mcp: McpSnapshot = {
  targets,
  warnings: [],
  entries: [
    {
      serverId: 'GitHub',
      isBuiltin: false,
      description: null,
      canonicalSpec: spec,
      hasVariantConflict: true,
      builtinAvailable: true,
      placements: [
        { targetId: 'default', enabled: true, spec, matchesCanonical: true },
        {
          targetId: 'work',
          enabled: false,
          spec: { ...spec, disabled: true, env: { TEAM: 'B' } },
          matchesCanonical: false,
        },
        { targetId: 'Claude', enabled: true, spec, matchesCanonical: true },
      ],
    },
    {
      serverId: 'playwright',
      isBuiltin: false,
      description: null,
      canonicalSpec: spec,
      hasVariantConflict: false,
      builtinAvailable: true,
      inLibrary: true,
      placements: [],
    },
  ],
};

test('MCP captures the new checkbox state before the queued save runs', async (t) => {
  const requests: unknown[] = [];
  const page = loadHookModule(new URL('../../pages/ClientExtensionsPage.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../components/layout/useSideNavEntries': { useSideNavEntries: () => ({ sidebarMenuEntries: [], moreMenuEntries: [] }) },
    '../components/SingleSelectDropdown': {},
    '../components/client-extensions/Elements': { targetName: () => 'client', targetPath: () => '/fixture' },
    '../components/client-extensions/MatrixDialogs': {},
    '../components/client-extensions/McpEditor': {},
    '../components/client-extensions/SkillImport': {},
    '../components/client-extensions/ReloadNotice': {},
    '../components/client-extensions/RowDetails': {},
    '../components/client-extensions/useInventory': {
      useInventory: () => ({ data: mcp, save: (run: () => void) => Promise.resolve().then(run) }),
    },
    '../services/clientExtensionsService': { toggleMcp: (request: object) => requests.push({ ...request }) },
  });
  t.after(page.unmount);
  const view = page.render(() => page.exports.default({ kind: 'mcp' }));
  type Input = { checked: boolean };
  type Toggle = { checked: boolean; onChange: (event: { target: Input; currentTarget: Input }) => void };
  type MatrixRow = {
    children?: ReactNode;
    row?: Row;
    control?: (row: Row, site: Target) => { props: { children: { props: Toggle } } };
  };
  function visit(children: ReactNode) {
    Children.forEach(children, child => {
      if (!isValidElement<MatrixRow>(child)) return;
      if (child.props.row?.id === 'GitHub' && child.props.control) {
        for (const site of targets.slice(0, 2)) {
          const toggle = child.props.control(child.props.row, site).props.children.props;
          const input = { checked: !toggle.checked };
          toggle.onChange({ target: input, currentTarget: input });
          input.checked = toggle.checked;
        }
      }
      visit(child.props.children);
    });
  }
  visit(view);
  await settlePromises();
  assert.deepEqual(requests, [
    { serverId: 'GitHub', targetId: 'default', enabled: false },
    { serverId: 'GitHub', targetId: 'work', enabled: true },
  ]);
});

test('platform focus leaves missing entries searchable, only explicit active filter removes them', () => {
  const rows = rowsFor(mcp);
  assert.equal(rows[0].platformCount, 2);
  assert.deepEqual(groupCounts(rows[0], targets.slice(0, 3)), { on: 1, total: 3, unknown: 0 });
  assert.deepEqual(
    filterRows(rows, '  PLAY ', false, null).map((r) => r.id),
    ['playwright'],
  );
  assert.equal(filterRows(rows, '', false, [targets[2]]).length, 0);
  assert.equal(filterRows(rows, '', true, null).length, 1);
  const unreadable = { ...targets[2], readError: 'bad TOML' };
  assert.equal(groupCounts(rows[0], [unreadable]).unknown, 1);
  assert.equal(buildPlan(rows, [unreadable], new Map(), false).changes, 0);
});

test('enabling in a batch never replaces a configured target or needs an unrelated source', () => {
  const rows = rowsFor(mcp);
  const plan = buildPlan(rows, targets.slice(0, 2), new Map(), false);
  assert.equal(plan.changes, 3);
  assert.equal(plan.missing.length, 0);
  assert.deepEqual(plan.mcp[0].targetIds, ['work']);
  assert.ok(plan.mcp.every((r) => r.enableOnly));
  assert.equal(plan.mcp[1].fromLibrary, true);
  assert.equal(buildPlan(rows, [targets[2]], new Map(), false).missing[0].id, 'GitHub');
  const explicit = buildPlan(rows, [targets[2]], new Map([['GitHub', 'work']]), false);
  assert.equal(explicit.mcp[0].spec.env.TEAM, 'B');
  assert.equal(explicit.mcp[0].spec.disabled, false);
  assert.equal(mcp.entries[0].placements[1].spec.disabled, true);
  const overwrite = buildPlan([rows[0]], [targets[0]], new Map([['GitHub', 'work']]), true);
  assert.equal(overwrite.overwrites, 1);
  assert.equal(overwrite.mcp[0].enableOnly, false);
});

test('skill order keeps the built-in pinned, counts platforms once per client and keeps filters usable', () => {
  const entry = (skillId: string, ids: string[]) => ({
    skillId, name: skillId, description: '', isBuiltin: skillId === 'cockpit-local', inLibrary: true,
    canonicalSourceTargetId: COCKPIT_LIBRARY_SOURCE, hasVariantConflict: skillId === 'z',
    placements: ids.map(targetId => ({
      targetId, isSharedLink: false, disabled: false, fileCount: 1, skillPath: 'x', contentHash: 'a', matchesCanonical: true,
    })),
  });
  const data: SkillsSnapshot = {
    targets, warnings: [], entries: [
      entry('z', ['work', 'Claude']), entry('b', ['default', 'work', 'test']),
      entry('a', []), entry('cockpit-local', []),
    ],
  };
  const ids = (rows: Row[]) => rows.map(row => row.id);
  assert.deepEqual(ids(rowsFor(data)), ['cockpit-local', 'a', 'b', 'z']);
  assert.deepEqual(ids(rowsFor(data, 'installed')), ['cockpit-local', 'b', 'z', 'a']);
  const byCount = rowsFor(data, 'platforms');
  assert.deepEqual(ids(byCount), ['cockpit-local', 'z', 'b', 'a']);
  assert.deepEqual(ids(filterRows(byCount, '', true, [targets[1]])), ['z']);
  const sources = [target('cache', 'plugin_cache'), target('shared', 'agents'), target('system', 'codex_system')];
  const inventory = {
    ...data,
    targets: [...targets, ...sources],
    entries: [...data.entries, entry('archive', sources.map(t => t.targetId))],
  };
  const ranked = rowsFor(inventory, 'installed');
  assert.deepEqual(ids(ranked), ['cockpit-local', 'b', 'z', 'a', 'archive']);
  assert.deepEqual(ids(ranked.filter(r => r.activeCount > 0)), ['b', 'z']);
  assert.equal(ranked.find(r => r.id === 'b')?.platformCount, 1);
  assert.deepEqual(ids(filterRows(ranked, 'archive', false, [sources[0]])), ['archive']);
});

test('shared skills group once for installation and show all affected names', () => {
  const pair = targets
    .slice(0, 2)
    .map((a) => ({ ...a, sharedSkillsGroupKey: 'shared', sharedSkillsTargetIds: ['default', 'work'] }));
  const snapshot: SkillsSnapshot = {
    targets: [...pair, targets[2]],
    warnings: [],
    entries: [
      {
        skillId: 'helper',
        name: 'Docs',
        description: 'extract',
        inLibrary: true,
        isBuiltin: false,
        hasVariantConflict: false,
        canonicalSourceTargetId: COCKPIT_LIBRARY_SOURCE,
        placements: [],
      },
    ],
  };
  const rows = rowsFor(snapshot);
  assert.equal(physicalGroups(snapshot.targets, 'skills').length, 2);
  assert.equal(physicalGroups(snapshot.targets, 'mcp').length, 3);
  const p = buildPlan(rows, snapshot.targets, new Map(), false);
  assert.equal(p.shared.length, 1);
  assert.deepEqual(expandImpact(p.shared[0], snapshot.targets, 'skills'), pair);
  assert.deepEqual(p.skills[0].targetIds, ['default', 'test']);
  assert.equal(p.skills[0].installOnly, true);
  snapshot.entries[0].placements.push({
    targetId: 'work',
    isSharedLink: true,
    disabled: false,
    fileCount: 1,
    skillPath: 'x',
    contentHash: 'A',
    matchesCanonical: true,
  });
  assert.equal(buildPlan(rowsFor(snapshot), [pair[1]], new Map(), false).changes, 0);
  const agents = { ...target('agents', 'agents'), sharedSkillsTargetIds: ['agents', 'zed'] };
  assert.equal(
    expandImpact(
      agents,
      [agents, { ...targets[0], readsAgentSkills: true }, target('zed', 'zed')],
      'skills',
    ).length,
    3,
  );
});

test('extension menus follow sidebar then More, with individual group children in their own positions', () => {
  const sidebar = [
    { targetPlatformId: null, platformIds: [] },
    { targetPlatformId: 'kiro', platformIds: ['kiro', 'codex'] },
    { targetPlatformId: 'claude_manager', platformIds: ['claude_manager'] },
  ];
  const order = menuOrder(sidebar, [
    { targetPlatformId: 'cursor', platformIds: ['cursor', 'windsurf'] },
    { targetPlatformId: 'codex', platformIds: ['codex'] },
  ]);
  assert.deepEqual(order, ['kiro', 'claude_manager', 'cursor', 'windsurf', 'codex']);
  const inventory = [...targets, target('desktop', 'claude_desktop'), target('shared', 'agents')];
  for (const kind of ['mcp', 'skills'] as const) {
    const columns = byPlatform(inventory, kind, order);
    assert.deepEqual(columns.map(c => c.key), ['kiro', 'claude_code', 'claude_desktop', 'codex', 'agents']);
    assert.deepEqual(columns[3].targets.map(t => t.targetId), ['default', 'work', 'test']);
    assert.deepEqual(visibleWindow(columns, ['codex'], 3, 0).columns.map(c => c.key),
      ['kiro', 'claude_code', 'codex']);
  }
  assert.deepEqual(readLayout(JSON.stringify({ order: ['codex'], pinned: ['kiro'], hidden: ['cursor'] })),
    { pinned: ['kiro'], hidden: ['cursor'] });
});

test('column pagination keeps pins and every unpinned platform reachable even in a narrow sheet', () => {
  const layout = { hidden: [], pinned: ['kiro'] };
  const groups = byPlatform(targets, 'mcp', ['kiro', 'codex', 'claude_manager']);
  assert.equal(groups.length, 3);
  assert.equal(groups[1].targets.length, 3);
  assert.deepEqual(
    visibleWindow(groups, layout.pinned, 2, 0).columns.map((c) => c.key),
    ['kiro', 'codex'],
  );
  assert.deepEqual(
    visibleWindow(groups, layout.pinned, 2, 1).columns.map((c) => c.key),
    ['kiro', 'claude_code'],
  );
  assert.equal(visibleWindow(groups, layout.pinned, 1, 2).columns[0].key, 'claude_code');
  assert.equal(visibleWindow([], [], 5, 4).index, 0);
  assert.deepEqual(readLayout('broken'), null);
  assert.deepEqual(readLayout(JSON.stringify(layout)), layout);
});

test('server editor round-trips credentials and args without trimming hidden values', () => {
  const original = {
    ...spec,
    args: ['two words', '', '尾空格 '],
    env: { A: '=x= ', B: 'line 1\nline 2' },
  };
  const values = editValues(original);
  assert.deepEqual(buildSpec(values, original), original);
  assert.deepEqual(
    parseMap('A=x=y\nB=\n__proto__=ok'),
    Object.fromEntries([
      ['A', 'x=y'],
      ['B', ''],
      ['__proto__', 'ok'],
    ]),
  );
  assert.equal(buildSpec({ ...values, env: 'bad' }), 'env');
  assert.equal(buildSpec({ ...values, command: '' }), 'command');
  assert.equal(buildSpec({ ...values, transport: 'http' }), 'url');
  assert.equal(parseMcpJson('{"mcpServers":{"one":{},"two":{}}}'), null);
  assert.equal(parseMcpJson('{"command":"test","env":{"a":false}}'), null);
  assert.equal(
    parseMcpJson('{"servers":{"web":{"httpUrl":"https://example.invalid/mcp"}}}')?.spec.transport,
    'http',
  );
  assert.equal(
    parseMcpJson('{"type":"sse","url":"https://example.invalid/events"}')?.spec.transport,
    'sse',
  );
});

test('missing CLI does not prevent enabling selected independent services', () => {
  const first = {
    ...mcp.entries[0],
    isBuiltin: true,
    inLibrary: true,
    builtinAvailable: false,
    hasVariantConflict: false,
  };
  const rows = rowsFor({ ...mcp, entries: [first, mcp.entries[1]] });
  const plan = buildPlan(rows, targets.slice(1, 3), new Map(), false);
  assert.equal(plan.unavailable, true);
  assert.deepEqual(
    plan.mcp.map((r) => r.targetIds),
    [['work'], ['work', 'test']],
  );
  assert.equal(plan.changes, 3);
  assert.deepEqual(plan.missing, []);
});

test('an unparseable active row appears as unknown without hiding adjacent entries', () => {
  const damaged = {
    ...mcp.entries[0],
    placements: [{ ...mcp.entries[0].placements[0], spec: { ...spec, command: null } }],
  };
  const rows = rowsFor({ ...mcp, entries: [damaged, mcp.entries[1]] });
  assert.deepEqual(groupCounts(rows[0], targets.slice(0, 3)), { on: 0, total: 3, unknown: 1 });
  assert.equal(rows[1].id, 'playwright');
});

test('reload skips untouched and failed writes, expanding shared profiles and agent skill readers', () => {
  const ids = ['default', 'work'];
  const shared = targets.slice(0, 2).map(t => ({ ...t, sharedSkillsTargetIds: ids }));
  const snapshot: SkillsSnapshot = {
    targets: [...shared, target('mine', 'claude_code')], entries: [], warnings: [],
    syncErrors: [{ targetId: 'mine', message: 'not writable' }],
  };
  assert.equal(changedClients('skills', snapshot).size, 0);
  const written = { ...snapshot, changedTargetIds: ['work'] };
  assert.deepEqual([...changedClients('skills', written).keys()], ids);
  assert.deepEqual([...changedClients('mcp', written).keys()], ['work']);
  const agent = {
    ...snapshot, changedTargetIds: ['agents'],
    targets: [target('agents', 'agents'), ...shared.map(t => ({...t, readsAgentSkills: true})), target('elsewhere')],
  };
  assert.deepEqual([...changedClients('skills', agent).keys()], ids);
});

test('narrow extension matrices keep the distinguishing end of names and leave room for controls', () => {
  assert.equal(matrixColumnLimit(760, false), 3);
  assert.equal(matrixColumnLimit(340, true), 1);
  assert.equal(matrixColumnLimit(1210, false), 8);
  const names = ['artifact-template-create', 'artifact-template-extract', '工作空间📚模板批量导入到当前账号'];
  const parts = names.map(splitMatrixTitle);
  assert.notEqual(parts[0][1], parts[1][1]);
  parts.forEach(([start, end], index) => {
    assert.equal(start + end, names[index]);
    assert.ok(end && start);
    assert.doesNotMatch(start, /[\uD800-\uDBFF]$/);
  });
  assert.deepEqual(splitMatrixTitle('short'), ['short', '']);
});
