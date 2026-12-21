import assert from 'node:assert/strict';
import { test } from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../tests/helpers/reactHookHarness';
import type { AntigravityUsageRangePreset, DashboardQueryRequest, HeatmapDayPoint } from '../types/antigravityTokenUsage';

type Element = { type: unknown; props: Record<string, any> };

function elements(value: unknown): Element[] {
  if (Array.isArray(value)) return value.flatMap(elements);
  if (!value || typeof value !== 'object' || !('props' in value)) return [];
  const element = value as Element;
  return [element, ...elements(element.props.children)];
}

function bundle(effectiveDataDir: string, totalDbFiles: number, heatmap: HeatmapDayPoint[] = []) {
  return {
    settings: { effectiveDataDir, isCustomDataDir: effectiveDataDir !== 'default' },
    summary: {
      catalog: { models: [], workspaces: [] },
      kpi: { totalConversations: 0, totalTurns: 0 },
      scan: { totalDbFiles },
      heatmap,
    },
  };
}

const t = (key: string, options?: { dbFiles?: number }) =>
  options?.dbFiles == null ? key : `${options.dbFiles} DB files`;

type Bundle = ReturnType<typeof bundle>;

function dashboard(initial = bundle('previous', 30), {
  range = '30d',
  calendarTimers = false,
  startupSync,
}: {
  range?: AntigravityUsageRangePreset;
  calendarTimers?: boolean;
  startupSync?: Promise<Bundle>;
} = {}) {
  const folderChange = deferred<Bundle>();
  const requests: Array<{ query: DashboardQueryRequest; result: ReturnType<typeof deferred<Bundle>> }> = [];
  const changes: Array<{ dir: string | null; query: DashboardQueryRequest }> = [];
  const window = Object.assign(new EventTarget(), calendarTimers
    ? { setTimeout, clearTimeout }
    : { setTimeout: () => 0, clearTimeout() {} });
  const document = Object.assign(new EventTarget(), { visibilityState: 'visible' });
  const visibilityListeners = new Set<() => void>();
  const calendar = {};
  let scans = 0;
  const Dropdown = () => null;
  const Activity = () => null;
  const Heatmap = () => null;
  const Calibration = () => null;
  const h = loadHookModule(new URL('./AntigravityTokenUsagePage.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t, i18n: { language: 'en' } }) },
    '@tauri-apps/plugin-dialog': { open: async () => 'selected' },
    '../components/OverviewTabsHeader': { OverviewTabsHeader: () => null },
    '../components/SingleSelectDropdown': { SingleSelectDropdown: Dropdown },
    '../components/antigravity/AntigravityUsageTrend': {},
    '../components/antigravity/AntigravityUsageActivity': { AntigravityUsageActivity: Activity },
    '../components/antigravity/AntigravityActivityHeatmap': { AntigravityActivityHeatmap: Heatmap, formatUsdShort: () => '$0.00' },
    '../components/antigravity/AntigravityQuotaCalibration': { AntigravityQuotaCalibration: Calibration },
    '../components/usage/UsageShareBar': {},
    '../hooks/useEscClose': { useEscCloseTopmost() {} },
    '../hooks/useLocalCalendarRollover': calendar,
    '../utils/mainWindowContentVisibility': {
      isMainWindowContentVisible: () => document.visibilityState === 'visible',
      subscribeMainWindowContentVisibility(listener: () => void) {
        visibilityListeners.add(listener);
        return () => visibilityListeners.delete(listener);
      },
    },
    '../services/antigravityTokenUsageService': {
      useAntigravityUsageRange: () => h.hooks.useState(range),
      hasRecentAntigravityTokenSync: () => !startupSync,
      normalizeAntigravityUsageRange: (value: AntigravityUsageRangePreset) => value,
      peekCachedAntigravityTokenUsage: (query: DashboardQueryRequest) =>
        query.preset === '30d' && query.granularity === 'day' ? initial : null,
      queryAntigravityTokenUsage(query: DashboardQueryRequest) {
        const result = deferred<Bundle>();
        if (requests.length === 0 && !startupSync) result.resolve(initial);
        requests.push({ query, result });
        return result.promise;
      },
      setAntigravityTokenUsageDataDir(dir: string | null, query: DashboardQueryRequest) {
        changes.push({ dir, query });
        return folderChange.promise;
      },
      async syncAntigravityTokenUsage() {
        scans += 1;
        return startupSync ?? initial;
      },
    },
  }, { window, document, Date });
  Object.assign(calendar, loadHookModule(
    new URL('../hooks/useLocalCalendarRollover.ts', import.meta.url),
    { react: h.hooks }, { window, document, Date },
  ).exports);
  h.render(() => h.exports.AntigravityTokenUsagePage({}));
  const render = () => elements(h.flush());
  return {
    requests, changes, folderChange, close: h.unmount, flush: h.flush, window,
    scanCount: () => scans,
    setVisible(visible: boolean) {
      document.visibilityState = visible ? 'visible' : 'hidden';
      document.dispatchEvent(new Event('visibilitychange'));
      for (const listener of visibilityListeners) listener();
      h.flush();
    },
    latestRequest: () => requests[requests.length - 1],
    directory: () => render().find((node) => node.type === 'code')?.props.children,
    dbFiles: () => render().find((node) => typeof node.props.children === 'string'
      && node.props.children.endsWith(' DB files'))?.props.children,
    error: () => render().find((node) => node.props.className === 'ag-token-usage__error')?.props.children,
    heatmap: () => render().find((node) => node.type === Heatmap)?.props,
    calibration: () => render().find((node) => node.type === Calibration),
    switchTab(tab: 'usage' | 'calibration') {
      const key = `antigravityTokenUsage.tabs.${tab}`;
      const button = render().find((node) => node.type === 'button'
        && node.props.role === 'tab'
        && node.props.children === key);
      assert.ok(button);
      button.props.onClick();
      h.flush();
    },
    click(action: 'choose' | 'reset') {
      const button = render().find((node) => node.type === 'button'
        && node.props.children === `antigravityTokenUsage.dataDir.${action}`);
      assert.ok(button);
      assert.equal(button.props.disabled, false);
      button.props.onClick();
    },
    goToUsagePage(page: number) {
      const activity = render().find((node) => node.type === Activity);
      assert.ok(activity);
      activity.props.onPage(page);
      h.flush();
    },
    change(filter: 'range' | 'granularity' | 'model' | 'workspace' | 'source', value: string) {
      const label = filter === 'source' ? 'activity.source'
        : filter === 'model' || filter === 'workspace' ? `filters.${filter}Label`
        : `${filter}.label`;
      const dropdown = render().find((node) => node.type === Dropdown
        && node.props.ariaLabel === `antigravityTokenUsage.${label}`);
      assert.ok(dropdown);
      dropdown.props.onChange(value);
      h.flush();
    },
  };
}

test('a late startup query cannot replace a successful usage scan or report an obsolete error', async (t) => {
  for (const failed of [false, true]) {
    const view = dashboard(undefined, { startupSync: Promise.resolve(bundle('previous', 42)) });
    t.after(view.close);
    await settlePromises();
    assert.equal(view.dbFiles(), '42 DB files');
    const read = view.requests[0].result;
    if (failed) read.reject(new Error('Old read failed'));
    else read.resolve(bundle('previous', 30));
    await settlePromises();
    assert.equal(view.dbFiles(), '42 DB files');
    assert.equal(view.error(), undefined);
    assert.equal(view.requests.length, 1);
    assert.equal(view.scanCount(), 1);
  }
});

test('changing range during a scan refreshes the new range and ignores both earlier reads', async (t) => {
  const scan = deferred<Bundle>();
  const view = dashboard(undefined, { startupSync: scan.promise });
  t.after(view.close);
  view.change('range', '7d');
  scan.resolve(bundle('previous', 42));
  await settlePromises();
  assert.deepEqual(view.requests.map(({ query }) => query.preset), ['30d', '7d', '7d']);
  view.latestRequest().result.resolve(bundle('previous', 14));
  await settlePromises();
  view.requests[0].result.resolve(bundle('previous', 30));
  view.requests[1].result.resolve(bundle('previous', 7));
  await settlePromises();
  assert.equal(view.dbFiles(), '14 DB files');
  assert.equal(view.scanCount(), 1);
});

test('a failed usage scan still allows the pending dashboard read to finish', async (t) => {
  const scan = deferred<Bundle>();
  const view = dashboard(undefined, { startupSync: scan.promise });
  t.after(view.close);
  scan.reject(new Error('Sync failed'));
  await settlePromises();
  view.requests[0].result.resolve(bundle('previous', 31));
  await settlePromises();
  assert.equal(view.dbFiles(), '31 DB files');
  assert.equal(view.error(), 'antigravityTokenUsage.errors.syncFailed');
});

test('changing the Antigravity data folder reloads the latest filters and ignores a late old-folder query', async () => {
  const view = dashboard();
  await settlePromises();
  view.click('choose');
  await settlePromises();
  assert.equal(view.changes[0].dir, 'selected');
  assert.equal(view.changes[0].query.preset, '30d');
  view.change('range', '7d');
  view.requests[1].result.resolve(bundle('previous', 7));
  await settlePromises();
  assert.equal(view.directory(), 'previous');
  view.change('granularity', 'week');

  view.folderChange.resolve(bundle('selected', 60));
  await settlePromises();
  const latest = view.requests[3];
  assert.ok(latest, 'the new folder must be queried after the scan');
  assert.equal(latest.query.preset, '7d');
  assert.equal(latest.query.granularity, 'week');
  latest.result.resolve(bundle('selected', 14));
  await settlePromises();
  view.requests[2].result.resolve(bundle('previous', 5));
  await settlePromises();
  assert.equal(view.directory(), 'selected');
  assert.equal(view.dbFiles(), '14 DB files');
  view.close();
});

test('resetting the Antigravity data folder replaces an in-flight result for the same filters', async () => {
  const view = dashboard();
  await settlePromises();
  view.change('range', '7d');
  view.click('reset');
  assert.equal(view.changes[0].dir, null);
  assert.equal(view.changes[0].query.preset, '7d');
  assert.equal(view.changes[0].query.page, 1);
  view.folderChange.resolve(bundle('default', 12));
  await settlePromises();
  view.requests[1].result.resolve(bundle('previous', 7));
  await settlePromises();
  assert.equal(view.directory(), 'default');
  assert.equal(view.dbFiles(), '12 DB files');
  view.close();
});

function folderWithUsage(dir: string, modelId: string) {
  const data = bundle(dir, 10);
  data.summary.kpi.totalTurns = 1;
  Object.assign(data.summary.catalog, {
    models: [{ modelId, modelDisplayName: modelId, count: 1 }],
    workspaces: [{ workspaceKey: 'project', workspaceName: 'Project', count: 1 }],
  });
  if (dir === 'default') Object.assign(data.summary.scan, { instanceDataDirs: ['desktop-2'] });
  return data;
}

test('a new folder drops missing model and instance filters but keeps a shared workspace', async (t) => {
  const view = dashboard(folderWithUsage('default', 'old-model'));
  t.after(view.close);
  await settlePromises();
  view.change('model', 'old-model');
  view.change('workspace', 'project');
  view.change('source', 'desktop-2');
  const old = view.latestRequest();
  view.click('choose');
  await settlePromises();
  view.folderChange.resolve(folderWithUsage('selected', 'new-model'));
  await settlePromises();
  view.flush();
  const fresh = view.latestRequest();
  assert.notEqual(fresh, old);
  assert.equal(fresh.query.model, '');
  assert.equal(fresh.query.source, '');
  assert.equal(fresh.query.workspace, 'project');
  fresh.result.resolve(folderWithUsage('selected', 'new-model'));
  old.result.resolve(folderWithUsage('default', 'old-model'));
  await settlePromises();
  assert.equal(view.directory(), 'selected');
});

test('resetting the data folder returns minute activity to page one and preserves matching filters', async (t) => {
  const view = dashboard(folderWithUsage('previous', 'same'));
  t.after(view.close);
  await settlePromises();
  view.change('model', 'same');
  view.goToUsagePage(3);
  assert.equal(view.latestRequest().query.usagePage, 3);
  view.click('reset');
  assert.equal(view.changes[0].query.usagePage, 1);
  view.folderChange.resolve(folderWithUsage('default', 'same'));
  await settlePromises();
  view.flush();
  assert.equal(view.latestRequest().query.usagePage, 1);
  assert.equal(view.latestRequest().query.model, 'same');
});

test('a workspace selected during the scan is checked against the new catalog before reloading', async (t) => {
  const view = dashboard(folderWithUsage('previous', 'same'));
  t.after(view.close);
  await settlePromises();
  view.click('reset');
  view.change('workspace', 'project');
  view.change('range', '7d');
  const before = view.requests.length;
  view.folderChange.resolve(bundle('default', 3));
  await settlePromises();
  view.flush();
  assert.equal(view.requests.length, before + 1);
  assert.equal(view.latestRequest().query.workspace, '');
  assert.equal(view.latestRequest().query.preset, '7d');
  view.latestRequest().result.reject(new Error('Read failed'));
  await settlePromises();
  assert.equal(view.directory(), 'default');
  assert.equal(view.error(), 'antigravityTokenUsage.errors.loadFailed');
});

test('a failed Antigravity folder change preserves a valid pending query and displays the failure', async () => {
  const view = dashboard();
  await settlePromises();
  view.change('range', '7d');
  view.click('reset');
  view.folderChange.reject('Folder unavailable');
  await settlePromises();
  view.requests[1].result.resolve(bundle('previous', 7));
  await settlePromises();
  assert.equal(view.directory(), 'previous');
  assert.equal(view.dbFiles(), '7 DB files');
  assert.equal(view.error(), 'Folder unavailable');
  view.close();
});

test('the annual heatmap stays available when a date or the current range has no usage', async (t) => {
  const historicalPeak: HeatmapDayPoint = {
    date: '2026-02-07', totalTokens: 80, inputTokens: 80, outputTokens: 0, thinkingTokens: 0,
    cacheTokens: 0, turnCount: 1, conversationCount: 1, estimatedCostUsd: 0, level: 1,
  };
  const view = dashboard(bundle('previous', 30, [historicalPeak]));
  t.after(view.close);
  await settlePromises();
  assert.equal(view.heatmap()?.points[0].date, historicalPeak.date);

  const emptyDate = '2026-02-08';
  view.heatmap()?.onSelectDate(emptyDate);
  view.heatmap();
  assert.equal(view.latestRequest().query.from, emptyDate);
  view.latestRequest().result.resolve(bundle('previous', 30));
  await settlePromises();
  const emptyHeatmap = view.heatmap();
  assert.ok(emptyHeatmap);
  assert.equal(emptyHeatmap.selectedDate, emptyDate);

  emptyHeatmap.onSelectDate(null);
  view.heatmap();
  assert.equal(view.latestRequest().query.preset, '30d');
  view.latestRequest().result.resolve(bundle('previous', 30, [historicalPeak]));
  await settlePromises();
  assert.equal(view.heatmap()?.selectedDate, null);

  view.heatmap()?.onSelectDate(historicalPeak.date);
  view.change('range', '7d');
  assert.equal(view.latestRequest().query.preset, '7d');
  assert.equal(view.latestRequest().query.from, undefined);
});

test('switching between Session Usage and Quota Capacity tabs toggles the calibration view', async (t) => {
  const view = dashboard();
  t.after(view.close);
  await settlePromises();
  assert.equal(view.calibration(), undefined);

  view.switchTab('calibration');
  assert.ok(view.calibration());

  view.switchTab('usage');
  assert.equal(view.calibration(), undefined);
});

test('the open Today dashboard refreshes once at local midnight without scanning again', async (t) => {
  const midnight = new Date(2026, 11, 10).getTime();
  t.mock.timers.enable({ apis: ['Date', 'setTimeout'], now: midnight - 2_000 });
  const view = dashboard(undefined, { range: 'today', calendarTimers: true });
  t.after(view.close);
  await settlePromises();

  assert.equal(view.requests.length, 1);
  assert.equal(view.latestRequest().query.preset, 'today');
  assert.equal(view.latestRequest().query.granularity, 'hour');
  t.mock.timers.tick(1_999);
  view.flush();
  assert.equal(view.requests.length, 1);

  t.mock.timers.tick(1);
  view.flush();
  assert.equal(view.requests.length, 2);
  assert.deepEqual({ ...view.latestRequest().query }, { ...view.requests[0].query });
  view.latestRequest().result.resolve(bundle('previous', 31));
  await settlePromises();
  assert.equal(view.dbFiles(), '31 DB files');
  assert.equal(view.scanCount(), 0);

  view.window.dispatchEvent(new Event('focus'));
  view.flush();
  assert.equal(view.requests.length, 2);
});

test('restoring the usage window after midnight refreshes the heatmap without moving its selected date', async (t) => {
  const midnight = new Date(2026, 11, 10).getTime();
  t.mock.timers.enable({ apis: ['Date', 'setTimeout'], now: midnight - 2_000 });
  const historical: HeatmapDayPoint = {
    date: '2026-12-08', totalTokens: 80, inputTokens: 80, outputTokens: 0, thinkingTokens: 0,
    cacheTokens: 0, turnCount: 1, conversationCount: 1, estimatedCostUsd: 0, level: 1,
  };
  const view = dashboard(bundle('previous', 30, [historical]), { calendarTimers: true });
  t.after(view.close);
  await settlePromises();
  view.heatmap()?.onSelectDate(historical.date);
  view.flush();
  assert.equal(view.requests.length, 2);

  view.setVisible(false);
  t.mock.timers.tick(2_000);
  view.flush();
  assert.equal(view.requests.length, 2);

  view.setVisible(true);
  assert.equal(view.requests.length, 3);
  assert.equal(view.latestRequest().query.preset, 'custom');
  assert.equal(view.latestRequest().query.from, historical.date);
  assert.equal(view.latestRequest().query.to, historical.date);
  view.latestRequest().result.resolve(bundle('previous', 31, [historical]));
  await settlePromises();
  view.requests[1].result.resolve(bundle('previous', 30, [historical]));
  await settlePromises();
  assert.equal(view.heatmap()?.selectedDate, historical.date);
  assert.equal(view.dbFiles(), '31 DB files');
});
