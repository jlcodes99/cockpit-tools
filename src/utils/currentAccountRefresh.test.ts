import assert from 'node:assert/strict';
import test from 'node:test';
import { resolveCurrentAccountRefreshDescription } from './currentAccountRefresh.ts';

test('resolveCurrentAccountRefreshDescription prioritizes active Quota Capsule for antigravity', () => {
  assert.deepEqual(
    resolveCurrentAccountRefreshDescription({
      platform: 'antigravity',
      autoRefreshAvailable: true,
      quotaCapsuleSyncActive: true,
      fallbackMinutes: '5',
    }),
    {
      key: 'settings.general.currentAccountRefreshManagedByQuotaCapsule',
      minutes: 5,
    },
  );

  assert.deepEqual(
    resolveCurrentAccountRefreshDescription({
      platform: 'antigravity',
      autoRefreshAvailable: false,
      quotaCapsuleSyncActive: true,
      fallbackMinutes: '-1',
    }),
    {
      key: 'settings.general.currentAccountRefreshQuotaCapsuleActiveDisabledFallback',
    },
  );
});

test('resolveCurrentAccountRefreshDescription falls back cleanly when inactive or other platforms', () => {
  assert.deepEqual(
    resolveCurrentAccountRefreshDescription({
      platform: 'antigravity',
      autoRefreshAvailable: true,
      quotaCapsuleSyncActive: false,
      fallbackMinutes: '2',
    }),
    {
      key: 'settings.general.currentAccountRefreshItemDesc',
    },
  );

  assert.deepEqual(
    resolveCurrentAccountRefreshDescription({
      platform: 'codex',
      autoRefreshAvailable: false,
      quotaCapsuleSyncActive: true,
      fallbackMinutes: '1',
    }),
    {
      key: 'settings.general.currentAccountRefreshRequiresAutoRefresh',
      fallback: '需先开启“配额自动刷新”后，才能设置当前账号刷新。',
    },
  );
});
