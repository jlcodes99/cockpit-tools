import assert from 'node:assert/strict';
import test from 'node:test';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import {
  getCodexAccountGroups,
  assignAccountsToCodexGroup,
  editCodexGroupMembers,
  getCodexCustomQuotaRefreshAccountIdsByMinutes,
  getCodexInheritPlatformQuotaRefreshAccountIds,
  getCodexQuotaRefreshDisabledAccountIds,
  invalidateCodexGroupCache,
  resolveCodexAccountAutoRefreshMinutes,
  type CodexAccountGroup,
} from './codexAccountGroupService';

function group(id: string, minutes: number | null, ...accountIds: string[]): CodexAccountGroup {
  return { id, name: id, sortOrder: 0, createdAt: 1, accountIds, quotaAutoRefreshMinutes: minutes };
}

test('overlapping Codex groups agree on one refresh policy regardless of group order', async (t) => {
  const previous = Object.getOwnPropertyDescriptor(globalThis, 'window');
  const target = Object.assign(new EventTarget(), { crypto: globalThis.crypto });
  Object.defineProperty(globalThis, 'window', { configurable: true, value: target });
  t.after(() => {
    clearMocks();
    invalidateCodexGroupCache();
    if (previous) Object.defineProperty(globalThis, 'window', previous);
    else Reflect.deleteProperty(globalThis, 'window');
  });
  let updates = 0;
  target.addEventListener('config-updated', () => updates++);
  const disabled = group('disabled', -1, 'off');
  const groups = [
    group('fast', 5, 'off', 'overlap', 'custom', 'custom'),
    group('slow', 15, 'overlap'),
    group('inherit', null, 'off', 'overlap', 'default', 'legacy'),
    disabled,
    { id: 'old', name: 'old', accountIds: ['legacy'], quotaRefreshEnabled: false },
  ];
  let disk = groups;
  mockIPC((command) => {
    assert.equal(command, 'load_account_group_snapshot');
    return { data: JSON.stringify(disk), revision: 1 };
  });
  const ids = ['off', 'overlap', 'custom', 'default', 'legacy', 'ungrouped'];
  for (const order of [groups, groups.slice().reverse()]) {
    disk = order;
    const snapshot = await getCodexAccountGroups(true);
    assert.deepEqual(ids.map(id => resolveCodexAccountAutoRefreshMinutes(id, snapshot, 2)),
      [-1, 15, 5, 2, -1, 2]);
    assert.deepEqual(ids.map(id => resolveCodexAccountAutoRefreshMinutes(id, snapshot, -1)),
      [-1, 15, 5, -1, -1, -1]);
    assert.deepEqual(await getCodexQuotaRefreshDisabledAccountIds(), new Set(['off', 'legacy']));
    assert.deepEqual(await getCodexCustomQuotaRefreshAccountIdsByMinutes(),
      new Map([[5, ['custom']], [15, ['overlap']]]));
    assert.deepEqual(await getCodexInheritPlatformQuotaRefreshAccountIds(ids), ['default', 'ungrouped']);
  }
  groups[0].name = 'renamed';
  await getCodexAccountGroups(true);
  assert.equal(updates, 0);
  disabled.accountIds.push('overlap');
  await getCodexAccountGroups(true);
  assert.equal(updates, 1);
  assert.deepEqual(await getCodexCustomQuotaRefreshAccountIdsByMinutes(), new Map([[5, ['custom']]]));
});

test('join and exclusive move are separate one-write actions and membership edits merge external changes', async t => {
  const previous = Object.getOwnPropertyDescriptor(globalThis, 'window');
  Object.defineProperty(globalThis, 'window', { configurable: true, value: Object.assign(new EventTarget(), { crypto: globalThis.crypto }) });
  t.after(() => {
    clearMocks();
    invalidateCodexGroupCache();
    if (previous) Object.defineProperty(globalThis, 'window', previous);
    else Reflect.deleteProperty(globalThis, 'window');
  });
  let revision = 0;
  let groups = [group('keep', 5, 'a','b'), group('off', -1, 'a','b'), group('new', 30, 'prior')];
  mockIPC((command, args) => {
    if (command === 'load_account_group_snapshot') return { data: JSON.stringify(groups), revision };
    assert.equal(command, 'save_codex_account_groups');
    const { data, expectedRevision } = args as {data:string;expectedRevision:number};
    assert.equal(expectedRevision, revision);
    groups = JSON.parse(data);
    return ++revision;
  });
  await getCodexAccountGroups(true);
  const ids = () => groups.map(g => g.accountIds);
  await assignAccountsToCodexGroup('new', ['a']);
  assert.deepEqual(ids(), [['a','b'],['a','b'],['prior','a']]);
  await assignAccountsToCodexGroup('new', ['a','a'], 'exclusive');
  assert.deepEqual(ids(), [['b'],['b'],['prior','a']]);
  assert.equal(revision, 2);
  assert.deepEqual(await getCodexQuotaRefreshDisabledAccountIds(), new Set(['b']));
  const original = groups[2].accountIds.slice();
  groups[2].accountIds.push('cli');
  await getCodexAccountGroups(true);
  await editCodexGroupMembers('new', original, ['a','b'], 'exclusive');
  assert.deepEqual(ids(), [[],[],['a','cli','b']]);
  assert.equal(revision, 3);
  assert.equal(await assignAccountsToCodexGroup('deleted',['b'],'exclusive'), null);
  assert.equal(revision, 3);
});
