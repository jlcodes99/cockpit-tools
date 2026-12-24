import assert from 'node:assert/strict';
import { test } from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';
import { createGeneralSaveCoordinator } from './settings/generalSaveCoordinator';

type GeneralConfigPatch = Record<string, unknown>;

async function settingsFixture(scope?: {
  replayEffects?: boolean;
  groups?: () => Promise<{ id: string }[]>;
  codexAccounts?: () => Promise<never[]>;
}) {
  let saved: GeneralConfigPatch = {
    auto_refresh_minutes: 5,
    language: 'en',
    theme: 'light',
    theme_color: 'default',
  };
  const writes: { updates: GeneralConfigPatch; result: ReturnType<typeof deferred<void>> }[] = [];
  const alerts: string[] = [];
  let notifications = 0;
  let currentLanguage = 'en';
  const attributes = new Map<string, string>();
  let nextTimerId = 1;
  const timers = new Map<number, () => void>();
  const window = Object.assign(new EventTarget(), {
    setTimeout(callback: () => void) {
      const id = nextTimerId++;
      timers.set(id, callback);
      return id;
    },
    clearTimeout(id: number) { timers.delete(id); },
    matchMedia: () => new EventTarget(),
  });
  const noAccounts = async () => [];
  const t = (key: string) => key;
  const coordinator = createGeneralSaveCoordinator();
  const mountController = () => {
    const h = loadHookModule(new URL('./SettingsPage.tsx', import.meta.url), {
      'react-i18next': { useTranslation: () => ({ t }) },
      '@tauri-apps/api/core': {
        async invoke(command: string, args: { updates: GeneralConfigPatch }) {
          switch (command) {
            case 'get_general_config': return { ...saved };
            case 'get_network_config':
            case 'get_diagnostics_config':
            case 'get_update_settings':
            case 'grok_get_cli_status': return {};
            case 'get_available_terminals': return ['system'];
            case 'patch_update_settings': return;
            case 'patch_general_config': {
              const result = deferred<void>();
              const updates = { ...args.updates };
              writes.push({ updates, result });
              await result.promise;
              saved = { ...saved, ...updates };
              return;
            }
            default: throw new Error(`Unexpected command: ${command}`);
          }
        },
      },
      '@tauri-apps/api/app': { getVersion: async () => '1.5.9' },
      '@tauri-apps/api/webview': { getCurrentWebview: () => ({ setZoom: async () => {} }) },
      '../components/antigravity/AntigravityDesktopSettings': { readAntigravityDesktopSettings: () => ({}) },
      '../components/codex/CodexAccountPlanBadge': {},
      '../hooks/useAntigravityQuotaCapsuleSyncStatus': { useAntigravityQuotaCapsuleSyncStatus: () => false },
      '../hooks/useAntigravityRuntimeTarget': { useAntigravityRuntimeTarget: () => null },
      '../hooks/useEscClose': { useEscClose: () => {} },
      '../hooks/usePlatformRuntimeSupport': { usePlatformRuntimeSupport: () => false },
      '../i18n': {
        changeLanguage: async (language: string) => { currentLanguage = language; },
        getCurrentLanguage: () => currentLanguage,
        normalizeLanguage: (language: string) => language.toLowerCase(),
      },
      '../services/accountService': { listAccounts: noAccounts },
      '../services/accountGroupService': { getAccountGroups: scope?.groups ?? noAccounts },
      '../services/antigravityWakeupStateService': {
        WAKEUP_TASKS_UPDATED: 'wakeup-tasks-updated',
        loadAntigravityWakeupState: async () => ({}),
        hasActiveWakeupQuotaReset: () => false,
      },
      '../services/codexAccountGroupService': { getCodexAccountGroups: noAccounts },
      '../services/codexService': { listCodexAccounts: scope?.codexAccounts ?? noAccounts },
      '../components/layout/useSideNavEntries': {
        useSideNavEntries: () => ({
          sidebarMenuEntries: [{ targetPlatformId: 't3code', platformIds: ['t3code'] }],
          moreMenuEntries: [{ targetPlatformId: 'codex', platformIds: ['codex'] }],
        }),
      },
      '../stores/useSideNavLayoutStore': {
        useSideNavLayoutStore: (select: (state: { mode: string; setMode: () => void }) => unknown) =>
          select({ mode: 'classic', setMode: () => {} }),
      },
      '../utils/claudeQuotaDisplayPreference': { setClaudeQuotaDisplayRemainingEnabled() {} },
      './SettingsPageView': {},
      './settings/PlatformSettingsSection': {},
      './settings/SettingsPresetDropdowns': {},
      './settings/generalSaveCoordinator': { defaultGeneralSaveCoordinator: coordinator },
    }, {
      window,
      document: { documentElement: { setAttribute: (name: string, value: string) => attributes.set(name, value) } },
      CustomEvent,
      alert: (message: string) => alerts.push(message),
      console: { ...console, error() {} },
    });
    h.render(() => h.exports.useSettingsPageController());
    if (scope?.replayEffects) h.replayEffects();
    return h;
  };
  let harness = mountController();
  const controls = () => harness.flush() as ReturnType<typeof import('./SettingsPage').useSettingsPageController>;
  await settlePromises();
  assert.equal(controls().generalLoaded, true);
  window.addEventListener('config-updated', (event) => {
    if (event instanceof CustomEvent) notifications += 1;
  });

  return {
    controls,
    alerts,
    attributes,
    writes,
    currentLanguage: () => currentLanguage,
    notifications: () => notifications,
    saved: () => saved,
    externalChange(updates: GeneralConfigPatch) {
      saved = { ...saved, ...updates };
      window.dispatchEvent(new Event('config-updated'));
    },
    nativeLanguageEvent(language: string, persisted = false) {
      if (persisted) saved = { ...saved, language };
      const event = new CustomEvent('general-language-sync-requested', {
        detail: { language },
        cancelable: true,
      });
      if (window.dispatchEvent(event)) currentLanguage = language;
    },
    failAfterWriting(index: number) {
      const { updates, result } = writes[index];
      saved = { ...saved, ...updates };
      result.reject(new Error('simulated native side effect failure'));
    },
    async flushDebounce() {
      for (const [id, callback] of timers) {
        timers.delete(id);
        callback();
      }
      await settlePromises();
    },
    reopen() {
      harness.unmount();
      harness = mountController();
    },
  };
}

test('StrictMode effect replay loads general settings and saves the first edit', async () => {
  const fixture = await settingsFixture({ replayEffects: true });
  await fixture.flushDebounce();
  assert.equal(fixture.writes.length, 0);

  fixture.controls().setThemeColor('nord');
  fixture.controls();
  await fixture.flushDebounce();
  assert.deepEqual(fixture.writes.map(({ updates }) => updates), [{ theme_color: 'nord' }]);
  fixture.writes[0].result.resolve();
  await settlePromises();
  assert.equal(fixture.saved().theme_color, 'nord');
  assert.equal(fixture.notifications(), 1);
});

test('general settings saves an edit reverted while the previous value is being written', async () => {
  const fixture = await settingsFixture();
  fixture.controls().setThemeColor('nord');
  fixture.controls();
  await fixture.flushDebounce();
  assert.deepEqual(fixture.writes.map(({ updates }) => updates), [{ theme_color: 'nord' }]);

  fixture.controls().setThemeColor('default');
  fixture.controls();
  fixture.controls().setActiveTab('network');
  fixture.controls();
  await fixture.flushDebounce();
  assert.equal(fixture.writes.length, 1);

  fixture.writes[0].result.resolve();
  await settlePromises();
  assert.deepEqual(fixture.writes[1]?.updates, { theme_color: 'default' });
  assert.equal(fixture.notifications(), 0);
  fixture.writes[1].result.resolve();
  await settlePromises();
  assert.equal(fixture.saved().theme_color, 'default');
  assert.equal(fixture.notifications(), 1);
  fixture.controls().setActiveTab('general');
  assert.equal(fixture.controls().themeColor, 'default');
});

test('general settings sends only the next changed field and preserves external updates', async () => {
  const fixture = await settingsFixture();
  fixture.controls().setThemeColor('nord');
  fixture.controls();
  await fixture.flushDebounce();

  fixture.externalChange({ theme: 'dark' });
  fixture.controls().setReducedMotionEnabled(true);
  fixture.controls();
  await fixture.flushDebounce();
  fixture.writes[0].result.resolve();
  await settlePromises();
  assert.deepEqual(fixture.writes[1]?.updates, { reduced_motion_enabled: true });
  fixture.writes[1].result.resolve();
  await settlePromises();
  assert.equal(fixture.controls().theme, 'dark');
  assert.equal(fixture.saved().theme_color, 'nord');
  assert.equal(fixture.saved().reduced_motion_enabled, true);
});

test('a failed save does not reload over the next edit while it is waiting to be saved', async () => {
  const fixture = await settingsFixture();
  fixture.controls().setThemeColor('nord');
  fixture.controls();
  await fixture.flushDebounce();

  fixture.controls().setThemeColor('tokyo-night');
  fixture.controls();
  fixture.writes[0].result.reject(new Error('simulated save failure'));
  await settlePromises();
  assert.equal(fixture.controls().themeColor, 'tokyo-night');
  assert.equal(fixture.alerts.length, 1);

  await fixture.flushDebounce();
  assert.deepEqual(fixture.writes[1]?.updates, { theme_color: 'tokyo-night' });
  fixture.writes[1].result.resolve();
  await settlePromises();
  assert.equal(fixture.saved().theme_color, 'tokyo-night');
});

test('a queued reversal accounts for a write whose native side effect failed after saving', async () => {
  const fixture = await settingsFixture();
  fixture.controls().setThemeColor('nord');
  fixture.controls();
  await fixture.flushDebounce();

  fixture.controls().setThemeColor('default');
  fixture.controls();
  await fixture.flushDebounce();
  fixture.failAfterWriting(0);
  await settlePromises();

  assert.equal(fixture.saved().theme_color, 'nord');
  assert.deepEqual(fixture.writes[1]?.updates, { theme_color: 'default' });
  fixture.writes[1].result.resolve();
  await settlePromises();
  assert.equal(fixture.saved().theme_color, 'default');
});

test('a final failed write restores the saved color and the next edit can save', async () => {
  const fixture = await settingsFixture();
  fixture.controls().setThemeColor('nord');
  fixture.controls();
  await fixture.flushDebounce();

  fixture.writes[0].result.reject(new Error('simulated save failure'));
  await settlePromises();
  assert.equal(fixture.controls().themeColor, 'default');
  assert.equal(fixture.attributes.get('data-theme-color'), 'default');

  fixture.controls().setReducedMotionEnabled(true);
  fixture.controls();
  await fixture.flushDebounce();
  assert.deepEqual(fixture.writes[1]?.updates, { reduced_motion_enabled: true });
  fixture.writes[1].result.resolve();
  await settlePromises();
  assert.equal(fixture.saved().reduced_motion_enabled, true);
});

test('an earlier native language notification cannot replace a newer language edit', async () => {
  const fixture = await settingsFixture();
  fixture.controls().setLanguage('zh-cn');
  fixture.controls();
  await fixture.flushDebounce();
  assert.deepEqual(fixture.writes[0]?.updates, { language: 'zh-cn' });

  fixture.controls().setLanguage('ja');
  fixture.controls();
  fixture.nativeLanguageEvent('zh-cn');
  assert.equal(fixture.currentLanguage(), 'ja');
  assert.equal(fixture.controls().language, 'ja');

  fixture.writes[0].result.resolve();
  await settlePromises();
  await fixture.flushDebounce();
  assert.deepEqual(fixture.writes[1]?.updates, { language: 'ja' });
  fixture.writes[1].result.resolve();
  await settlePromises();

  fixture.nativeLanguageEvent('zh-cn');
  await settlePromises();
  assert.equal(fixture.controls().language, 'ja');
  assert.equal(fixture.currentLanguage(), 'ja');
  assert.equal(fixture.saved().language, 'ja');
});

test('a native language change updates idle settings without another write', async () => {
  const fixture = await settingsFixture();
  fixture.nativeLanguageEvent('ja', true);
  await settlePromises();
  assert.equal(fixture.controls().language, 'ja');
  assert.equal(fixture.currentLanguage(), 'ja');
  assert.equal(fixture.notifications(), 1);
  await fixture.flushDebounce();
  assert.deepEqual(fixture.writes, []);
});

test('external config reload waits while the user is replacing a numeric value', async () => {
  const fixture = await settingsFixture();
  fixture.controls().setThemeColor('nord');
  fixture.controls();
  fixture.externalChange({ theme: 'dark' });
  fixture.controls().setAutoRefresh('');
  fixture.controls();
  await fixture.flushDebounce();

  assert.equal(fixture.controls().autoRefresh, '');
  assert.equal(fixture.controls().themeColor, 'nord');
  assert.equal(fixture.writes.length, 0);

  fixture.controls().setAutoRefresh('7');
  fixture.controls();
  await fixture.flushDebounce();
  assert.deepEqual(fixture.writes[0]?.updates, { auto_refresh_minutes: 7, theme_color: 'nord' });
  fixture.writes[0].result.resolve();
  await settlePromises();
  assert.equal(fixture.controls().autoRefresh, '7');
  assert.equal(fixture.controls().themeColor, 'nord');
  assert.equal(fixture.controls().theme, 'dark');
});

test('in-flight save completion does not reload an empty numeric field', async () => {
  const fixture = await settingsFixture();
  fixture.controls().setThemeColor('nord');
  fixture.controls();
  await fixture.flushDebounce();
  fixture.externalChange({ theme: 'dark' });
  fixture.controls().setAutoRefresh('');
  fixture.controls();

  fixture.writes[0].result.resolve();
  await settlePromises();
  assert.equal(fixture.controls().autoRefresh, '');
  assert.equal(fixture.notifications(), 0);

  fixture.controls().setAutoRefresh('5');
  fixture.controls();
  await settlePromises();
  assert.equal(fixture.controls().theme, 'dark');
  assert.equal(fixture.notifications(), 1);
});

test('reopening settings after unmount waits for pending writes so reverting to the initial value still saves', async () => {
  const fixture = await settingsFixture();
  fixture.controls().setThemeColor('nord');
  fixture.controls();

  // Unmount before the 300ms debounce timer fires and immediately reopen settings.
  fixture.reopen();
  await settlePromises();
  assert.equal(fixture.writes.length, 1);
  assert.deepEqual(fixture.writes[0]?.updates, { theme_color: 'nord' });
  assert.equal(fixture.controls().generalLoaded, false);

  fixture.writes[0].result.resolve();
  await settlePromises();
  assert.equal(fixture.controls().generalLoaded, true);
  assert.equal(fixture.controls().themeColor, 'nord');

  fixture.controls().setThemeColor('default');
  fixture.controls();
  await fixture.flushDebounce();
  assert.equal(fixture.writes.length, 2);
  assert.deepEqual(fixture.writes[1]?.updates, { theme_color: 'default' });
  fixture.writes[1].result.resolve();
  await settlePromises();
  assert.equal(fixture.saved().theme_color, 'default');
});

test('a slow or failed Codex account read cannot hide Antigravity auto-switch groups', async () => {
  const codex = deferred<never[]>();
  const page = await settingsFixture({
    groups: async () => [{ id: 'ready' }],
    codexAccounts: () => codex.promise,
  });
  assert.equal(page.controls().antigravityAccountGroups[0]?.id, 'ready');
  codex.reject(new Error('read failed'));
  await settlePromises();
  assert.equal(page.controls().antigravityAccountGroups[0]?.id, 'ready');
});

test('Codex switch priorities save only the chosen order and restore the original strategy', async () => {
  const fixture = await settingsFixture();
  const menu = fixture.controls().platformSettingsOrder;
  assert.ok(menu.t3code < menu.codex && menu.codex < menu.antigravity);
  const order = {
    rules: ['expiry', 'reset_credit', 'remaining', 'plan'] as const,
    plans: ['plus', 'pro'],
    reset_credit_preference: 'without_credit_first' as const,
  };
  fixture.controls().setCodexSwitchOrder({ ...order, rules: [...order.rules] });
  fixture.controls();
  await fixture.flushDebounce();
  assert.deepEqual(fixture.writes[0].updates, { codex_auto_switch_order: order });
  fixture.writes[0].result.resolve();
  await settlePromises();
  fixture.controls().setCodexSwitchOrder({ rules: [], plans: [] });
  fixture.controls();
  await fixture.flushDebounce();
  assert.deepEqual(fixture.writes[1].updates, { codex_auto_switch_order: { rules: [], plans: [] } });
  fixture.writes[1].result.resolve();
  await settlePromises();
});
