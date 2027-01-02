import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { createElement as h, type ReactNode } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { createServer, type ViteDevServer } from 'vite';

// Render the production components without a WebView, user storage, or desktop commands.
let vite: ViteDevServer;
let ui: typeof import('../../utils/durableUiSettings');
let i18n: typeof import('../../i18n');
let shell: typeof import('./WorkspaceProvider');
let navigation: typeof import('./WorkspaceNav');
let home: typeof import('../../pages/DashboardPage');
let directory: typeof import('./WorkspaceDirectory');
let settings: typeof import('../../pages/SettingsPage');
let environment: typeof import('../../stores/useRemoteEnvironmentStore');
let codex: typeof import('../../stores/useCodexAccountStore');
let claude: typeof import('../../stores/useClaudeAccountStore');
let trae: typeof import('../../pages/TraeAccountsPage');
const properties = ['localStorage', 'window', 'navigator'] as const;
const globals = new Map(properties.map(key => [key, Object.getOwnPropertyDescriptor(globalThis, key)]));
const noop = () => {};
let revision = 0;

function hydrate(snapshot: Record<string, string> = {}) {
  revision++;
  ui.applyDurableUiSnapshot({
    values: snapshot,
    revisions: Object.fromEntries(Object.keys(snapshot).map(key => [key, revision])),
  }, true);
}

function render(children: ReactNode) {
  return renderToStaticMarkup(h(shell.WorkspaceProvider, { children }));
}

before(async () => {
  const data = new Map([['app-language', 'en']]);
  const localStorage = {
    getItem: (key: string) => data.get(key) ?? null,
    setItem: (key: string, value: string) => data.set(key, value),
    removeItem: (key: string) => data.delete(key),
  };
  const browser = Object.assign(new EventTarget(), {
    localStorage, location: { hostname: 'localhost', search: '' }, matchMedia: () => ({ matches: false }),
    innerHeight: 600, innerWidth: 900, setTimeout: () => 0, clearTimeout: noop,
  });
  Object.defineProperty(globalThis, 'window', { configurable: true, value: browser });
  Object.defineProperty(globalThis, 'localStorage', { configurable: true, value: localStorage });
  Object.defineProperty(globalThis, 'navigator', { configurable: true, value: { platform: 'Win32', userAgent: 'Windows' } });
  vite = await createServer({
    server: { middlewareMode: true, watch: null, hmr: false, ws: false },
    optimizeDeps: { noDiscovery: true, include: [] },
    appType: 'custom',
  });
  const load = <T>(name: string) => vite.ssrLoadModule('/src/' + name) as Promise<T>;
  i18n = await load('i18n/index.ts');
  await i18n.initI18n();
  ui = await load('utils/durableUiSettings.ts');
  shell = await load('components/workspace/WorkspaceProvider.tsx');
  navigation = await load('components/workspace/WorkspaceNav.tsx');
  home = await load('pages/DashboardPage.tsx');
  directory = await load('components/workspace/WorkspaceDirectory.tsx');
  settings = await load('pages/SettingsPage.tsx');
  environment = await load('stores/useRemoteEnvironmentStore.ts');
  codex = await load('stores/useCodexAccountStore.ts');
  claude = await load('stores/useClaudeAccountStore.ts');
  trae = await load('pages/TraeAccountsPage.tsx');
});

after(async () => {
  await vite?.close();
  for (const [key, original] of globals) {
    if (original) Object.defineProperty(globalThis, key, original);
    else Reflect.deleteProperty(globalThis, key);
  }
});

test('the workspace mark resolves the desktop application artwork at both identity sizes', async () => {
  const { WorkspaceMark } = await vite.ssrLoadModule('/src/components/workspace/WorkspaceMark.tsx') as typeof import('./WorkspaceMark');
  for (const size of [34, 104]) {
    const html = render(h(WorkspaceMark, { size }));
    assert.match(html, /<img [^>]*src="[^"]*src-tauri\/icons\/256x256\.png"/);
    assert.ok(html.includes('width="' + size + '" height="' + size + '"'));
  }
});

test('release history renders just the selected notes and keeps a failed read retryable', async () => {
  const { SettingsReleaseHistoryDialog } = await vite.ssrLoadModule('/src/pages/settings/SettingsReleaseHistoryDialog.tsx') as typeof import('../../pages/settings/SettingsReleaseHistoryDialog');
  const view = (error = '') => render(h(SettingsReleaseHistoryDialog, {
    t: i18n.default.t, releaseHistoryLoading: false, releaseHistoryError: error,
    releaseHistoryItems: [
      { version: '1.5.1', date: '2026-11-28', markdown: 'Current changes' },
      { version: '1.5.0', date: '2026-11-21', markdown: 'Earlier changes' },
    ],
    handleOpenReleaseHistory: noop, handleCloseReleaseHistory: noop, handleDownloadReleaseVersion: async () => {},
  }));
  const html = view();
  assert.equal(html.match(/role="tab"/g)?.length, 2);
  assert.equal(html.match(/role="tabpanel"/g)?.length, 1);
  assert.match(html, /Current changes/);
  assert.doesNotMatch(html, /Earlier changes/);
  const failure = view('test read error');
  assert.match(failure, /test read error/);
  assert.ok(failure.includes(i18n.default.t('common.retry')));
  assert.doesNotMatch(failure, /role="tabpanel"|settings-release-history-download-btn/);
});

test('fresh and upgraded profiles have one settings layout and a replayable guide', () => {
  for (const old of [undefined, '0', '1', '2']) {
    hydrate(old === undefined ? {} : { 'agtools.workspace.enabled.v1': old, 'agtools.account_style.modern.v1': '0' });
    const html = render(h(settings.SettingsPage));
    const nav = html.match(/<nav class="workspace-settings-nav"[^>]*>([\s\S]*?)<\/nav>/)?.[1] ?? '';
    assert.deepEqual([...nav.matchAll(/data-section="([^"]+)"/g)].map(match => match[1]),
      ['general', 'appearance', 'platforms', 'network', 'data', 'about']);
    assert.equal(nav.match(/aria-current="page"/g)?.length, 1);
    assert.match(nav, /workspace-guide-replay/);
    assert.match(nav, /workspace-settings-find/);
    assert.doesNotMatch(html, /workspace-settings-rail|data-version=|workspace-version-|id="workspace-ui"/);
  }
});

test('platform settings keep the selected shortcut and a separate searchable platform trigger', async () => {
  const { WorkspacePlatformStrip } = await vite.ssrLoadModule('/src/components/workspace/WorkspacePlatformStrip.tsx') as typeof import('./WorkspacePlatformStrip');
  const options = ['Codex', 'WorkBuddy', 'WorkBuddy AI'].map(id => ({ id, label: id, icon: null }));
  const strip = (disabled: boolean, items = options) => render(h(WorkspacePlatformStrip, {
    options: items, active: 'WorkBuddy AI', onChange: noop, label: 'Platforms', moreLabel: 'More platforms', disabled,
  }));
  // Before measurement only the active platform is visible, even when loading.
  for (const disabled of [false, true]) {
    const html = strip(disabled);
    assert.equal(html.match(/data-overflow="true"/g)?.length, 2);
    const active = html.match(/<button[^>]*aria-pressed="true"[^>]*>/)?.[0] ?? '';
    assert.match(active, /aria-label="WorkBuddy AI"/);
    assert.doesNotMatch(active, /data-overflow/);
    assert.equal(active.includes('disabled'), disabled);
    assert.match(html, /aria-label="More platforms" aria-haspopup="listbox"/);
    assert.match(html, />More platforms<\/span>/);
  }
  assert.doesNotMatch(strip(false, options.slice(-1)), /aria-haspopup/);
});

test('real dashboard renders cached rows before reads finish, with masked labels, real plans and bounded pagination', () => {
  const accounts = Array.from({ length: 42 }, (_, i) => ({
    id: 'same-' + i, email: `private-account-${i}@example.test`, created_at: 1, last_used: 1,
    tokens: { access_token: 'test-credential-not-for-display', id_token: '', refresh_token: '' },
    tags: ['private-tag'], plan_type: 'plus', requires_reauth: i === 2,
    quota: { hourly_percentage: 81, weekly_percentage: 55, hourly_window_minutes: 300, weekly_window_minutes: 10080 },
  }));
  Object.assign(codex.useCodexAccountStore.getInitialState(), { accounts, currentAccount: accounts[3] });
  Object.assign(claude.useClaudeAccountStore.getInitialState(), {
    accounts: [{ id: 'same-3', email: 'private-other@example.test', created_at: 1, last_used: 1,
      plan_type: 'pro', quota: { five_hour_percentage: 32, seven_day_percentage: 80 } }],
    currentAccountId: null,
  });
  function Dashboard({ view }: { view: 'home' | 'accounts' }) {
    // Each SSR render gets its own provider. Select the route before mounting the real dashboard.
    shell.useWorkspace().view = view;
    return h(home.DashboardPage, { onNavigate: noop, onOpenT3: noop, onOpenPlatformLayout: noop, onEasterEggTriggerClick: noop });
  }
  const dashboard = (view: 'home' | 'accounts' = 'accounts') => render(h(Dashboard, { view }));
  hydrate({ 'agtools.privacy_mode_enabled': '1', 'agtools.dashboard.accounts_page_size': '20' });
  const overview = dashboard('home');
  assert.match(overview, /workspace-flight-main/);
  assert.equal(overview.match(/class="workspace-candidate"/g)?.length, 5);
  assert.equal(overview.match(/class="workspace-dial-face"/g)?.length, 2);
  assert.match(overview, /81<small>%/);
  assert.match(overview, /workspace-attention/);
  assert.doesNotMatch(overview, /private-account-|private-other|private-tag|test-credential-not-for-display|workspaceUi\./);
  const html = dashboard();
  assert.match(html, /workspace-home/);
  assert.match(html, /workspace-loading/);
  assert.equal(html.match(/class="workspace-row-btn"/g)?.length, 20);
  assert.match(html, /workspace-status is-current/);
  assert.match(html, /workspace-status is-issue/);
  assert.match(html, /class="tier-badge [^"]*plus/i);
  assert.match(html, /81%/);
  assert.match(html, /55%/);
  assert.doesNotMatch(html, /class="workspace-detail"/);
  assert.match(html, /workspace-quick-switch/);
  assert.match(html, /workspace-quick-refresh/);
  assert.doesNotMatch(html, /class="account-mini-card"/);
  assert.doesNotMatch(html, /private-account-|private-other|private-tag|test-credential-not-for-display|workspaceUi\./);
  hydrate({ 'agtools.privacy_mode_enabled': '1' });
  const freshHome = dashboard('home');
  const library = dashboard();
  assert.match(freshHome, /workspace-flight-main/);
  assert.match(freshHome, /81<small>%/);
  assert.match(library, /workspace-library-tags/);
  assert.match(library, /workspace-library-sort/);
  hydrate({ 'agtools.privacy_mode_enabled': '1', [ui.WORKSPACE_ACCOUNT_SORT_KEY]: 'name' });
  const sorted = dashboard();
  assert.ok(sorted.includes(i18n.default.t('common.shared.sort.name')));
  assert.doesNotMatch(sorted, /private-account-|private-other|private-tag|test-credential-not-for-display/);
  assert.doesNotMatch(freshHome + library, /private-account-|private-other|private-tag|test-credential-not-for-display|workspaceUi\./);
  hydrate({ 'agtools.privacy_mode_enabled': '0', 'agtools.v2_dashboard.accounts_page_size': '50' });
  const visible = dashboard();
  assert.equal(visible.match(/class="workspace-row-btn"/g)?.length, 43);
  assert.match(visible, /private-account-3@example.test/);
  assert.match(visible, /private-other@example.test/);
  assert.doesNotMatch(visible, /test-credential-not-for-display/);
});

test('a current Codex API service replaces the missing account message on the workbench', async () => {
  const { WorkspaceHome } = await vite.ssrLoadModule('/src/components/workspace/WorkspaceHome.tsx') as typeof import('./WorkspaceHome');
  const { accountRows } = await import('./workspaceAccountModel');
  const t = i18n.default.t.bind(i18n.default);
  const accounts = accountRows('codex', [{ id: 'alternative' }], () => null, {
    current: null,
    present: () => ({ id: 'alternative', displayName: 'Alternative', planLabel: 'Plus', planClass: 'plus', quotaItems: [] }),
  });
  const overview = { configured: true, enabled: true, running: true, memberCount: 3, accessScope: 'localhost' as const };
  const props: import('./WorkspaceHome').WorkspaceHomeProps = {
    accounts, codexService: { current: true, retry: noop, overview },
    pending: [], unavailable: [], platformCounts: { codex: 1 } as Record<import('../../types/platform').PlatformId, number>,
    privacy: false, mask: (value: string) => value, onNavigate: noop, onOpenLayout: noop,
    renderPlatform: () => null, relayVisible: false,
  };
  const show = (changes: Partial<typeof props> = {}) => render(h(WorkspaceHome, { ...props, ...changes }));
  const language = i18n.default.language;
  try {
    await i18n.default.changeLanguage('zh-cn');
    const chinese = show({ pending: ['codex'] });
    assert.match(chinese, />当前</);
    assert.match(chinese, />API 服务</);
    assert.match(chinese, />运行中</);
    assert.doesNotMatch(chinese, /未获取到当前账号/);
  } finally {
    await i18n.default.changeLanguage(language);
  }
  const html = show();
  assert.equal(html.includes(t('workspaceUi.noCurrent')), false, 'workspaceUi.noCurrent');
  assert.ok(html.includes(t('codex.localAccess.title')));
  assert.ok(html.includes(t('codex.localAccess.statusRunning')));
  assert.ok(html.includes(t('codex.current')));
  assert.ok(html.includes(t('codex.apiService.openPage')));
  assert.match(html, /<dd title="3">3<\/dd>/);
  assert.match(html, /Alternative/);
  assert.doesNotMatch(html, /workspace-candidate-compare|workspace-dial-face/);

  const serviceOnly = show({ accounts: [] });
  assert.match(serviceOnly, /data-state="running"/);
  assert.doesNotMatch(serviceOnly, /workspace-first-account|workspace-candidates/);
  for (const [status, changes] of [
    ['stopped', { running: false }], ['disabled', { enabled: false }], ['unconfigured', { configured: false }],
  ] as const) {
    const state = show({ codexService: { current: true, retry: noop, overview: { ...overview, ...changes } } });
    assert.ok(state.includes('data-state="' + status + '"'));
    assert.ok(!state.includes(t('workspaceUi.noCurrent')));
  }
  const unknown = show({ codexService: { current: true, failed: true, retry: noop } });
  assert.ok(unknown.includes(t('common.retry')));
  assert.ok(!unknown.includes(t('dashboard.serviceMembers')));
  assert.ok(!unknown.includes(t('workspaceUi.noCurrent')));
  const unbound = { current: false, retry: noop };
  assert.ok(show({ codexService: unbound }).includes(t('workspaceUi.noCurrent')));
  assert.ok(!show({ codexService: unbound, pending: ['codex'] }).includes(t('workspaceUi.noCurrent')));
  assert.ok(!show({ codexService: { failed: true, retry: noop }, unavailable: ['codex'] }).includes(t('workspaceUi.noCurrent')));
});

test('Codex plan appearance follows the platform preference across the current account, library and comparison', () => {
  const accounts = ['primary', 'other'].map((id, index) => ({
    id, email: id + '@example.test', created_at: 1, last_used: 1,
    tokens: { access_token: 'fixture', id_token: '', refresh_token: '' },
    plan_type: index ? 'plus' : 'team',
    quota: { hourly_percentage: 0, weekly_percentage: 100, hourly_window_minutes: 300, weekly_window_minutes: 10080 },
  }));
  const store = codex.useCodexAccountStore.getInitialState();
  const before = { accounts: store.accounts, currentAccount: store.currentAccount };
  function Dashboard({ compare }: { compare: boolean }) {
    const workspace = shell.useWorkspace();
    if (compare) {
      workspace.view = 'accounts';
      workspace.selection.current = { filter: 'all', query: '', selectedKey: 'codex:other', reference: 'codex:primary' };
    }
    return h(home.DashboardPage, { onNavigate: noop, onOpenT3: noop, onOpenPlatformLayout: noop, onEasterEggTriggerClick: noop });
  }
  try {
    Object.assign(store, { accounts, currentAccount: accounts[0] });
    for (const style of ['default', 'outline', 'soft', 'mono']) {
      hydrate({ 'agtools.codex_plan_badge_style': style });
      const dashboard = render(h(Dashboard, { compare: false }));
      assert.match(dashboard, /100<small>%/);
      assert.match(dashboard, />0<small>%/);
      assert.ok(dashboard.includes(i18n.default.t('workspaceUi.openPlatform', { name: 'Codex' })));
      const library = render(h(Dashboard, { compare: true }));
      assert.match(library, /workspace-comparison/);
      for (const plan of ['team', 'plus codex-plus']) {
        const expected = 'class="tier-badge ' + plan + (style === 'default' ? '' : ' plan-badge-style-' + style) + ' codex-account-plan-badge"';
        assert.ok(dashboard.includes(expected), expected);
        assert.equal(library.split(expected).length - 1, 2, expected);
      }
    }
  } finally {
    Object.assign(store, before);
    hydrate({ 'agtools.codex_plan_badge_style': 'default' });
  }
});

test('sidebar updates expose the target version and keep in-progress actions when reminders are off', () => {
  type Action = import('./WorkspaceNav').WorkspaceNavProps['updateAction'];
  const update = (state: Action['state'], reminders = true, version: string | null = '1.7.0') => {
    const html = render(h(navigation.WorkspaceNav, {
      page: 'dashboard', setPage: noop, narrowWindow: true, onOpenPlatformLayout: noop, onOpenLogViewer: noop,
      easterEggClickCount: 0, onEasterEggTriggerClick: noop, hasBreakoutSession: false,
      updateAction: { state, version, progress: 63.8 }, updateRemindersEnabled: reminders, onUpdateActionClick: noop,
    }));
    return html.match(/<button [^>]*class="workspace-icon-btn workspace-update"[^>]*>[\s\S]*?<\/button>/)?.[0] ?? '';
  };
  assert.equal(update('hidden'), '');
  assert.equal(update('available', false), '');
  const available = update('available', true, ' v1.7.0 ');
  const label = i18n.default.t('nav.quickUpdate.available');
  assert.ok(available.includes(`aria-label="${label} v1.7.0"`));
  assert.match(available, />v1\.7\.0</);
  assert.doesNotMatch(update('available', true, null), /workspace-update-badge/);
  const downloading = update('downloading', false);
  assert.match(downloading, /title="[^"]+ v1\.7\.0 64%"/);
  assert.match(downloading, />64%</);
  assert.match(downloading, /width:64%/);
  assert.match(update('authorizing', false), /data-state="authorizing"/);
  assert.match(update('installing', false), / disabled=""/);
  const ready = update('ready', false);
  assert.match(ready, />v1\.7\.0</);
  assert.doesNotMatch(ready, /disabled|workspace-download/);
});

test('remote navigation retains only the supported platforms and tools and does not overwrite local pins', () => {
  const remote = environment.useRemoteEnvironmentStore.getInitialState();
  const nav = (narrowWindow: boolean) => render(h(navigation.WorkspaceNav, {
    page: 'codex', setPage: noop, narrowWindow, onOpenPlatformLayout: noop, onOpenLogViewer: noop,
    easterEggClickCount: 0, onEasterEggTriggerClick: noop, hasBreakoutSession: false,
    updateAction: { state: 'downloading', version: '1.7.0', progress: 34 }, updateRemindersEnabled: false,
    onUpdateActionClick: noop,
  }));
  hydrate({ [ui.WORKSPACE_PINS_KEY]: '["kiro","codex","workbuddy_ai"]', [ui.WORKSPACE_GUIDE_KEY]: '1' });
  const local = nav(false);
  assert.ok(local.indexOf('Kiro') < local.indexOf('Codex'));
  assert.match(local, /WorkBuddy AI/);
  assert.match(local, /34%/);
  hydrate({ [ui.WORKSPACE_PINS_KEY]: '["claude_manager"]', [ui.WORKSPACE_GUIDE_KEY]: '1' });
  const rail = nav(false);
  assert.match(rail, /class="workspace-rail"/);
  assert.match(nav(true), /class="workspace-rail is-compact"/);
  assert.match(rail, /title="Codex"[^>]*aria-current="page"/);
  assert.doesNotMatch(rail, /WorkBuddy AI|Kiro/);
  assert.equal(ui.readDurableUiSetting(ui.WORKSPACE_PINS_KEY), '["claude_manager"]');
  hydrate({ [ui.WORKSPACE_PINS_KEY]: '["kiro","codex","workbuddy_ai"]' });
  assert.equal(nav(false), local);
  remote.activeEnvironmentId = 'ssh-fixture';
  const ssh = nav(false);
  assert.match(ssh, /Antigravity/);
  assert.match(ssh, /Claude/);
  assert.match(ssh, /Codex/);
  assert.doesNotMatch(ssh, /WorkBuddy AI|Kiro|API Service|MCP/);
  assert.match(ssh, /workspace-settings-link/);
  assert.doesNotMatch(ssh, /workspace-tour|workspace-restore/);
  remote.activeEnvironmentId = environment.LOCAL_ENVIRONMENT_ID;
  assert.equal(nav(false), local);
});

test('Windows directory excludes macOS-only platforms and exposes grouped providers as separate destinations', () => {
  const counts = new Proxy({} as Record<import('../../types/platform').PlatformId, number>, { get: () => 0 });
  const html = render(h(directory.WorkspaceDirectory, {
    pending: [], unavailable: [], platformCounts: counts, onNavigate: noop, onViewAccounts: noop,
    renderPlatform: () => null,
  }));
  assert.match(html, /aria-label="Codex"/);
  assert.ok(html.includes(i18n.default.t('codex.apiService.navTitle')));
  assert.match(html, /WorkBuddy AI/);
  assert.doesNotMatch(html, /aria-label="Gemini"/);
});

test('provider accounts inherit the old display choice and keep subsequent changes', async () => {
  const { useTraeAccountStore } = await vite.ssrLoadModule('/src/stores/useTraeAccountStore.ts');
  Object.assign(useTraeAccountStore.getInitialState(), { accounts: [{
    id: 't1', email: 'trae-user@example.test', access_token: '', created_at: 1, last_used: 1,
    trae_auth_raw: { platformId: 'trae' }, trae_usage_raw: { code: 0 },
  }] });
  const overview = () => render(h(trae.TraeAccountsPage, { platformId: 'trae' }));
  hydrate({ 'agtools.trae.accounts_overview_filters.view_mode': '"grid"' });
  assert.match(overview(), /class="ghcp-accounts-grid"/);
  assert.match(overview(), /workspace-platform-header/);
  hydrate({ 'agtools.trae.accounts_overview_filters.v2_view_mode': '"list"' });
  assert.match(overview(), /<table class="account-table"/);
});

test('workbench details respect platform actions and mask identity in both labels and diagnostics', async () => {
  const { WorkspaceAccountSummary } = await vite.ssrLoadModule('/src/components/workspace/WorkspaceAccountSummary.tsx') as typeof import('./WorkspaceAccountSummary');
  const masking = await vite.ssrLoadModule('/src/utils/privacy.ts') as typeof import('../../utils/privacy');
  const info = {
    id: 'a', displayName: 'customer@example.test', planLabel: 'Plus', planClass: 'plus codex-plus',
    sublineText: 'HTTP 429 customer@example.test',
    quotaItems: Array.from({ length: 5 }, (_, i) => ({
      key: String(i), label: 'Limit ' + i, percentage: 80, quotaClass: 'high', valueText: '80%', resetText: 'Reset ' + i,
    })),
  };
  const props = {
    presentation: info, onSwitch: noop, isRefreshing: false, isSwitching: false,
    mask: (value: string) => masking.maskSensitiveValue(value, true),
  };
  const full = render(h(WorkspaceAccountSummary, { ...props, expanded: true, onRefresh: noop, onEditTags: noop }));
  assert.doesNotMatch(full, /customer@example\.test/);
  assert.match(full, /HTTP 429/);
  assert.match(full, /tier-badge plus codex-plus/);
  assert.equal(full.match(/class="workspace-full-metric"/g)?.length, 5);
  assert.equal(full.match(/<button /g)?.length, 3);
  const preview = render(h(WorkspaceAccountSummary, { ...props, expanded: false, maxMetrics: 2, switchDisabled: true }));
  assert.equal(preview.match(/class="workspace-full-metric"/g)?.length, 2);
  assert.equal(preview.match(/<button /g)?.length, 1);
  assert.match(preview, /<button [^>]*disabled/);
  const hidden = render(h(WorkspaceAccountSummary, { ...props, expanded: true, showMetrics: false }));
  assert.doesNotMatch(hidden, /80%|workspace-account-quotas|Reset 0/);
});

test('the floating monitor always uses the shared plan badge and masks secrets', async () => {
  const account = { id: 'floating', email: 'floating-private@example.test', plan_type: 'plus',
    created_at: 1, last_used: 1, tokens: { access_token: 'SECRET_FIXTURE', id_token: '', refresh_token: '' },
    quota: { hourly_percentage: 72, hourly_window_minutes: 300 } };
  Object.assign(codex.useCodexAccountStore.getInitialState(), { accounts: [account], currentAccount: account });
  Object.assign(window, { __TAURI_INTERNALS__: {
    metadata: { currentWindow: { label: 'floating-card' }, currentWebview: { label: 'floating-card' } },
    invoke: () => { throw new Error('No IPC in rendering fixtures'); },
  } });
  const floating = await vite.ssrLoadModule('/src/pages/FloatingCardWindow.tsx') as typeof import('../../pages/FloatingCardWindow');
  const preferences = { [ui.FLOATING_CARD_PLATFORM_STORAGE_KEY]: 'codex', 'agtools.privacy_mode_enabled': '1' };
  hydrate(preferences);
  const current = render(h(floating.FloatingCardWindow));
  assert.match(current, /floating-card-shell/);
  assert.match(current, /tier-badge [^"]*codex-plus/);
  assert.doesNotMatch(current, /floating-private|SECRET_FIXTURE/);
  hydrate({ ...preferences, 'agtools.workspace.enabled.v1': '0' });
  assert.equal(render(h(floating.FloatingCardWindow)), current);
});

test('the guide explains current actions without advertising retired layouts', async () => {
  const guide = await vite.ssrLoadModule('/src/components/workspace/WorkspaceWelcome.tsx') as typeof import('./WorkspaceWelcome');
  const welcome = () => render(h(guide.WorkspaceWelcome, { remote: false, onNavigate: noop }));
  hydrate({ [ui.WORKSPACE_GUIDE_KEY]: '0' });
  const first = welcome();
  assert.match(first, /<dialog[^>]+workspace-tour/);
  assert.equal(first.match(/class="workspace-plain-btn workspace-tour-step"/g)?.length, 3);
  assert.doesNotMatch(first, /workspace-tour-return|workspaceUi\.|\{\{toggle\}\}/);
  hydrate({ [ui.WORKSPACE_GUIDE_KEY]: '1' });
  assert.equal(welcome(), '');
  assert.ok(render(h(shell.WorkspaceGuideSetting)).includes(i18n.default.t('workspaceUi.replay')));
});

test('the first account picker is reserved for a completed empty read, not an unknown or failed source', async () => {
  const module = await vite.ssrLoadModule('/src/components/workspace/WorkspaceHome.tsx') as typeof import('./WorkspaceHome');
  const counts = new Proxy({} as Record<import('../../types/platform').PlatformId, number>, { get: () => 0 });
  hydrate({ [ui.WORKSPACE_GUIDE_KEY]: '1' });
  const landing = (state: 'pending' | 'unavailable' | 'empty') => render(h(module.WorkspaceHome, {
    accounts: [], pending: state === 'pending' ? ['codex'] : [], unavailable: state === 'unavailable' ? ['codex'] : [],
    platformCounts: counts, relayVisible: false, mask: value => value, privacy: false,
    onNavigate: noop, onOpenLayout: noop, renderPlatform: () => null,
  }));
  const empty = landing('empty');
  assert.match(empty, /workspace-first-account/);
  assert.match(empty, /workspace-directory-grid/);
  assert.doesNotMatch(empty, /workspace-dial-face/);
  assert.match(landing('pending'), /workspace-skeleton/);
  assert.doesNotMatch(landing('pending'), /workspace-first-account/);
  assert.doesNotMatch(landing('unavailable'), /workspace-first-account/);
});

test('Claude quota labels match the provider’s used or remaining percentage setting', async () => {
  const present = await vite.ssrLoadModule('/src/presentation/platformAccountPresentation.ts') as typeof import('../../presentation/platformAccountPresentation');
  const account = {
    id: 'controlled', email: 'controlled@example.test', plan_type: 'pro',
    quota: { five_hour_percentage: 23, seven_day_percentage: 68 },
  } as Parameters<typeof present.buildClaudeAccountPresentation>[0];
  for (const [key, values] of [['0', ['23%', '68%']], ['1', ['77%', '32%']]] as const) {
    hydrate({ 'agtools.claude.quota_display_remaining.v1': key });
    const info = present.buildClaudeAccountPresentation(account, i18n.default.t);
    assert.deepEqual(info.quotaItems.map(metric => metric.valueText), values);
    assert.equal(info.quotaItems[0].localizedLabel, i18n.default.t(key === '1' ? 'workspaceUi.left5h' : 'workspaceUi.used5h'));
    assert.equal(info.quotaItems[1].localizedLabel, i18n.default.t(key === '1' ? 'workspaceUi.leftWeek' : 'workspaceUi.usedWeek'));
  }
});

test('task shortcuts respect actual platform capabilities, aliases, page links and remote availability', async () => {
  const tools = await vite.ssrLoadModule('/src/components/workspace/WorkspaceTools.tsx') as typeof import('./WorkspaceTools');
  const catalog = await vite.ssrLoadModule('/src/components/workspace/useWorkspaceCatalog.tsx') as typeof import('./useWorkspaceCatalog');
  let context!: ReturnType<typeof shell.useWorkspace>;
  let commands!: ReturnType<typeof tools.useWorkspaceTools>[number]['items'];
  const calls: string[] = [];
  function Commands() {
    context = shell.useWorkspace();
    const source = catalog.useWorkspaceCatalog();
    const groups = tools.useWorkspaceTools({
      onNavigate: page => calls.push(page), onOpenLogViewer: noop, onOpenPlatformLayout: noop,
    }, source);
    commands = groups.flatMap(group => group.items);
    return null;
  }
  hydrate({ [ui.WORKSPACE_GUIDE_KEY]: '1' });
  render(h(Commands));
  const has = (id: string) => commands.some(command => command.id === id);
  assert.ok(has('codex:instances') && has('claude_manager:instances') && has('antigravity:instances'));
  assert.ok(has('workbuddy:sessions') && has('codebuddy:sessions') && has('codebuddy_cn:sessions'));
  assert.ok(has('orca:usage') && has('t3code:usage'));
  assert.ok(!has('zed:instances') && !has('workbuddy_ai:instances') && !has('qoder_cn:instances'));
  assert.equal(commands.filter(item => item.id === 'codex:instances').length, 1);
  assert.equal(calls.length, 0);
  commands.find(item => item.id === 'workbuddy:sessions')!.open();
  assert.deepEqual(context.requestedLink.current, { owner: 'workbuddy', key: 'sessions' });
  context.pageLinks.current.set('codex', [
    { key: 'instances', label: '', icon: null, active: false, open: () => calls.push('tab') },
  ]);
  commands.find(item => item.id === 'codex:instances')!.open();
  assert.equal(context.requestedLink.current, null);
  commands.find(item => item.id === 'antigravity:wakeup')!.open();
  commands.find(item => item.id === 'antigravity:antigravity-forecast')!.open();
  assert.deepEqual(calls, ['workbuddy', 'tab', 'codex', 'wakeup', 'antigravity-forecast']);
  const env = environment.useRemoteEnvironmentStore.getInitialState();
  try {
    env.activeEnvironmentId = 'remote-test';
    render(h(Commands));
    assert.deepEqual(commands.map(item => item.id), ['2fa', 'logs']);
  } finally {
    env.activeEnvironmentId = environment.LOCAL_ENVIRONMENT_ID;
  }
});

test('The workspace uses the linked platform and source ID even for accounts sharing an email or ID', async () => {
  const { linkedPresentation } = await vite.ssrLoadModule('/src/components/workspace/features/linkedAccount.ts') as typeof import('./features/linkedAccount');
  const { getPlatformPlanBadge } = await vite.ssrLoadModule('/src/presentation/platformPlanBadge.ts') as typeof import('../../presentation/platformPlanBadge');
  const codexAccount = {
    id: 'linked', email: 'shared@example.test', plan_type: 'free', created_at: 1, last_used: 1,
    tokens: { access_token: 'private-unprinted', id_token: '', refresh_token: '' },
  } as import('../../types/codex').CodexAccount;
  const buddy = {
    id: 'source', name: 'Studio', planType: 'Pro', needsLogin: false,
    credits: { remaining: 540, stale: false, refreshing: false, expiring24h: null, nextExpiryAt: null, updatedAt: 100, error: null },
  };
  const antigravity = { id: 'source', email: 'separate@example.test', quota: { subscription_tier: 'PRO', models: [] } } as unknown as import('../../types/account').Account;
  const sources = {
    workbuddy: new Map([['other', { ...buddy, id: 'other', name: 'Other' }], [buddy.id, buddy]]),
    antigravity: new Map([[antigravity.id, antigravity]]),
  };
  const t = i18n.default.t;
  const present = (platform: 'workbuddy' | 'antigravity', sourceId = 'source') =>
    linkedPresentation(codexAccount, { platform, sourceId }, sources, t, Date.now(), 'en');
  const wb = present('workbuddy');
  const ag = present('antigravity');
  assert.equal(wb.id, codexAccount.id);
  assert.equal(wb.displayName, 'Studio');
  assert.equal(wb.planPlatform, 'codebuddy_cli');
  assert.equal(wb.planLabel, getPlatformPlanBadge('codebuddy_cli', buddy, t).label);
  assert.equal(wb.quotaItems[0].left, 540);
  assert.equal(ag.planPlatform, 'antigravity');
  assert.equal(ag.planLabel, getPlatformPlanBadge('antigravity', antigravity, t).label);
  assert.equal(ag.displayName, antigravity.email);
  assert.equal(present('workbuddy', 'missing').quotaItems.length, 0);
  assert.doesNotMatch(JSON.stringify([wb, ag]), /private-unprinted/);
});

test('CodeBuddy CLI displays the same plan and balance in cards, lists and the library, never deriving a missing total', async () => {
  const { CodebuddyCliAccountsPage } = await vite.ssrLoadModule('/src/pages/CodebuddyCliAccountsPage.tsx');
  const { useCodebuddyCliLoginStore } = await vite.ssrLoadModule('/src/stores/useCodebuddyCliLoginStore.ts');
  const { presentCodebuddyCli, cliLoginView } = await vite.ssrLoadModule('/src/presentation/codebuddyCli.ts');
  const layout = (await vite.ssrLoadModule('/src/stores/usePlatformLayoutStore.ts')).usePlatformLayoutStore.getInitialState();
  assert.ok(layout.orderedPlatformIds.includes('codebuddy_cli'));
  assert.ok(!layout.platformGroups.some((group: { platformIds: string[] }) => group.platformIds.includes('codebuddy_cli')));
  const saved = useCodebuddyCliLoginStore.getInitialState();
  const before = { ...saved };
  const account = {
    id: 'example', name: 'Sample', planType: 'unknown', needsLogin: false,
    credits: { remaining: 123.75, expiring24h: 5, planType: 'PRO', groups: [
      { kind: 'planBase', remaining: 50, total: 100 }, { kind: 'benefit', remaining: 33, total: null },
    ] },
  };
  try {
    saved.accounts = [account];
    saved.loaded = true;
    const live = cliLoginView(account, account.credits);
    const info = presentCodebuddyCli(live, i18n.default.t, 'en');
    assert.equal(info.planLabel, 'PRO');
    assert.equal(info.quotaItems[0].left, 123.75);
    assert.equal(info.quotaItems[2].showProgress, false);
    for (const mode of ['grid', 'list']) {
      hydrate({ 'agtools.codebuddy_cli.accounts_overview_filters.v2_view_mode': JSON.stringify(mode),
        'agtools.privacy_mode_enabled': '0' });
      const html = render(h(CodebuddyCliAccountsPage, { onOpenT3: noop }));
      assert.match(html, mode === 'grid' ? /data-account-card/ : /<table/);
      assert.match(html, /Sample/);
      assert.match(html, /PRO/);
      assert.match(html, /123\.75/);
      assert.equal(html.match(/class="workbuddy-credit-track"/g)?.length ?? 0, mode === 'grid' ? 1 : 0);
      assert.ok(html.includes('data-guide-use="example"'));
      assert.doesNotMatch(html, /data-quick="(?:codex|t3code)"/);
    }
    const unverified = cliLoginView(account, { ...account.credits, error: 'identity_unverified' });
    assert.equal(unverified.needsLogin, true);
    assert.equal(presentCodebuddyCli(unverified, i18n.default.t, 'en').quotaItems.length, 0);
  } finally {
    Object.assign(saved, before);
    hydrate();
  }
});

test('The workspace conceals saved secrets and separates shortcuts on cards and table rows', async () => {
  const { SecretValue } = await vite.ssrLoadModule('/src/components/workspace/features/SecretValue.tsx') as typeof import('./features/SecretValue');
  const { CardCommands } = await vite.ssrLoadModule('/src/components/workspace/features/CardCommands.tsx') as typeof import('./features/CardCommands');
  const secret = render(h(SecretValue, { value: 'private-example-secret' }));
  assert.doesNotMatch(secret, /private-example-secret/);
  assert.match(secret, /aria-pressed="false"/);
  const output = (card: boolean) => render(h(CardCommands, {
    card, platform: 'test', className: 'test-row', label: 'Start',
    children: [
      h('button', { key: 'start', 'data-card-primary': true, disabled: true }),
      h('button', { key: 'refresh' }, 'Refresh'),
      h('button', { key: 'more', 'data-quick': 'details' }, 'Details'),
    ],
  }));
  const grid = output(true);
  assert.match(grid, /disabled=""[^>]*><span class="workspace-truncate">Start/);
  assert.match(grid, /Refresh/);
  assert.match(grid, /responsive-disclosure-trigger/);
  const row = output(false);
  assert.match(row, /data-quick-scope="test.row"/);
  assert.match(grid, /data-quick-scope="test.card"/);
  assert.doesNotMatch(row, /workspace-card-commands/);
  hydrate({ 'agtools.workspace.enabled.v1': '0' });
  assert.equal(output(true), grid);
});

test('provider cards keep the launch action and overflow menu in both layouts', async () => {
  const { InterfaceLayoutProvider } = await vite.ssrLoadModule('/src/components/layout/InterfaceLayout.tsx') as typeof import('../layout/InterfaceLayout');
  const { INTERFACE_LAYOUT_KEY } = await vite.ssrLoadModule('/src/utils/interfaceLayout.ts') as typeof import('../../utils/interfaceLayout');
  const { ProviderCommands } = await vite.ssrLoadModule('/src/components/workspace/features/ProviderSections.tsx') as typeof import('./features/ProviderSections');
  const { CardCommands } = await vite.ssrLoadModule('/src/components/workspace/features/CardCommands.tsx') as typeof import('./features/CardCommands');
  const children = [
    h('button', { key: 'start', 'data-card-primary': true, disabled: true }),
    h('button', { key: 'edit', 'data-quick': 'edit', title: 'Edit' }),
    h('button', { key: 'delete', 'data-quick': 'delete', 'data-quick-menu': true, title: 'Delete' }),
  ];
  try {
    for (const layout of ['classic', 'modern']) {
      hydrate({ [INTERFACE_LAYOUT_KEY]: layout });
      const markup = render(h(InterfaceLayoutProvider, { children: h(ProviderCommands, { children }) }));
      assert.match(markup, /data-card-primary="true" disabled=""/);
      assert.match(markup, /data-quick-scope="codex\.providers\.card"/);
      assert.match(markup, /responsive-disclosure-trigger/);
      assert.doesNotMatch(markup, /data-quick="delete"/);
    }
    hydrate({ [INTERFACE_LAYOUT_KEY]: 'classic' });
    const ordinary = render(h(InterfaceLayoutProvider, {
      children: h(CardCommands, { platform: 'zed', className: 'card-actions', children }),
    }));
    assert.match(ordinary, /data-quick="edit"/);
    assert.doesNotMatch(ordinary, /quick-strip/);
  } finally {
    hydrate();
  }
});

test('the relay occupies a normal platform slot, respects both saved switches and never appears remotely', async () => {
  const sponsorModule = await vite.ssrLoadModule('/src/stores/useSponsorStore.ts') as typeof import('../../stores/useSponsorStore');
  const layoutModule = await vite.ssrLoadModule('/src/stores/usePlatformLayoutStore.ts') as typeof import('../../stores/usePlatformLayoutStore');
  const source = sponsorModule.useSponsorStore.getInitialState();
  const layout = layoutModule.usePlatformLayoutStore.getInitialState();
  const env = environment.useRemoteEnvironmentStore.getInitialState();
  const previous = { ...layout };
  const oldSponsor = source.state;
  const savedAccounts = codex.useCodexAccountStore.getInitialState();
  const previousAccounts = savedAccounts.accounts;
  savedAccounts.accounts = [{
    id: 'relay-check', email: 'relay@example.test', created_at: 1, last_used: 1,
    tokens: { access_token: 'fixture', id_token: '', refresh_token: '' },
  }] as typeof previousAccounts;
  const oldEnv = env.activeEnvironmentId;
  const pins = ui.readDurableUiSetting(ui.WORKSPACE_PINS_KEY);
  const title = i18n.default.t('nav.apiRelay');
  const navigationHtml = () => render(h(navigation.WorkspaceNav, {
    page: 'dashboard', setPage: noop, narrowWindow: false, onOpenPlatformLayout: noop, onOpenLogViewer: noop,
    easterEggClickCount: 0, onEasterEggTriggerClick: noop, hasBreakoutSession: false,
    updateAction: { state: 'hidden', version: null, progress: 0 }, updateRemindersEnabled: false, onUpdateActionClick: noop,
  }));
  const dashboard = () => render(h(home.DashboardPage, {
    onNavigate: noop, onOpenT3: noop, onOpenPlatformLayout: noop, onEasterEggTriggerClick: noop,
  }));
  const hasTab = () => dashboard().includes('title="' + title + '"');
  try {
    const module = { enabled: true, entryVisible: true, title: 'Relay', subtitle: '', targetVersions: '*', createdAt: '', sponsors: [] };
    source.state = { sponsorModule: module };
    layout.apiRelayEntryOrder = 0;
    layout.apiRelaySidebarVisible = true;
    layout.apiRelayDashboardVisible = true;
    const starting = render(h(directory.WorkspaceDirectory, {
      starting: true, pending: [], unavailable: [],
      platformCounts: {} as Record<import('../../types/platform').PlatformId, number>,
      onNavigate: noop, onViewAccounts: noop, renderPlatform: () => null,
    }));
    assert.ok(!starting.includes('APIKEY.FUN'));
    hydrate({ [ui.WORKSPACE_PINS_KEY]: '["codex","claude_manager"]', [ui.WORKSPACE_GUIDE_KEY]: '1' });
    const initial = navigationHtml();
    assert.ok(initial.includes(title) && initial.indexOf(title) < initial.indexOf('title="Codex"'));
    assert.ok(hasTab());
    hydrate({ [ui.WORKSPACE_PINS_KEY]: '["codex","api-relay","claude_manager"]' });
    const moved = navigationHtml();
    assert.ok(moved.indexOf(title) > moved.indexOf('title="Codex"'));
    assert.ok(moved.indexOf(title) < moved.indexOf('workspace-rail-more'));
    layout.apiRelaySidebarVisible = false;
    assert.ok(!navigationHtml().includes(title));
    assert.ok(hasTab());
    const html = render(h(directory.WorkspaceDirectory, {
      pending: [], unavailable: [], platformCounts: {} as Record<import('../../types/platform').PlatformId, number>,
      onNavigate: noop, onViewAccounts: noop, renderPlatform: () => null,
    }));
    assert.ok(html.includes('APIKEY.FUN'));
    const { useWorkspaceCatalog } = await vite.ssrLoadModule('/src/components/workspace/useWorkspaceCatalog.tsx') as typeof import('./useWorkspaceCatalog');
    function Order() {
      const { remaining } = useWorkspaceCatalog();
      return h('span', null, remaining.map(item => item.id).join(','));
    }
    layout.apiRelayEntryOrder = layout.orderedEntryIds.length;
    assert.match(render(h(Order)), /,api-relay<\/span>/);
    layout.apiRelayEntryOrder = 0;
    assert.match(render(h(Order)), /<span>api-relay,/);
    layout.apiRelayDashboardVisible = false;
    assert.ok(!hasTab());
    layout.apiRelaySidebarVisible = true;
    assert.ok(navigationHtml().includes(title));
    assert.ok(!hasTab());
    env.activeEnvironmentId = 'remote-fixture';
    assert.ok(!navigationHtml().includes(title));
    env.activeEnvironmentId = oldEnv;
    source.state = { sponsorModule: null };
    assert.ok(!navigationHtml().includes(title));
    assert.equal(ui.readDurableUiSetting(ui.WORKSPACE_PINS_KEY), '["codex","api-relay","claude_manager"]');
  } finally {
    savedAccounts.accounts = previousAccounts;
    source.state = oldSponsor;
    Object.assign(layout, previous);
    env.activeEnvironmentId = oldEnv;
    hydrate({ [ui.WORKSPACE_PINS_KEY]: pins ?? '[]' });
  }
});


test('SSH hides the local service entry and unavailable Antigravity routes without changing local preferences', async () => {
  const { OverviewTabsHeader } = await vite.ssrLoadModule('/src/components/OverviewTabsHeader.tsx');
  const { CodexAccountsPage } = await vite.ssrLoadModule('/src/pages/CodexAccountsPage.tsx');
  const { CodexProxyEngineProvider } = await vite.ssrLoadModule('/src/components/codex/CodexProxyEngineProvider.tsx');
  const env = environment.useRemoteEnvironmentStore.getInitialState();
  const oldEnv = env.activeEnvironmentId;
  const agHeader = () => render(h(OverviewTabsHeader, { active: 'overview', onNavigate: noop }));
  const codexPage = () => render(h(CodexProxyEngineProvider, null, h(CodexAccountsPage, { active: true })));
  try {
    env.activeEnvironmentId = 'ssh-fixture';
    assert.doesNotMatch(agHeader(), /data-workspace-tab="(instances|wakeup|verification|antigravity-usage|antigravity-forecast)"/);
    assert.doesNotMatch(codexPage(), /class="codex-shelf\b/);
    env.activeEnvironmentId = environment.LOCAL_ENVIRONMENT_ID;
    const header = agHeader();
    assert.match(header, /data-workspace-tab="instances"/);
    assert.match(header, /data-workspace-tab="verification".*data-workspace-tab="antigravity-forecast"/);
    assert.doesNotMatch(header, /installed-version-badge/);
    assert.match(codexPage(), /class="codex-shelf codex-service-card\b/);
  } finally {
    env.activeEnvironmentId = oldEnv;
  }
});

test('frequent shortcuts resolve across pages, keep Codex proxy context and defer to a mounted tab', async () => {
  const { useWorkspaceCatalog } = await vite.ssrLoadModule('/src/components/workspace/useWorkspaceCatalog.tsx') as typeof import('./useWorkspaceCatalog');
  const { rankWorkspaceTargets } = await vite.ssrLoadModule('/src/components/workspace/workspaceVisits.ts') as typeof import('./workspaceVisits');
  const { useProxyManagementNavigation } = await vite.ssrLoadModule('/src/utils/proxyManagementNavigation.ts') as typeof import('../../utils/proxyManagementNavigation');
  const calls: string[] = [];
  let workspace!: ReturnType<typeof shell.useWorkspace>;
  let targets!: ReturnType<typeof navigation.useWorkspaceJumpTargets>;
  const mounted = { id: 'codex:proxy', label: 'Accounts', icon: null, group: 'Codex', active: false,
    open: () => calls.push('mounted') };
  let entries: typeof mounted[] = [];
  function Probe() {
    workspace = shell.useWorkspace();
    targets = navigation.useWorkspaceJumpTargets(useWorkspaceCatalog(),
      { page: 'dashboard', setPage: page => calls.push(page) }, entries);
    return null;
  }
  const env = environment.useRemoteEnvironmentStore.getInitialState();
  const prior = env.activeEnvironmentId;
  const original = useProxyManagementNavigation.getState();
  try {
    env.activeEnvironmentId = environment.LOCAL_ENVIRONMENT_ID;
    render(h(Probe));
    const keys = ['codex:proxy', 'settings:platform.codex', 'orca:overview'];
    const visits = new Map(keys.map((key, i) => [key, { time: 100, score: 5 - i }]));
    const top = rankWorkspaceTargets(targets, '', visits, 100).results.slice(0, 3);
    assert.deepEqual(top.map(target => target.id), keys);
    top[0].open();
    assert.deepEqual(useProxyManagementNavigation.getState().request, { section: 'accounts', platform: 'codex' });
    top[1].open();
    assert.deepEqual(workspace.requestedLink.current, { owner: 'settings', key: 'platform.codex' });
    top[2].open();
    assert.deepEqual(workspace.requestedLink.current, { owner: 'orca', key: 'overview' });
    assert.deepEqual(calls, ['settings', 'orca']);
    entries = [mounted];
    render(h(Probe));
    assert.deepEqual(targets.filter(target => target.id === mounted.id), [mounted]);
    entries = [];
    env.activeEnvironmentId = 'ssh-fixture';
    render(h(Probe));
    assert.equal(targets.length, 0);
  } finally {
    env.activeEnvironmentId = prior;
    useProxyManagementNavigation.setState(original);
  }
});

test('Antigravity forecast has an independent route and never appears below the workspace or account library', async () => {
  const { default: ForecastPage } = await vite.ssrLoadModule('/src/pages/AntigravityQuotaForecastPage.tsx');
  const { useAccountStore } = await vite.ssrLoadModule('/src/stores/useAccountStore.ts');
  const state = useAccountStore.getInitialState();
  const saved = state.accounts;
  function Workspace({ view }: { view: 'accounts' | 'home' }) {
    const workspace = shell.useWorkspace();
    workspace.view = view;
    workspace.focusPlatform = 'antigravity';
    return h(home.DashboardPage, { onNavigate: noop, onOpenT3: noop, onOpenPlatformLayout: noop, onEasterEggTriggerClick: noop });
  }
  try {
    state.accounts = [{ id: 'fixture', email: 'ag@example.test', token: { access_token: '' },
      created_at: 1, last_used: 0, quota: { models: [], last_updated: 1, subscription_tier: 'g1-pro-tier' } }];
    for (const view of ['home', 'accounts'] as const) {
      assert.doesNotMatch(render(h(Workspace, { view })), /ag-quota-forecast/);
    }
    const html = render(h(ForecastPage, { onNavigate: noop }));
    assert.match(html, /data-workspace-tab="antigravity-forecast"[^>]*aria-current="page"/);
    assert.match(html, /class="ag-quota-forecast"[^>]*aria-busy="true"/);
    assert.doesNotMatch(html, /installed-version-badge|ag-token-usage-panel|antigravityTokenUsage\./);
  } finally {
    state.accounts = saved;
  }
});
