import { loadHookModule } from '../../tests/helpers/reactHookHarness';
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

test('WorkBuddy AI keeps independent schedules and overrides for the same email', () => {
  const settings = new Map<string, string>();
  const api = loadHookModule(new URL('./currentAccountRefresh.ts', import.meta.url), {
    './durableUiSettings': {
      readDurableUiSetting: (key: string) => settings.get(key),
      previewDurableUiSetting: (key: string, value: string) => settings.set(key, value),
    },
  }).exports as typeof import('./currentAccountRefresh');
  settings.set(api.CURRENT_ACCOUNT_REFRESH_STORAGE_KEY, JSON.stringify({ workbuddy: 17 }));
  const old = api.loadCurrentAccountRefreshMinutesMap();
  assert.equal(old.workbuddy_ai, 1);
  api.saveCurrentAccountRefreshMinutesMap({ ...old, workbuddy_ai: 10081 });
  const saved = api.loadCurrentAccountRefreshMinutesMap();
  assert.equal(saved.workbuddy, 17);
  assert.equal(saved.workbuddy_ai, 10080);
  const email = 'same@example.org';
  api.setAccountRefreshMinutes('workbuddy', email, -1);
  api.setAccountRefreshMinutes('workbuddy_ai', email, 1440);
  assert.equal(api.getAccountRefreshMinutes('workbuddy', email, 17), -1);
  assert.equal(api.getAccountRefreshMinutes('workbuddy_ai', email, 1), 1440);
  api.removeAccountRefreshOverride('workbuddy_ai', email);
  assert.equal(api.getAccountRefreshMinutes('workbuddy_ai', email, saved.workbuddy_ai), 10080);
  assert.equal(api.getAccountRefreshMinutes('workbuddy', email, 17), -1);
});
