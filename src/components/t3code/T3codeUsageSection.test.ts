import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';
import type {
  T3CodeUsageProviderKind,
  T3CodeUsageQuery,
  T3CodeUsageResponse,
  T3CodeUsageSourceScope,
} from '../../types/t3codeUsage';

function report(
  instanceId: string,
  tokens: number,
  provider: T3CodeUsageProviderKind = 'codex',
): T3CodeUsageResponse {
  return {
    instanceId,
    stateDir: `/fixture/${instanceId}`,
    t3Running: true,
    liveConnected: true,
    fromCache: false,
    fetchedAt: Date.UTC(2026, 10, 29),
    error: null,
    summary: {
      contractVersion: 1,
      readAt: '2026-11-29T12:00:00Z',
      timeZone: 'UTC',
      sinceDay: '2026-11-29',
      untilDay: '2026-11-29',
      sources: [],
      buckets: [{
        day: '2026-11-29', provider, model: 'fixture',
        totals: {
          uncachedInputTokens: tokens, cachedInputTokens: 0, cacheCreationTokens: 0,
          outputTokens: 0, reasoningTokens: 0,
        },
        costUsd: 0, cacheSavingsUsd: 0, records: 1, unpricedRecords: 0, sessions: 1,
      }],
    },
  };
}

type Node = {
  type?: string;
  props?: {
    ariaLabel?: string;
    children?: unknown;
    value?: string;
    onChange?: (value: string) => void;
    onClick?: () => void;
    role?: string;
    title?: string;
    disabled?: boolean;
    items?: { id: string; title?: string }[];
    options?: { value: string; label: string }[];
    labels?: string[];
    series?: { id: string; color: string }[];
    'aria-pressed'?: boolean;
    tooltipLabels?: string[];
  };
};

function nodes(tree: unknown): Node[] {
  if (Array.isArray(tree)) return tree.flatMap(nodes);
  if (tree == null || typeof tree !== 'object') return [];
  const node = tree as Node;
  return [node, ...nodes(node.props?.children)];
}

function usagePanel(invoke: (query: T3CodeUsageQuery) => Promise<T3CodeUsageResponse>) {
  const service = loadHookModule(new URL('../../services/t3codeUsageService.ts', import.meta.url), {
    '@tauri-apps/api/core': { invoke: (_command: string, { query }: { query: T3CodeUsageQuery }) => invoke(query) },
  });
  const t = (key: string) => key;
  const h = loadHookModule(new URL('./T3codeUsageSection.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t, i18n: { language: 'en' } }) },
    '../SingleSelectDropdown': { SingleSelectDropdown: 'usage-filter' },
    '../usage/UsageMonotoneChart': { UsageMonotoneChart: 'usage-chart' },
    '../usage/UsageShareBar': { UsageShareBar: 'usage-share', usageGrayscaleTone: () => 'grey' },
    '../usage/UsageTotalsStrip': { UsageTotalsStrip: 'usage-totals' },
    '../../services/t3codeUsageService': service.exports,
    '../../services/t3codeInstanceService': {},
  });
  const find = (predicate: (node: Node) => boolean) => nodes(h.flush()).find(predicate);
  let targetId = 'first';
  h.render(() => h.exports.T3codeUsageSection({
    targetId, instanceOptions: [], t3Running: true,
    onSelectTarget() {}, onStartT3: async () => {},
  }));
  const refreshButton = () => find((node) => node.props?.title === 'common.refresh')?.props;
  const dropdown = (name: string) => find((node) =>
    node.props?.ariaLabel === `t3code.usageStats.${name}`,
  )?.props;
  const selectOption = (name: string, value: string) => {
    const onChange = dropdown(name)?.onChange;
    assert.ok(onChange);
    onChange(value);
    h.flush();
  };
  return {
    providerButton: (pressed: boolean) => find(node =>
      node.type === 'button' && node.props?.['aria-pressed'] === pressed)?.props,
    selectTarget(id: string) { targetId = id; h.flush(); },
    selectProvider: (provider: string) => selectOption('provider', provider),
    selectedProvider: () => dropdown('provider')?.value,
    providerOptions: () => Array.from(dropdown('provider')?.options ?? [], (option) => option.value),
    selectSourceScope: (scope: T3CodeUsageSourceScope) => selectOption('sourceScope', scope),
    selectSevenDays() {
      const button = find((node) => node.type === 'button' && node.props?.children === 't3code.usageStats.range.7d');
      assert.ok(button?.props?.onClick);
      button.props.onClick();
      h.flush();
    },
    selectTwentyFourHours() {
      const button = find((node) => node.type === 'button' && node.props?.children === 't3code.usageStats.range.24h');
      assert.ok(button?.props?.onClick);
      button.props.onClick();
      h.flush();
    },
    chart: () => find((node) => node.type === 'usage-chart')?.props,
    tokens: () => find((node) => node.type === 'usage-totals')?.props?.items
      ?.find((item) => item.id === 'processed')?.title,
    hasError: () => Boolean(find((node) => node.props?.role === 'alert')),
    refreshDisabled: () => refreshButton()?.disabled,
    refresh() { refreshButton()?.onClick?.(); },
    unmount: h.unmount,
  };
}

test('instance changes and failed date-range reads hide statistics for other selections', async () => {
  const second = deferred<T3CodeUsageResponse>();
  const panel = usagePanel(async (query) => {
    if (query.rangeDays === 7) throw new Error('seven-day report unavailable');
    if (query.instanceId === 'first') return report('first', 120);
    if (query.cacheOnly) throw new Error('no cached report');
    return second.promise;
  });
  await settlePromises();
  assert.equal(panel.tokens(), '120');

  panel.selectTarget('second');
  assert.equal(panel.tokens(), undefined);
  second.resolve(report('second', 45));
  await settlePromises();
  assert.equal(panel.tokens(), '45');

  panel.selectSevenDays();
  await settlePromises();
  assert.equal(panel.tokens(), undefined);
  assert.equal(panel.hasError(), true);
  panel.unmount();
});

test('same-selection refresh can retain the cached report after a live failure', async () => {
  let liveFailure = false;
  const panel = usagePanel(async () => {
    if (liveFailure) throw new Error('live report unavailable');
    return report('first', 120);
  });
  await settlePromises();
  assert.equal(panel.tokens(), '120');

  liveFailure = true;
  panel.refresh();
  await settlePromises();
  assert.equal(panel.tokens(), '120');
  assert.equal(panel.refreshDisabled(), false);
  panel.unmount();
});

test('an obsolete cache read cannot restart loading after a newer selection finishes', async () => {
  const first = deferred<T3CodeUsageResponse>();
  const liveQueries: (string | undefined)[] = [];
  const panel = usagePanel(async (query) => {
    if (!query.cacheOnly) liveQueries.push(query.instanceId);
    if (query.instanceId === 'first') return first.promise;
    return report('second', 45);
  });
  panel.selectTarget('second');
  await settlePromises();
  assert.equal(panel.tokens(), '45');
  assert.equal(panel.refreshDisabled(), false);

  first.resolve(report('first', 120));
  await settlePromises();
  assert.equal(panel.tokens(), '45');
  assert.equal(panel.refreshDisabled(), false);
  assert.deepEqual(liveQueries, ['second']);
  panel.unmount();
});

test('24-hour chart tooltips include time zone context across fall-back duplicate hours', async () => {
  const panel = usagePanel(async (query) => {
    const base = report('first', 50);
    if (query.rangeDays !== 1) return base;
    return {
      ...base,
      summary: {
        ...base.summary!,
        contractVersion: 4,
        timeZone: 'America/New_York',
        sinceDay: '2026-11-01',
        untilDay: '2026-11-01',
        buckets: [
          {
            ...base.summary!.buckets[0],
            day: '2026-11-01',
            hourStart: '2026-11-01T01:37:15.125-04:00',
          },
          {
            ...base.summary!.buckets[0],
            day: '2026-11-01',
            hourStart: '2026-11-01T02:37:15.125-05:00',
          },
        ],
      },
    };
  });
  await settlePromises();
  panel.selectTwentyFourHours();
  await settlePromises();

  const chart = panel.chart();
  assert.deepEqual(chart?.labels, ['01:37', '01:37', '02:37']);
  assert.equal(chart?.tooltipLabels?.length, 3);
  assert.notEqual(chart?.tooltipLabels?.[0], chart?.tooltipLabels?.[1]);
  panel.unmount();
});

test('customSource adapter routes queries and scope labels to Orca usage service', async () => {
  const queries: T3CodeUsageQuery[] = [];
  const t = (key: string) => key;
  const h = loadHookModule(new URL('./T3codeUsageSection.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t, i18n: { language: 'en' } }) },
    '../SingleSelectDropdown': { SingleSelectDropdown: 'usage-filter' },
    '../usage/UsageMonotoneChart': { UsageMonotoneChart: 'usage-chart' },
    '../usage/UsageShareBar': { UsageShareBar: 'usage-share', usageGrayscaleTone: () => 'grey' },
    '../usage/UsageTotalsStrip': { UsageTotalsStrip: 'usage-totals' },
    '../../services/t3codeUsageService': {
      buildT3codeUsageQuery: (instanceId: string, rangeDays: 1 | 7 | 30 | 90, opts?: { cacheOnly?: boolean; provisional?: boolean }) => ({
        instanceId,
        rangeDays,
        cacheOnly: opts?.cacheOnly ?? false,
        provisional: opts?.provisional ?? false,
      }),
      peekT3codeUsageCache: () => { throw new Error('must not call default T3 cache'); },
      getT3codeUsageSummary: async () => { throw new Error('must not call default T3 summary'); },
    },
    '../../services/t3codeInstanceService': {},
  });
  h.render(() => h.exports.T3codeUsageSection({
    targetId: '__default__',
    instanceOptions: [],
    t3Running: false,
    onSelectTarget() {},
    onStartT3: async () => {},
    customSource: {
      peekCache: () => null,
      getSummary: async (query: T3CodeUsageQuery) => {
        queries.push(query);
        return report('__default__', 880);
      },
      scopeOnlyLabel: 'orca.usageStats.scopeOrcaOnly',
      loadingTitle: 'orca.usageStats.loadingTitle',
      emptyTitle: 't3code.usageStats.emptyTitle',
      emptyDesc: 'orca.usageStats.emptyDesc',
      notRunningTitle: 'orca.usageStats.notRunningTitle',
      notRunningDesc: 'orca.usageStats.notRunningDesc',
      startLabel: 'orca.usageStats.startOrca',
      offlineCachedNotice: () => 'orca.usageStats.offlineCachedNotice',
    },
  }));
  await settlePromises();
  const treeNodes = nodes(h.flush());
  const totals = treeNodes.find((node) => node.type === 'usage-totals')?.props?.items;
  assert.equal(totals?.find((item) => item.id === 'processed')?.title, '880');
  const scopeFilter = treeNodes.find(
    (node) =>
      node.type === 'usage-filter' &&
      (node.props as { options?: { value: string; label: string }[] })?.options?.some(
        (opt) => opt.value === 't3_only',
      ),
  );
  const scopeOpts = scopeFilter?.props?.options ?? [];
  assert.equal(scopeOpts.find((opt) => opt.value === 't3_only')?.label, 'orca.usageStats.scopeOrcaOnly');
  assert.equal(queries.length >= 2, true);
  h.unmount();
});

test('reports fall back to all providers when the selected provider is absent', async () => {
  const panel = usagePanel(async (query) => {
    if (query.instanceId === 'second') return report('second', 45, 'claude');
    if (query.rangeDays === 7) return report('first', 27, 'claude');
    return report('first', 120);
  });
  await settlePromises();
  panel.selectProvider('codex');
  assert.equal(panel.selectedProvider(), 'codex');
  assert.equal(panel.tokens(), '120');

  panel.selectTarget('second');
  await settlePromises();
  assert.equal(panel.selectedProvider(), 'all');
  assert.equal(panel.tokens(), '45');

  panel.selectTarget('first');
  await settlePromises();
  assert.equal(panel.selectedProvider(), 'codex');
  assert.equal(panel.tokens(), '120');

  panel.selectSevenDays();
  await settlePromises();
  assert.equal(panel.selectedProvider(), 'all');
  assert.equal(panel.tokens(), '27');
  panel.unmount();
});

test('a directory scope shows only its providers and restores the saved choice when widened', async (t) => {
  const response = report('first', 30);
  const summary = response.summary!;
  const [codex] = summary.buckets;
  const [claude] = report('first', 70, 'claude').summary!.buckets;
  summary.buckets = [
    { ...codex, sourcePath: '/external/codex' },
    { ...claude, sourcePath: `${response.stateDir}/claude` },
  ];
  const panel = usagePanel(async () => response);
  t.after(panel.unmount);
  await settlePromises();
  panel.selectProvider('codex');
  assert.deepEqual(panel.providerOptions(), ['all', 'claude', 'codex']);
  assert.equal(panel.tokens(), '30');

  panel.selectSourceScope('t3_only');
  assert.deepEqual(panel.providerOptions(), ['all', 'claude']);
  assert.equal(panel.selectedProvider(), 'all');
  assert.equal(panel.tokens(), '70');

  panel.selectSourceScope('all');
  assert.deepEqual(panel.providerOptions(), ['all', 'claude', 'codex']);
  assert.equal(panel.selectedProvider(), 'codex');
  assert.equal(panel.tokens(), '30');

  panel.selectSourceScope('t3_only');
  panel.selectProvider('all');
  panel.selectSourceScope('all');
  assert.equal(panel.selectedProvider(), 'all');
  assert.equal(panel.tokens(), '100');
});

test('filtering by a provider keeps its chart color and the row can restore all providers', async t => {
  const response = report('first', 30);
  response.summary!.buckets.push(...report('first', 70, 'claude').summary!.buckets);
  const panel = usagePanel(async () => response);
  t.after(panel.unmount);
  await settlePromises();
  const original = panel.chart()?.series;
  assert.equal(original?.length, 2);
  const second = original[1];
  panel.selectProvider(second.id);
  assert.equal(panel.chart()?.series?.[0]?.color, second.color);
  const selected = panel.providerButton(true);
  assert.ok(selected?.onClick);
  selected.onClick();
  assert.equal(panel.selectedProvider(), 'all');
  assert.equal(panel.chart()?.series?.length, 2);
});
