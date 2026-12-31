import assert from 'node:assert/strict';
import test from 'node:test';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import {
  getCodexAccountGroups,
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
