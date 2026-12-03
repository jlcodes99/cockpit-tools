import assert from 'node:assert/strict';
import test from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';
import type { T3CodeUsageQuery, T3CodeUsageResponse } from '../../types/t3codeUsage';

function report(instanceId: string, tokens: number): T3CodeUsageResponse {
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
        day: '2026-11-29', provider: 'codex', model: 'fixture',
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
    children?: unknown;
    onClick?: () => void;
    role?: string;
    title?: string;
    disabled?: boolean;
    items?: { id: string; title?: string }[];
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
  return {
    selectTarget(id: string) { targetId = id; h.flush(); },
    selectSevenDays() {
      const button = find((node) => node.type === 'button' && node.props?.children === 't3code.usageStats.range.7d');
      assert.ok(button?.props?.onClick);
      button.props.onClick();
      h.flush();
    },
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
