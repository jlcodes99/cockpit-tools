import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness.ts';
import type { AntigravityAutoSwitchFamilyConfig } from './AntigravityAutoSwitchFamilySettings';

function inputs(node: any): any[] {
  if (!node || typeof node !== 'object') return [];
  if (Array.isArray(node)) return node.flatMap(inputs);
  return [...(node.type === 'input' ? [node.props] : []), ...inputs(node.props?.children)];
}

async function openQuickSettings(loadWakeup = async () => false, hooks: {
  type?: 'codex' | 'antigravity';
  beforeInvoke?: (command: string) => void;
  listAccounts?: () => Promise<unknown[]>;
} = {}) {
  const Empty = () => null;
  const Family = () => null;
  const Dropdown = () => null;
  const imports: Record<string, unknown> = Object.fromEntries([
    ['./AccountRefreshSettings', 'AccountRefreshSettings'],
    ['./QoderCnLaunchDialog', 'QoderLaunchPathFields'], ['./PlatformLaunchPathField', 'PlatformLaunchPathField'],
    ['./t3code/T3codeNativeSettings', 'T3codeNativeSettingsPanel'], ['./orca/OrcaNativeSettings', 'OrcaNativeSettingsPanel'],
    ['./codex/CodexAppEnhancementSettings', 'CodexAppEnhancementSettings'],
    ['./codex/CodexSessionSettings', 'CodexSessionSettings'],
    ['./CodexRefreshPlanScopeControl', 'CodexRefreshPlanScopeControl'], ['./codex/CodexRequestPayloadSetting', 'CodexRequestPayloadSetting'],
    ['./codex/CodexConfigMaintenance', 'CodexConfigMaintenance'],
    ['./codex/CodexQuotaRecoverySettings', 'CodexQuotaRecoverySettings'], ['./codex/CodexQuotaHistorySettings', 'CodexQuotaHistorySettings'],
    ['./codex/CodexProxyDirectHosts', 'CodexProxyDirectHosts'], ['./SingleSelectDropdown', 'SingleSelectDropdown'],
    ['./MenuBarLeftClickSetting', 'MenuBarLeftClickSetting'], ['./AntigravityClientIcon', 'AntigravityClientTabs'],
    ['./AutoSwitchAccountScopeSelector', 'AutoSwitchAccountScopeSelector'], ['./codex/CodexAccountPlanBadge', 'CodexAccountPlanBadge'],
    ['./AntigravityMenuBarQuotaSelect', 'AntigravityMenuBarQuotaSelect'], ['./codex/CodexSshSyncSettingsControl', 'CodexSshSyncSettingsControl'],
    ['./antigravity/AntigravitySshSyncSettingsControl', 'AntigravitySshSyncSettingsControl'],
    ['./codex/CodexContextManagementControl', 'CodexContextManagementControl'], ['./codex/CodexExperimentalModelEditor', 'CodexExperimentalModelEditor'],
  ].map(([path, name]) => [path, { [name]: Empty }]));
  const stored: Record<string, unknown> = { auto_switch_enabled: true, auto_switch_threshold: 20, auto_refresh_minutes: 5,
    auto_switch_claude_enabled: true, auto_switch_claude_threshold: null, auto_switch_antigravity_enabled: true, auto_switch_antigravity_threshold: null };
  const patches: unknown[] = [];
  const t = (key: string, fallback?: unknown) => typeof fallback === 'string' ? fallback : key;
  Object.assign(imports, {
    './SingleSelectDropdown': { SingleSelectDropdown: Dropdown },
    './PlatformSettingsFind': { PlatformSettingsFind: Empty },
    './DialogSectionNav': { DialogSectionNav: Empty },
    './ui/Switch': { Switch: 'input' },
    '../utils/platformMeta': { renderPlatformIcon: () => null, getPlatformLabel: () => 'Antigravity' },
    '../services/antigravityWakeupStateService': {
      WAKEUP_TASKS_UPDATED: 'wakeup-tasks-updated',
      loadAntigravityWakeupState: loadWakeup,
      hasActiveWakeupQuotaReset: (active: boolean) => active,
    },
    './AntigravityAutoSwitchFamilySettings': { AntigravityAutoSwitchFamilySettings: Family },
    './codebuddy/CodebuddyCliSettings': { CodebuddyCliSettings: Empty },
    './gemini/GeminiDesktopSettingsPanel': { GeminiDesktopSettingsPanel: Empty },
    './PlatformProxySettings': { getPlatformProxyId: () => null, PlatformProxySettings: Empty },
    './antigravity/AntigravityDesktopSettings': { AntigravityCommonSettingsVisibility: Empty, AntigravityDesktopSettingsFields: Empty, readAntigravityDesktopSettings: () => ({}) },
    'react-i18next': { useTranslation: () => ({ t }) },
    'react-dom': { createPortal: (node: unknown) => node },
    '@tauri-apps/api/core': { invoke: async (command: string, args: any) => {
      hooks.beforeInvoke?.(command);
      if (command === 'get_general_config') return { ...stored };
      if (command === 'patch_general_config') { patches.push(JSON.parse(JSON.stringify(args.updates))); Object.assign(stored, args.updates); return; }
      throw new Error(`Unexpected command: ${command}`);
    } },
    '@tauri-apps/plugin-dialog': {},
    '../services/accountService': { listAccounts: hooks.listAccounts ?? (async () => []) },
    '../services/codexService': {
      listCodexAccounts: async () => [],
      getCodexQuickConfig: async () => ({ experimental_model_catalog_enabled: false }),
    },
    '../services/accountGroupService': { getAccountGroups: async () => [] },
    '../services/codexAccountGroupService': { getCodexAccountGroups: async () => [] },
    '../services/groupService': { getDisplayGroups: async () => [] },
    '../stores/useRemoteConfigStore': { useRemoteConfigStore: () => null },
    '../hooks/usePlatformRuntimeSupport': { usePlatformRuntimeSupport: () => false },
    '../hooks/useAntigravityQuotaCapsuleSyncStatus': { useAntigravityQuotaCapsuleSyncStatus: () => null },
    '../hooks/useEscClose': { useEscCloseTopmost: () => {} },
    '../hooks/useModalFocusTrap': { useModalFocusTrap: () => {} },
    '../utils/claudeQuotaDisplayPreference': { setClaudeQuotaDisplayRemainingEnabled: () => {} },
    '../utils/currentAccountRefresh': {
      refreshLimit: () => 999,
      buildDefaultCurrentAccountRefreshMinutesMap: () => ({ antigravity: 1 }),
      loadCurrentAccountRefreshMinutesMap: () => ({ antigravity: 1 }),
      resolveCurrentAccountRefreshDescription: () => '',
    },
  });
  const events = new EventTarget();
  const h = loadHookModule(new URL('./QuickSettingsPopover.tsx', import.meta.url), imports, { window: events, document: { body: {} }, CustomEvent, console });
  const find = (node: any, type: unknown): any => Array.isArray(node) ? node.map((child) => find(child, type)).find(Boolean)
    : node?.type === type ? node : node?.props?.children && find(node.props.children, type);
  const render = () => {
    const element = h.exports.QuickSettingsPopover({ type: hooks.type ?? 'antigravity' });
    return element.type(element.props);
  };
  find(h.render(render), 'button').props.onClick();
  h.flush();
  await settlePromises();
  const byRole = (role: string): any => {
    const visit = (node: any): any => Array.isArray(node) ? node.map(visit).find(Boolean)
      : node?.props?.role === role ? node : node?.props?.children && visit(node.props.children);
    return visit(h.flush());
  };
  return { h, find, byRole, Family, Dropdown, patches, stored, events };
}

test('the active quick-settings dialog saves family changes through patch_general_config', async () => {
  const { h, find, Family, patches, stored } = await openQuickSettings();
  const family = find(h.flush(), Family);
  assert.ok(family, 'the live Antigravity quick-settings branch mounts family controls');
  assert.equal(family.props.config.auto_switch_claude_enabled, true);
  await family.props.onChange({ auto_switch_claude_enabled: false, auto_switch_antigravity_threshold: 35 });
  assert.deepEqual(patches, [{ auto_switch_claude_enabled: false, auto_switch_antigravity_threshold: 35 }]);
  const saved = find(h.flush(), Family);
  assert.equal(saved.props.config.auto_switch_claude_enabled, false);
  assert.equal(saved.props.config.auto_switch_antigravity_threshold, 35);
  await saved.props.onChange({ auto_switch_antigravity_threshold: null });
  assert.equal(stored.auto_switch_antigravity_threshold, null);
  assert.equal(stored.auto_switch_claude_enabled, false);
  h.unmount();
});

test('quick refresh follows the latest reset wakeup without writing incompatible settings', async () => {
  const initial = deferred<boolean>();
  let active = true;
  let reads = 0;
  const { h, Dropdown, events, patches } = await openQuickSettings(
    async () => ++reads === 1 ? initial.promise : active,
  );
  const refresh = () => {
    const visit = (node: any): any => Array.isArray(node) ? node.map(visit).find(Boolean)
      : node?.type === Dropdown && node.props.ariaLabel === '配额自动刷新'
        ? node.props : node?.props?.children && visit(node.props.children);
    return visit(h.flush());
  };
  const update = async () => {
    events.dispatchEvent(new Event('wakeup-tasks-updated'));
    await settlePromises();
  };
  assert.equal(refresh().disabled, true);
  await update();
  initial.resolve(false);
  await settlePromises();
  const limited = refresh();
  assert.equal(limited.value, '2');
  assert.deepEqual(Array.from(limited.options.filter((o: any) => !o.disabled), (o: any) => o.value), ['2']);
  limited.onChange('custom');
  limited.onChange('-1');
  limited.onChange('5');
  await settlePromises();
  assert.deepEqual(patches, []);
  active = false;
  await update();
  assert.equal(refresh().options.some((o: any) => o.disabled), false);
  refresh().onChange('custom');
  assert.equal(refresh(), undefined);
  active = true;
  await update();
  assert.equal(refresh().value, '2');
  assert.deepEqual(patches, []);
  active = false;
  await update();
  refresh().onChange('10');
  await settlePromises();
  assert.deepEqual(patches, [{ auto_refresh_minutes: 10 }]);
  h.unmount();
  const previousReads = reads;
  await update();
  assert.equal(reads, previousReads);
});

test('quick refresh stays locked while a wakeup update is being re-read', async () => {
  const next = deferred<boolean>();
  let reads = 0;
  const { h, Dropdown, events, patches } = await openQuickSettings(async () => {
    reads += 1;
    return reads === 2 ? next.promise : false;
  });
  const refresh = () => {
    const visit = (node: any): any => Array.isArray(node) ? node.map(visit).find(Boolean)
      : node?.type === Dropdown && node.props.ariaLabel === '配额自动刷新'
        ? node.props : node?.props?.children && visit(node.props.children);
    return visit(h.flush());
  };

  assert.equal(refresh().disabled, false);
  events.dispatchEvent(new Event('wakeup-tasks-updated'));
  assert.equal(refresh().disabled, true);
  refresh().onChange('10');
  await settlePromises();
  assert.deepEqual(patches, []);

  next.resolve(true);
  await settlePromises();
  const limited = refresh();
  assert.equal(limited.disabled, false);
  assert.equal(limited.value, '2');
  assert.deepEqual(Array.from(limited.options.filter((o: any) => !o.disabled), (o: any) => o.value), ['2']);
  assert.deepEqual(patches, []);
  h.unmount();
});

test('quick refresh retains the last confirmed wakeup rule after a read failure', async () => {
  let reads = 0;
  const { h, Dropdown, events, patches } = await openQuickSettings(async () => {
    reads += 1;
    if (reads === 2) throw new Error('fixture read failed');
    return false;
  });
  const refresh = () => {
    const visit = (node: any): any => Array.isArray(node) ? node.map(visit).find(Boolean)
      : node?.type === Dropdown && node.props.ariaLabel === '配额自动刷新'
        ? node.props : node?.props?.children && visit(node.props.children);
    return visit(h.flush());
  };
  events.dispatchEvent(new Event('wakeup-tasks-updated'));
  await settlePromises();
  assert.equal(refresh().disabled, false);
  assert.equal(refresh().options.find((o: any) => o.value === '10').disabled, false);
  assert.deepEqual(patches, []);
  h.unmount();
});

for (const variant of ['general', 'quick-settings']) {
  test(`${variant}: independent quota controls publish exact patches and restore inherited thresholds`, () => {
    const h = loadHookModule(new URL('./AntigravityAutoSwitchFamilySettings.tsx', import.meta.url), {
      'react-i18next': { useTranslation: () => ({ t: (_key: string, fallback: string) => fallback }) },
    });
    let config: AntigravityAutoSwitchFamilyConfig = {};
    const patches: AntigravityAutoSwitchFamilyConfig[] = [];
    const render = () => h.exports.AntigravityAutoSwitchFamilySettings({ config, variant,
      onChange: (patch: AntigravityAutoSwitchFamilyConfig) => {
        patches.push({ ...patch });
        config = { ...config, ...patch };
      },
    });
    const controls = () => inputs(h.render(render));
    assert.deepEqual(controls().map((input) => input.type === 'checkbox' ? input.checked : input.value), [true, '', true, '']);
    controls()[0].onChange({ target: { checked: false } });
    assert.deepEqual(patches.pop(), { auto_switch_claude_enabled: false });
    assert.equal(controls()[1].disabled, true);
    assert.equal(controls()[2].checked, true);

    controls()[3].onChange({ target: { value: '35' } });
    controls()[3].onBlur();
    assert.deepEqual(patches.pop(), { auto_switch_antigravity_threshold: 35 });
    assert.equal(controls()[3].value, '35');
    controls()[3].onChange({ target: { value: '200' } });
    controls()[3].onKeyDown({ key: 'Enter', preventDefault() {} });
    assert.deepEqual(patches.pop(), { auto_switch_antigravity_threshold: 100 });
    assert.equal(controls()[3].value, '100');
    controls()[3].onChange({ target: { value: '' } });
    controls()[3].onBlur();
    assert.deepEqual(patches.pop(), { auto_switch_antigravity_threshold: null });
    assert.equal(controls()[3].value, '');
    assert.equal(config.auto_switch_claude_enabled, false);
    controls()[3].onBlur();
    assert.equal(patches.length, 0);

    // Backend/external settings updates hydrate both controls independently.
    config = { auto_switch_claude_enabled: true, auto_switch_claude_threshold: 12, auto_switch_antigravity_enabled: false, auto_switch_antigravity_threshold: 27 };
    assert.deepEqual(controls().map((input) => input.type === 'checkbox' ? input.checked : input.value), [true, '12', false, '27']);
    controls()[1].onChange({ target: { value: '8' } });
    controls()[1].onBlur();
    assert.deepEqual(patches.pop(), { auto_switch_claude_threshold: 8 });
    assert.equal(config.auto_switch_antigravity_threshold, 27);
    h.unmount();
  });
}

test('slow account listing and a failed picker read do not block the rest of quick settings', async t => {
  const slow = deferred<unknown[]>();
  let calls = 0;
  const { h, byRole, find, Family, patches } = await openQuickSettings(undefined, {
    listAccounts: () => ++calls === 1 ? slow.promise : Promise.resolve([]),
  });
  t.after(h.unmount);
  assert.ok(find(h.flush(), Family));
  assert.ok(byRole('status'));
  slow.reject(new Error('unavailable'));
  await settlePromises();
  const retry = find(byRole('alert'), 'button');
  assert.equal(retry.props.children, 'common.retry');
  retry.props.onClick();
  h.flush();
  await settlePromises();
  assert.equal(calls, 2);
  assert.ok(!byRole('alert'));
  assert.ok(find(h.flush(), Family));
  assert.deepEqual(patches, []);
});

test('config load failure can be retried and a failed optimistic save stays visible after readback', async t => {
  let reads = 0;
  const { h, byRole, find, Family, stored, patches } = await openQuickSettings(undefined, {
    beforeInvoke(command) {
      if (command === 'get_general_config' && ++reads === 1) throw new Error('read failed');
      if (command === 'patch_general_config') throw new Error('save failed');
    },
  });
  t.after(h.unmount);
  const retry = find(byRole('alert'), 'button');
  assert.equal(retry.props.children, 'common.retry');
  retry.props.onClick();
  await settlePromises();
  assert.ok(!byRole('alert'));
  const family = find(h.flush(), Family);
  await family.props.onChange({ auto_switch_claude_enabled: false });
  await settlePromises();
  assert.equal(stored.auto_switch_claude_enabled, true);
  assert.ok(byRole('alert'));
  assert.equal(find(h.flush(), Family).props.config.auto_switch_claude_enabled, true);
  assert.deepEqual(patches, []);
});

test('Codex subscription refresh defaults on, saves only its own flag and rereads external edits', async t => {
  const { h, patches, stored, events } = await openQuickSettings(undefined, { type: 'codex' });
  t.after(h.unmount);
  const control = (node: any): any => Array.isArray(node) ? node.map(control).find(Boolean)
    : node?.props?.['aria-label'] === 'settings.general.codexSubscriptionRefresh'
      ? node.props : node?.props?.children && control(node.props.children);
  const row = () => control(h.flush());
  assert.equal(row().checked, true);
  row().onChange({ target: { checked: false } });
  await settlePromises();
  assert.equal(row().checked, false);
  assert.deepEqual(patches, [{ codex_subscription_refresh_enabled: false }]);
  assert.equal(stored.codex_subscription_refresh_enabled, false);
  stored.codex_subscription_refresh_enabled = true;
  events.dispatchEvent(new Event('config-updated'));
  await settlePromises();
  assert.equal(row().checked, true);
});
