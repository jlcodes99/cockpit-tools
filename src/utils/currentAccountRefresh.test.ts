import assert from 'node:assert/strict';
import test from 'node:test';
import { resolveCurrentAccountRefreshDescription, sanitizeCurrentAccountRefreshMinutes } from './currentAccountRefresh.ts';

test('resolveCurrentAccountRefreshDescription prioritizes active Quota Capsule for antigravity', () => {
  assert.equal(
    resolveCurrentAccountRefreshDescription({
      platform: 'antigravity',
      autoRefreshAvailable: true,
      quotaCapsuleSyncActive: true,
    }),
    'settings.general.currentAccountRefreshManagedByQuotaCapsule',
  );

  assert.equal(
    resolveCurrentAccountRefreshDescription({
      platform: 'antigravity',
      autoRefreshAvailable: false,
      quotaCapsuleSyncActive: true,
    }),
    'settings.general.currentAccountRefreshQuotaCapsuleActiveDisabledFallback',
  );
});

test('resolveCurrentAccountRefreshDescription falls back cleanly when inactive or other platforms', () => {
  assert.equal(
    resolveCurrentAccountRefreshDescription({
      platform: 'antigravity',
      autoRefreshAvailable: true,
      quotaCapsuleSyncActive: false,
    }),
    'settings.general.currentAccountRefreshItemDesc',
  );

  assert.equal(
    resolveCurrentAccountRefreshDescription({
      platform: 'codex',
      autoRefreshAvailable: false,
      quotaCapsuleSyncActive: true,
    }),
    'settings.general.currentAccountRefreshRequiresAutoRefresh',
  );
});

test('WorkBuddy accepts daily and weekly refresh schedules without changing other platforms', () => {
  assert.equal(sanitizeCurrentAccountRefreshMinutes(1440, 'workbuddy'), 1440);
  assert.equal(sanitizeCurrentAccountRefreshMinutes(10080, 'workbuddy'), 10080);
  assert.equal(sanitizeCurrentAccountRefreshMinutes(10081, 'workbuddy'), 10080);
  assert.equal(sanitizeCurrentAccountRefreshMinutes(1440, 'codex'), 999);
});
