import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { AlertCircle, ExternalLink, Info, Play, RefreshCw } from 'lucide-react';
import { SingleSelectDropdown, type SingleSelectOption } from '../SingleSelectDropdown';
import { UsageMonotoneChart } from '../usage/UsageMonotoneChart';
import { UsageShareBar, usageGrayscaleTone } from '../usage/UsageShareBar';
import { UsageTotalsStrip } from '../usage/UsageTotalsStrip';
import {
  formatEditorialPercent,
  formatEditorialUsd,
} from '../usage/usageMonotoneMath';
import {
  formatSessionUsageCount,
  formatSessionUsageTokensShort,
} from '../../utils/codexSessionUsageFormat';
import { aggregateT3CodeUsage } from '../../utils/t3codeUsageAggregate';
import {
  buildT3codeUsageQuery,
  getT3codeUsageSummary,
  peekT3codeUsageCache,
} from '../../services/t3codeUsageService';
import * as t3codeInstanceService from '../../services/t3codeInstanceService';
import type {
  T3CodeUsageMetricMode,
  T3CodeUsageQuery,
  T3CodeUsageRangeDays,
  T3CodeUsageResponse,
  T3CodeUsageSourceScope,
} from '../../types/t3codeUsage';
import '../usage/usageEditorial.css';

export interface T3codeUsageCustomSource {
  peekCache: (instanceId: string, days: T3CodeUsageRangeDays) => T3CodeUsageResponse | null;
  getSummary: (query: T3CodeUsageQuery) => Promise<T3CodeUsageResponse>;
  scopeOnlyLabel: string;
  loadingTitle: string;
  emptyTitle: string;
  emptyDesc: string;
  notRunningTitle: string;
  notRunningDesc: string;
  startLabel: string;
  offlineCachedNotice: (time: string) => string;
}

interface T3codeUsageSectionProps {
  targetId: string;
  instanceOptions: SingleSelectOption[];
  onSelectTarget: (id: string) => void;
  t3Running: boolean;
  onStartT3: () => Promise<void>;
  customSource?: T3codeUsageCustomSource;
}

const RANGE_OPTIONS: readonly T3CodeUsageRangeDays[] = [1, 7, 30, 90];
const SERIES_COLORS = [
  'var(--usage-series-1)',
  'var(--usage-series-2)',
  'var(--usage-series-3)',
  'var(--usage-series-4)',
  'var(--usage-series-5)',
];

const PROVIDER_DISPLAY_NAMES: Record<string, string> = {
  codex: 'Codex',
  antigravity: 'Antigravity',
  claude: 'Claude',
  grok: 'Grok Build',
  cursor: 'Grok Build',
  opencode: 'OpenCode',
  pi: 'Pi',
  muse: 'Muse',
};

function providerDisplayName(provider: string): string {
  return PROVIDER_DISPLAY_NAMES[provider] ?? provider;
}

function formatWithTimeZone(
  date: Date,
  lang: string,
  options: Intl.DateTimeFormatOptions,
  timeZone?: string,
): string | null {
  if (timeZone) {
    try {
      return new Intl.DateTimeFormat(lang, { ...options, timeZone }).format(date);
    } catch {
      // Fall back to the runtime time zone when the reported zone is unrecognized.
    }
  }
  try {
    return new Intl.DateTimeFormat(lang, options).format(date);
  } catch {
    return null;
  }
}

function formatAxisDate(raw: string, hourly: boolean, lang: string, timeZone?: string): string {
  if (!raw) return '';
  const date = hourly ? new Date(raw) : new Date(`${raw}T00:00:00`);
  if (Number.isNaN(date.getTime())) return raw;
  return (
    formatWithTimeZone(
      date,
      lang,
      hourly
        ? { hour: '2-digit', minute: '2-digit', hour12: false }
        : { month: 'short', day: 'numeric' },
      hourly ? timeZone : undefined,
    ) ?? raw
  );
}

function formatPeriodTooltip(raw: string, hourly: boolean, lang: string, timeZone?: string): string {
  if (!raw) return '';
  const date = hourly ? new Date(raw) : new Date(`${raw}T00:00:00`);
  if (Number.isNaN(date.getTime())) return raw;
  return (
    formatWithTimeZone(
      date,
      lang,
      hourly
        ? {
            month: 'short',
            day: 'numeric',
            hour: '2-digit',
            minute: '2-digit',
            hour12: false,
            timeZoneName: 'short',
          }
        : { year: 'numeric', month: 'short', day: 'numeric' },
      hourly ? timeZone : undefined,
    ) ?? raw
  );
}

function formatSyncTimestamp(ms: number | null | undefined, lang: string): string {
  if (!ms) return '';
  try {
    return new Intl.DateTimeFormat(lang, {
      month: 'short',
      day: 'numeric',
      hour: '2-digit',
      minute: '2-digit',
      hour12: false,
    }).format(new Date(ms));
  } catch {
    return '';
  }
}

export function T3codeUsageSection({
  targetId,
  instanceOptions,
  onSelectTarget,
  t3Running,
  onStartT3,
  customSource,
}: T3codeUsageSectionProps) {
  const { t, i18n } = useTranslation();
  const lang = i18n.resolvedLanguage || i18n.language || 'en';
  const peekCacheFn = customSource?.peekCache ?? peekT3codeUsageCache;
  const getSummaryFn = customSource?.getSummary ?? getT3codeUsageSummary;

  const [rangeDays, setRangeDays] = useState<T3CodeUsageRangeDays>(30);
  const [metric, setMetric] = useState<T3CodeUsageMetricMode>('cost');
  const [providerFilter, setProviderFilter] = useState<string>('all');
  const [sourceScope, setSourceScope] = useState<T3CodeUsageSourceScope>('all');
  const [detailTab, setDetailTab] = useState<'model' | 'day'>('model');
  const [snapshot, setSnapshot] = useState(() => ({
    instanceId: targetId,
    rangeDays,
    response: peekCacheFn(targetId, rangeDays),
  }));
  const [loading, setLoading] = useState(false);
  const [openingWindow, setOpeningWindow] = useState(false);
  const reqSeqRef = useRef(0);
  const response = snapshot.instanceId === targetId && snapshot.rangeDays === rangeDays
    ? snapshot.response
    : null;

  const loadUsage = useCallback(
    async (
      instanceId: string,
      days: T3CodeUsageRangeDays,
      options?: { forceLive?: boolean },
    ) => {
      const seq = ++reqSeqRef.current;
      setLoading(true);
      let lastResponse = peekCacheFn(instanceId, days);
      const showResponse = (next: T3CodeUsageResponse) => {
        lastResponse = next;
        setSnapshot({ instanceId, rangeDays: days, response: next });
      };
      try {
        if (!lastResponse) {
          try {
            lastResponse = await getSummaryFn(
              buildT3codeUsageQuery(instanceId, days, { cacheOnly: true }),
            );
          } catch {
            // A failed cache read still allows a live fetch for the current selection.
          }
        }
        if (seq !== reqSeqRef.current) return;
        if (lastResponse) showResponse(lastResponse);

        const live = await getSummaryFn(
          buildT3codeUsageQuery(instanceId, days, {
            provisional: !options?.forceLive,
            cacheOnly: false,
          }),
        );
        if (seq !== reqSeqRef.current) return;
        showResponse(live);

        const stillRefreshing =
          !options?.forceLive &&
          live.liveConnected &&
          Boolean(live.summary?.sources?.some((source) => source.refreshing));
        if (stillRefreshing) {
          const settled = await getSummaryFn(
            buildT3codeUsageQuery(instanceId, days, {
              provisional: false,
              cacheOnly: false,
            }),
          );
          if (seq === reqSeqRef.current) {
            showResponse(settled);
          }
        }
      } catch (error) {
        if (seq === reqSeqRef.current) {
          showResponse({
            instanceId,
            stateDir: lastResponse?.stateDir ?? '',
            t3Running,
            liveConnected: false,
            fromCache: Boolean(lastResponse?.summary),
            fetchedAt: lastResponse?.fetchedAt ?? null,
            summary: lastResponse?.summary ?? null,
            error: String(error),
          });
        }
      } finally {
        if (seq === reqSeqRef.current) {
          setLoading(false);
        }
      }
    },
    [t3Running, peekCacheFn, getSummaryFn],
  );

  useEffect(() => {
    void loadUsage(targetId, rangeDays, { forceLive: false });
    return () => { ++reqSeqRef.current; };
  }, [targetId, rangeDays, loadUsage]);

  const hourly = rangeDays === 1;
  const aggregated = useMemo(
    () =>
      aggregateT3CodeUsage(response?.summary ?? null, {
        providerFilter,
        sourceScope,
        stateDir: response?.stateDir,
        hourly,
      }),
    [response?.summary, response?.stateDir, providerFilter, sourceScope, hourly],
  );

  const providerOptions = useMemo<SingleSelectOption[]>(() => {
    const base: SingleSelectOption[] = [
      { value: 'all', label: t('t3code.usageStats.allProviders', '所有提供方') },
    ];
    for (const provider of aggregated.availableProviders) {
      base.push({ value: provider, label: providerDisplayName(provider) });
    }
    return base;
  }, [aggregated.availableProviders, t]);

  const scopeOnlyLabel = customSource?.scopeOnlyLabel ?? t('t3code.usageStats.scopeT3Only', '仅 T3 目录');
  const scopeOptions = useMemo<SingleSelectOption[]>(
    () => [
      { value: 'all', label: t('t3code.usageStats.scopeAll', '全部来源') },
      { value: 't3_only', label: scopeOnlyLabel },
    ],
    [scopeOnlyLabel, t],
  );

  const colorForProvider = useCallback(
    (provider: string) => {
      const idx = aggregated.availableProviders.findIndex(item => item === provider);
      return SERIES_COLORS[(idx >= 0 ? idx : 0) % SERIES_COLORS.length];
    },
    [aggregated.availableProviders],
  );

  const formatMetric = useCallback(
    (value: number) =>
      metric === 'cost'
        ? formatEditorialUsd(value, lang)
        : formatSessionUsageTokensShort(value, lang, 2),
    [metric, lang],
  );

  const summaryTimeZone = response?.summary?.timeZone;
  const chartLabels = useMemo(
    () => aggregated.periodKeys.map((key) => formatAxisDate(key, hourly, lang, summaryTimeZone)),
    [aggregated.periodKeys, hourly, lang, summaryTimeZone],
  );
  const chartTooltipLabels = useMemo(
    () => aggregated.periodKeys.map((key) => formatPeriodTooltip(key, hourly, lang, summaryTimeZone)),
    [aggregated.periodKeys, hourly, lang, summaryTimeZone],
  );

  const chartSeries = useMemo(
    () =>
      aggregated.providers.map((row, index) => ({
        id: row.provider,
        label: providerDisplayName(row.provider),
        color: colorForProvider(row.provider),
        values:
          (metric === 'cost'
            ? aggregated.seriesByProvider[row.provider]?.cost
            : aggregated.seriesByProvider[row.provider]?.tokens) ?? [],
        strokeWidth: index === 0 ? 1.9 : 1.5,
      })),
    [aggregated.providers, aggregated.seriesByProvider, colorForProvider, metric],
  );

  const totalItems = useMemo(
    () => [
      {
        id: 'processed',
        label: t('t3code.usageStats.totals.processedTokens', '处理的 Token'),
        value: formatSessionUsageTokensShort(aggregated.totals.totalTokens, lang, 2),
        title: formatSessionUsageCount(aggregated.totals.totalTokens),
      },
      {
        id: 'cached',
        label: t('t3code.usageStats.totals.cachedInput', '缓存的输入'),
        value: formatSessionUsageTokensShort(aggregated.totals.cachedInputTokens, lang, 2),
        title: formatSessionUsageCount(aggregated.totals.cachedInputTokens),
      },
      {
        id: 'uncached',
        label: t('t3code.usageStats.totals.uncachedInput', '未缓存的输入'),
        value: formatSessionUsageTokensShort(aggregated.totals.uncachedInputTokens, lang, 2),
        title: formatSessionUsageCount(aggregated.totals.uncachedInputTokens),
      },
      {
        id: 'output',
        label: t('t3code.usageStats.totals.output', '输出'),
        value: formatSessionUsageTokensShort(aggregated.totals.outputTokens, lang, 2),
        title: formatSessionUsageCount(aggregated.totals.outputTokens),
      },
      {
        id: 'savings',
        label: t('t3code.usageStats.totals.cacheSavings', '缓存节省'),
        value: formatEditorialUsd(aggregated.totalCacheSavingsUsd, lang),
      },
    ],
    [aggregated.totals, aggregated.totalCacheSavingsUsd, lang, t],
  );

  const typeShareSegments = useMemo(() => {
    if (metric === 'cost') {
      return [
        {
          id: 'input',
          label: t('t3code.usageStats.share.input', '输入'),
          value: aggregated.categoryCost.input,
          color: usageGrayscaleTone(0),
        },
        {
          id: 'cacheRead',
          label: t('t3code.usageStats.share.cacheRead', '缓存读取'),
          value: aggregated.categoryCost.cacheRead,
          color: usageGrayscaleTone(1),
        },
        {
          id: 'cacheWrite',
          label: t('t3code.usageStats.share.cacheWrite', '缓存写入'),
          value: aggregated.categoryCost.cacheWrite,
          color: usageGrayscaleTone(2),
        },
        {
          id: 'output',
          label: t('t3code.usageStats.share.output', '输出'),
          value: aggregated.categoryCost.output,
          color: usageGrayscaleTone(3),
        },
        {
          id: 'other',
          label: t('t3code.usageStats.share.other', '其他'),
          value: aggregated.categoryCost.other,
          color: usageGrayscaleTone(4),
        },
      ];
    }
    return [
      {
        id: 'uncached',
        label: t('t3code.usageStats.share.input', '输入'),
        value: aggregated.totals.uncachedInputTokens,
        color: usageGrayscaleTone(0),
      },
      {
        id: 'cacheRead',
        label: t('t3code.usageStats.share.cacheRead', '缓存读取'),
        value: aggregated.totals.cachedInputTokens,
        color: usageGrayscaleTone(1),
      },
      {
        id: 'cacheWrite',
        label: t('t3code.usageStats.share.cacheWrite', '缓存写入'),
        value: aggregated.totals.cacheCreationTokens,
        color: usageGrayscaleTone(2),
      },
      {
        id: 'output',
        label: t('t3code.usageStats.share.output', '输出'),
        value: Math.max(0, aggregated.totals.outputTokens - aggregated.totals.reasoningTokens),
        color: usageGrayscaleTone(3),
      },
      {
        id: 'reasoning',
        label: t('t3code.usageStats.share.reasoning', '思考'),
        value: aggregated.totals.reasoningTokens,
        color: usageGrayscaleTone(4),
      },
    ];
  }, [metric, aggregated, t]);

  const speedShareSegments = useMemo(
    () => [
      {
        id: 'standard',
        label: t('t3code.usageStats.speed.standard', '标准'),
        value: aggregated.standardCostUsd,
        color: usageGrayscaleTone(0),
      },
      {
        id: 'fast',
        label: t('t3code.usageStats.speed.fast', '快速'),
        value: aggregated.fastCostUsd,
        color: usageGrayscaleTone(2),
      },
      {
        id: 'ultrafast',
        label: t('t3code.usageStats.speed.ultrafast', '极速'),
        value: aggregated.ultrafastCostUsd,
        color: usageGrayscaleTone(3),
      },
    ],
    [aggregated.standardCostUsd, aggregated.fastCostUsd, aggregated.ultrafastCostUsd, t],
  );

  const handleOpenT3Window = async () => {
    setOpeningWindow(true);
    try {
      await t3codeInstanceService.openInstanceWindow(targetId);
    } catch {
      await onStartT3();
    } finally {
      setOpeningWindow(false);
    }
  };

  const hasSummary = Boolean(response?.summary);
  const effectiveRunning = response ? response.t3Running : t3Running;
  const isOfflineSnapshot = hasSummary && Boolean(response?.fromCache) && !response?.liveConnected;
  const heroPrimary =
    metric === 'cost'
      ? formatEditorialUsd(aggregated.totalCostUsd, lang)
      : formatSessionUsageTokensShort(aggregated.totals.totalTokens, lang, 2);

  const rangeLabel = (days: T3CodeUsageRangeDays) => {
    if (days === 1) return t('t3code.usageStats.range.24h', '过去 24 小时');
    if (days === 7) return t('t3code.usageStats.range.7d', '7 天');
    if (days === 30) return t('t3code.usageStats.range.30d', '30 天');
    return t('t3code.usageStats.range.90d', '90 天');
  };

  return (
    <div className="usage-editorial-canvas t3code-usage">
      <div className="usage-editorial-topbar">
        <div className="usage-editorial-topbar__left">
          <div className="usage-editorial-breadcrumb">
            <span className="usage-editorial-breadcrumb__title">
              {t('t3code.usageStats.title', '用量')}
            </span>
            {instanceOptions.length > 1 ? (
              <SingleSelectDropdown variant="compact"
                value={targetId}
                options={instanceOptions}
                ariaLabel={t('t3code.usageStats.instance', 'T3 实例')}
                onChange={onSelectTarget}
              />
            ) : null}
            <SingleSelectDropdown variant="compact"
              value={aggregated.activeProviderFilter}
              options={providerOptions}
              ariaLabel={t('t3code.usageStats.provider', '提供方')}
              onChange={setProviderFilter}
            />
            <SingleSelectDropdown variant="compact"
              value={sourceScope}
              options={scopeOptions}
              ariaLabel={t('t3code.usageStats.sourceScope', '数据范围')}
              onChange={(val) => setSourceScope(val as T3CodeUsageSourceScope)}
            />
          </div>
        </div>

        <div className="usage-editorial-topbar__right">
          <div className="usage-editorial-segmented" role="group" aria-label={t('t3code.usageStats.rangeLabel', '时间范围')}>
            {RANGE_OPTIONS.map((days) => (
              <button
                key={days}
                type="button"
                className={`usage-editorial-segmented__btn ${rangeDays === days ? 'is-active' : ''}`}
                onClick={() => setRangeDays(days)}
              >
                {rangeLabel(days)}
              </button>
            ))}
          </div>

          <div className="usage-editorial-segmented" role="group" aria-label={t('t3code.usageStats.metricLabel', '统计指标')}>
            <button
              type="button"
              className={`usage-editorial-segmented__btn ${metric === 'cost' ? 'is-active' : ''}`}
              onClick={() => setMetric('cost')}
            >
              {t('t3code.usageStats.metric.cost', '费用')}
            </button>
            <button
              type="button"
              className={`usage-editorial-segmented__btn ${metric === 'tokens' ? 'is-active' : ''}`}
              onClick={() => setMetric('tokens')}
            >
              {t('t3code.usageStats.metric.tokens', 'Token')}
            </button>
          </div>

          <button
            type="button"
            className="usage-editorial-icon-btn"
            disabled={loading}
            onClick={() => void loadUsage(targetId, rangeDays, { forceLive: true })}
            title={t('common.refresh', '刷新')}
            aria-label={t('common.refresh', '刷新')}
          >
            <RefreshCw size={14} className={loading ? 'loading-spinner' : undefined} />
          </button>
        </div>
      </div>

      {isOfflineSnapshot ? (
        <div className="usage-editorial-notice" role="status">
          <span className="usage-editorial-notice__text">
            <Info size={14} />
            {customSource
              ? customSource.offlineCachedNotice(formatSyncTimestamp(response?.fetchedAt, lang))
              : t('t3code.usageStats.offlineCachedNotice', {
                  time: formatSyncTimestamp(response?.fetchedAt, lang),
                  defaultValue: 'T3 Code 未连接，当前展示上次同步快照（{{time}}）。',
                })}
          </span>
          <div className="usage-editorial-notice__actions">
            {!effectiveRunning ? (
              <button
                type="button"
                className="btn btn-secondary btn-sm"
                onClick={() => void onStartT3()}
              >
                <Play size={13} />
                {customSource?.startLabel ?? t('t3code.usageStats.startT3', '启动 T3 Code')}
              </button>
            ) : null}
          </div>
        </div>
      ) : null}

      {response?.error && !isOfflineSnapshot ? (
        <div className="usage-editorial-notice is-error" role="alert">
          <span className="usage-editorial-notice__text">
            <AlertCircle size={14} />
            {response.error}
          </span>
          <div className="usage-editorial-notice__actions">
            <button
              type="button"
              className="btn btn-secondary btn-sm"
              onClick={() => void loadUsage(targetId, rangeDays, { forceLive: true })}
            >
              {t('common.retry', '重试')}
            </button>
          </div>
        </div>
      ) : null}

      {aggregated.malformedRecords > 0 ? (
        <div className="usage-editorial-notice" role="status">
          <span className="usage-editorial-notice__text">
            <Info size={14} />
            {t('t3code.usageStats.malformedNotice', {
              count: aggregated.malformedRecords,
              defaultValue: '已跳过 {{count}} 条格式错误或不一致的用量记录；用量可能不完整。',
            })}
          </span>
        </div>
      ) : null}

      {aggregated.accessRequests.length > 0 ? (
        <div className="usage-editorial-notice is-warning" role="status">
          <span className="usage-editorial-notice__text">
            <AlertCircle size={14} />
            {t('t3code.usageStats.accessRequestNotice', {
              providers: [
                ...new Set(aggregated.accessRequests.map((req) => providerDisplayName(req.provider))),
              ].join('、'),
              defaultValue: '以下平台尚未在 T3 Code 授权用量读取：{{providers}}。请在 T3 Code 按 Cmd+U 或设置中开启。',
            })}
          </span>
          <div className="usage-editorial-notice__actions">
            <button
              type="button"
              className="btn btn-secondary btn-sm"
              disabled={openingWindow}
              onClick={() => void handleOpenT3Window()}
            >
              <ExternalLink size={13} />
              {t('t3code.usageStats.openT3ForAuth', '前往 T3 Code')}
            </button>
          </div>
        </div>
      ) : null}

      {!hasSummary ? (
        <div className="usage-editorial-empty">
          <h3 className="usage-editorial-empty__title">
            {loading
              ? (customSource?.loadingTitle ?? t('t3code.usageStats.loadingTitle', '正在从 T3 Code 读取用量统计…'))
              : effectiveRunning
                ? (customSource?.emptyTitle ?? t('t3code.usageStats.emptyTitle', '暂无可展示的用量数据'))
                : (customSource?.notRunningTitle ?? t('t3code.usageStats.notRunningTitle', 'T3 Code 当前未运行'))}
          </h3>
          <p className="usage-editorial-empty__desc">
            {effectiveRunning
              ? (customSource?.emptyDesc ??
                t(
                  't3code.usageStats.emptyDesc',
                  '请确认已在 T3 Code 中授权对应平台的用量读取权限，随后点击刷新。',
                ))
              : (customSource?.notRunningDesc ??
                t(
                  't3code.usageStats.notRunningDesc',
                  '启动 T3 Code 后即可同步多平台 Token 与参考费用统计，同步成功后将自动缓存以便离线查看。',
                ))}
          </p>
          {!loading ? (
            effectiveRunning ? (
              <button
                type="button"
                className="btn btn-primary btn-sm"
                onClick={() => void loadUsage(targetId, rangeDays, { forceLive: true })}
              >
                <RefreshCw size={14} />
                {t('common.refresh', '刷新')}
              </button>
            ) : (
              <button
                type="button"
                className="btn btn-primary btn-sm"
                onClick={() => void onStartT3()}
              >
                <Play size={14} />
                {customSource?.startLabel ?? t('t3code.usageStats.startT3', '启动 T3 Code')}
              </button>
            )
          ) : null}
        </div>
      ) : (
        <>
          <section className="usage-editorial-hero">
            <div className="usage-editorial-hero__lead">
              <div className="usage-editorial-hero__figure-block">
                <p
                  className="usage-editorial-hero__figure"
                  title={
                    metric === 'cost'
                      ? formatEditorialUsd(aggregated.totalCostUsd, lang)
                      : formatSessionUsageCount(aggregated.totals.totalTokens)
                  }
                >
                  {heroPrimary}
                </p>
                <p className="usage-editorial-hero__sub">
                  {t('t3code.usageStats.heroSub', {
                    sessions: formatSessionUsageCount(aggregated.totalSessions),
                    defaultValue: '{{sessions}} 个会话 · API 估算',
                  })}
                  {sourceScope === 't3_only' ? ` · ${scopeOnlyLabel}` : ''}
                </p>
              </div>

              {aggregated.providers.length > 0 ? (
                <ul className="usage-editorial-hero__rows">
                  {aggregated.providers.map((row) => {
                    const share = metric === 'cost' ? row.costShare : row.tokenShare;
                    const primaryVal =
                      metric === 'cost'
                        ? formatEditorialUsd(row.costUsd, lang)
                        : formatSessionUsageTokensShort(row.totalTokens, lang, 2);
                    const secondaryVal =
                      metric === 'cost'
                        ? `${formatSessionUsageTokensShort(row.totalTokens, lang, 2)} ${t('t3code.usageStats.metric.tokens', 'Tokens')}`
                        : formatEditorialUsd(row.costUsd, lang);
                    return (
                      <li key={row.provider}>
                        <button
                          type="button"
                          aria-pressed={aggregated.activeProviderFilter === row.provider}
                          className="usage-editorial-hero__row is-clickable"
                          onClick={() =>
                            setProviderFilter((prev) =>
                              prev === row.provider ? 'all' : row.provider,
                            )
                          }
                        >
                          <span className="usage-editorial-hero__row-top">
                            <span className="usage-editorial-hero__row-name">
                              <span
                                className="usage-editorial-hero__row-dot"
                                style={{ backgroundColor: colorForProvider(row.provider) }}
                              />
                              <span className="usage-editorial-hero__row-label" title={providerDisplayName(row.provider)}>
                                {providerDisplayName(row.provider)}
                              </span>
                              <span className="usage-editorial-hero__row-count">
                                {t('t3code.usageStats.sessionsCount', {
                                  count: row.sessions,
                                  defaultValue: '{{count}} 个会话',
                                })}
                              </span>
                            </span>
                            <span className="usage-editorial-hero__row-val">{primaryVal}</span>
                          </span>
                          <span className="usage-editorial-hero__row-meta">
                            {t('t3code.usageStats.shareLine', {
                              share: formatEditorialPercent(share),
                              secondary: secondaryVal,
                              defaultValue: '占 {{share}} · {{secondary}}',
                            })}
                          </span>
                        </button>
                      </li>
                    );
                  })}
                </ul>
              ) : null}
            </div>

            <UsageMonotoneChart
              title={
                hourly
                  ? metric === 'cost'
                    ? t('t3code.usageStats.chart.hourlyCost', '每小时费用')
                    : t('t3code.usageStats.chart.hourlyTokens', '每小时 Token')
                  : metric === 'cost'
                    ? t('t3code.usageStats.chart.dailyCost', '每天费用')
                    : t('t3code.usageStats.chart.dailyTokens', '每天 Token')
              }
              meta={
                response?.fetchedAt
                  ? formatSyncTimestamp(response.fetchedAt, lang)
                  : undefined
              }
              labels={chartLabels}
              tooltipLabels={chartTooltipLabels}
              series={chartSeries}
              formatValue={formatMetric}
              totalLabel={t('t3code.usageStats.totals.title', '总计')}
              emptyLabel={t('t3code.usageStats.chart.empty', '当前时间范围内暂无记录')}
            />
          </section>

          <UsageTotalsStrip
            title={t('t3code.usageStats.totals.title', '总计')}
            items={totalItems}
          />

          <section className="usage-editorial-shares">
            <UsageShareBar
              title={
                metric === 'cost'
                  ? t('t3code.usageStats.share.costByType', '按类型统计的费用')
                  : t('t3code.usageStats.share.tokensByType', '按类型统计的 Token')
              }
              segments={typeShareSegments}
              formatValue={formatMetric}
            />
            {metric === 'cost' ? (
              <UsageShareBar
                title={t('t3code.usageStats.share.costBySpeed', '按速度统计的费用')}
                segments={speedShareSegments}
                formatValue={(value) => formatEditorialUsd(value, lang)}
                aside={
                  aggregated.totalSpeedPremiumUsd > 0
                    ? t('t3code.usageStats.speed.premium', {
                        amount: formatEditorialUsd(aggregated.totalSpeedPremiumUsd, lang),
                        defaultValue: '溢价 {{amount}}',
                      })
                    : undefined
                }
              />
            ) : null}
          </section>

          <section className="usage-editorial-section">
            <div className="usage-editorial-section__head">
              <h3 className="usage-editorial-section__title">
                {t('t3code.usageStats.details.title', '明细')}
              </h3>
              <div className="usage-editorial-segmented" role="tablist">
                <button
                  type="button"
                  role="tab"
                  aria-selected={detailTab === 'model'}
                  className={`usage-editorial-segmented__btn ${detailTab === 'model' ? 'is-active' : ''}`}
                  onClick={() => setDetailTab('model')}
                >
                  {t('t3code.usageStats.details.byModel', '模型')}
                </button>
                <button
                  type="button"
                  role="tab"
                  aria-selected={detailTab === 'day'}
                  className={`usage-editorial-segmented__btn ${detailTab === 'day' ? 'is-active' : ''}`}
                  onClick={() => setDetailTab('day')}
                >
                  {t('t3code.usageStats.details.byDay', '天')}
                </button>
              </div>
            </div>

            <div className="usage-editorial-table-wrap">
              <table className="usage-editorial-table">
                <thead>
                  <tr>
                    <th className="usage-editorial-table__index">#</th>
                    <th className="is-left">
                      {detailTab === 'model'
                        ? t('t3code.usageStats.details.byModel', '模型')
                        : t('t3code.usageStats.details.byDay', '天')}
                    </th>
                    <th>{t('t3code.usageStats.metric.cost', '费用')}</th>
                    <th>{t('t3code.usageStats.details.share', '占比')}</th>
                    <th>{t('t3code.usageStats.metric.tokens', 'Token')}</th>
                  </tr>
                </thead>
                <tbody>
                  {detailTab === 'model' ? (
                    aggregated.byModel.length === 0 ? (
                      <tr>
                        <td colSpan={5} style={{ textAlign: 'center' }}>
                          {t('t3code.usageStats.chart.empty', '当前时间范围内暂无记录')}
                        </td>
                      </tr>
                    ) : (
                      aggregated.byModel.map((row, idx) => (
                        <tr key={`${row.provider}:${row.model}`}>
                          <td className="usage-editorial-table__index">{idx + 1}</td>
                          <td className="is-left">
                            <span className="usage-editorial-table__model" title={row.model}>
                              <span
                                className="usage-editorial-hero__row-dot"
                                style={{ backgroundColor: colorForProvider(row.provider) }}
                              />
                              <span className="usage-editorial-table__model-text">{row.model}</span>
                            </span>
                          </td>
                          <td className="is-primary">
                            {formatEditorialUsd(row.costUsd, lang)}
                          </td>
                          <td>
                            {formatEditorialPercent(
                              metric === 'cost' ? row.costShare : row.tokenShare,
                            )}
                          </td>
                          <td title={formatSessionUsageCount(row.totalTokens)}>
                            {formatSessionUsageTokensShort(row.totalTokens, lang, 2)}
                          </td>
                        </tr>
                      ))
                    )
                  ) : aggregated.byDay.length === 0 ? (
                    <tr>
                      <td colSpan={5} style={{ textAlign: 'center' }}>
                        {t('t3code.usageStats.chart.empty', '当前时间范围内暂无记录')}
                      </td>
                    </tr>
                  ) : (
                    aggregated.byDay.map((row, idx) => (
                      <tr key={row.periodKey}>
                        <td className="usage-editorial-table__index">{idx + 1}</td>
                        <td
                          className="is-left is-primary"
                          title={formatPeriodTooltip(row.periodKey, hourly, lang, summaryTimeZone)}
                        >
                          {formatAxisDate(row.periodKey, hourly, lang, summaryTimeZone)}
                        </td>
                        <td className="is-primary">
                          {formatEditorialUsd(row.costUsd, lang)}
                        </td>
                        <td>
                          {formatEditorialPercent(
                            metric === 'cost' ? row.costShare : row.tokenShare,
                          )}
                        </td>
                        <td title={formatSessionUsageCount(row.totalTokens)}>
                          {formatSessionUsageTokensShort(row.totalTokens, lang, 2)}
                        </td>
                      </tr>
                    ))
                  )}
                </tbody>
              </table>
            </div>
          </section>
        </>
      )}
    </div>
  );
}
