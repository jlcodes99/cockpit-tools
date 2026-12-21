import {
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
  type MouseEvent,
} from 'react';
import { useTranslation } from 'react-i18next';
import type { TimeBucketPoint } from '../../types/antigravityTokenUsage';
import { formatAntigravityCacheHitRate } from '../../utils/antigravityUsageMetrics';
import { formatUsdShort } from './AntigravityActivityHeatmap';
import {
  formatSessionUsageCount,
  formatSessionUsageTokensShort,
} from '../../utils/codexSessionUsageFormat';
import { buildMonotoneSvgPath } from '../usage/usageMonotoneMath';
import '../codex/CodexUsageTrend.css';
import './AntigravityUsageTrend.css';

export type AntigravityTrendMetric =
  | 'totalTokens'
  | 'inputTokens'
  | 'thinkingTokens'
  | 'outputTokens'
  | 'cacheTokens'
  | 'referenceCost'
  | 'turnCount';

const CHART_HEIGHT = 276;
const PLOT = { left: 48, right: 48, top: 34, bottom: 48 };
const BASELINE = CHART_HEIGHT - PLOT.bottom;

function extractMetricValue(
  bucket: TimeBucketPoint,
  metric: AntigravityTrendMetric,
): number {
  switch (metric) {
    case 'inputTokens':
      return bucket.exact.inputTokens;
    case 'thinkingTokens':
      return bucket.exact.thinkingTokens;
    case 'outputTokens':
      return bucket.exact.outputTokens;
    case 'cacheTokens':
      return bucket.exact.cacheReadTokens + bucket.exact.cacheWriteTokens;
    case 'turnCount':
      return bucket.turnCount;
    case 'referenceCost':
      return bucket.estimatedCostUsd ?? 0;
    case 'totalTokens':
    default:
      return bucket.exact.totalTokens;
  }
}

function formatMetricValue(
  value: number,
  metric: AntigravityTrendMetric,
  lang: string,
): string {
  if (metric === 'referenceCost') {
    return formatUsdShort(value);
  }
  if (metric === 'turnCount') {
    return formatSessionUsageCount(value);
  }
  return formatSessionUsageTokensShort(value, lang, 2);
}

function bucketLabel(bucket: TimeBucketPoint, unknownTime: string): string {
  if (bucket.bucketKey.includes('T')) {
    return `${bucket.startDate} · ${bucket.label === '—' ? unknownTime : bucket.label}`;
  }
  return bucket.startDate === bucket.endDate
    ? bucket.startDate
    : `${bucket.startDate} → ${bucket.endDate}`;
}

export function AntigravityUsageTrend({
  series,
  title,
  emptyLabel,
}: {
  series: TimeBucketPoint[];
  title?: string;
  emptyLabel?: string;
}) {
  const { t, i18n } = useTranslation();
  const lang = i18n.resolvedLanguage || i18n.language || 'en';
  const chartId = useId().replace(/:/g, '');
  const [metric, setMetric] = useState<AntigravityTrendMetric>('totalTokens');
  const [pointerIndex, setPointerIndex] = useState<number | null>(null);
  const [focusIndex, setFocusIndex] = useState<number | null>(null);
  const chartWrapRef = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(960);
  const hasSeries = series.length > 0;

  // Match SVG units to CSS pixels so text stays readable in narrow panes.
  useLayoutEffect(() => {
    const wrap = chartWrapRef.current;
    if (!wrap) return;
    const measure = () => setWidth(Math.max(240, wrap.clientWidth));
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(wrap);
    return () => observer.disconnect();
  }, [hasSeries]);

  const metricTabs = useMemo<Array<[AntigravityTrendMetric, string]>>(
    () => [
      ['totalTokens', t('antigravityTokenUsage.cards.total', 'Total Tokens')],
      ['inputTokens', t('antigravityTokenUsage.cards.input', 'Input Tokens')],
      ['thinkingTokens', t('antigravityTokenUsage.cards.thinking', 'Thinking Tokens')],
      ['outputTokens', t('antigravityTokenUsage.cards.output', 'Output Tokens')],
      ['cacheTokens', t('antigravityTokenUsage.cards.cache', 'Cache Tokens')],
      ['turnCount', t('antigravityTokenUsage.cards.turns', 'Turns')],
      ['referenceCost', t('antigravityTokenUsage.cards.refCost', 'API Equiv. Cost')],
    ],
    [t],
  );

  const plotWidth = width - PLOT.left - PLOT.right;
  const { points, peak, total, linePath, areaPath, axisPoints } = useMemo(() => {
    const values = series.map((bucket) => extractMetricValue(bucket, metric));
    const max = values.reduce((a, b) => Math.max(a, b), 0);
    const points = series.map((bucket, index) => ({
      bucket,
      index,
      value: values[index],
      x: PLOT.left + plotWidth * (series.length === 1 ? 0.5 : index / (series.length - 1)),
      y: BASELINE - (max ? values[index] / max : 0) * (BASELINE - PLOT.top),
    }));
    const linePath = points.length > 1 ? buildMonotoneSvgPath(points) : '';
    const areaPath = linePath
      ? `${linePath} L ${points[points.length - 1].x} ${BASELINE} L ${points[0].x} ${BASELINE} Z`
      : '';
    // A tick must land on a real bucket. Reserve enough whole intervals for
    // the widest weekly label, even when rounding the intermediate positions.
    const intervals = points.length - 1;
    const minStep = Math.max(1, Math.ceil(88 * intervals / plotWidth));
    const gaps = Math.min(6, Math.floor(intervals / minStep));
    const axisPoints = gaps > 0
      ? Array.from({ length: gaps + 1 }, (_, i) => points[Math.round(i * intervals / gaps)])
      : points;
    return {
      points, linePath, areaPath, axisPoints,
      peak: max > 0 ? points[values.indexOf(max)] : null,
      total: values.reduce((sum, value) => sum + value, 0),
    };
  }, [metric, plotWidth, series]);

  const last = points.length - 1;
  const activeIndex = pointerIndex ?? focusIndex;
  const active = activeIndex == null ? null : points[Math.min(last, activeIndex)];
  const cursor = active ?? points[0];
  const unknownTime = t('antigravityTokenUsage.activity.unknownTime', 'Time not recorded');
  const metricLabel = metricTabs.find(([value]) => value === metric)?.[1];
  // In a narrow pane show the chosen metric above or below its point.
  const compact = width < 420;
  const tooltipWidth = compact ? Math.min(width - 12, 226) : Math.min(width / 2 - 20, 226);
  const tooltipLeft = active && active.x > width / 2
    ? Math.max(6, active.x - tooltipWidth - 14)
    : Math.min(width - tooltipWidth - 6, (active?.x ?? 0) + 14);

  const handleKeyDown = (event: KeyboardEvent<SVGSVGElement>) => {
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    let next: number | null;
    switch (event.key) {
      case 'ArrowLeft':
      case 'ArrowDown': next = Math.max(0, cursor.index - 1); break;
      case 'ArrowRight':
      case 'ArrowUp': next = Math.min(last, cursor.index + 1); break;
      case 'Home': next = 0; break;
      case 'End': next = last; break;
      case 'Escape': next = null; break;
      default: return;
    }
    event.preventDefault();
    setPointerIndex(null);
    setFocusIndex(next);
  };

  const handleChartMove = (event: MouseEvent<SVGRectElement>) => {
    const svg = event.currentTarget.ownerSVGElement;
    if (!svg || points.length === 0) return;
    const matrix = svg.getScreenCTM();
    if (!matrix) return;
    const pointer = svg.createSVGPoint();
    pointer.x = event.clientX;
    pointer.y = event.clientY;
    const relativeX = pointer.matrixTransform(matrix.inverse()).x;
    const fraction = (relativeX - PLOT.left) / plotWidth;
    setPointerIndex(
      Math.round(Math.max(0, Math.min(1, fraction)) * (points.length - 1)),
    );
  };

  const chartTitle =
    title ?? t('antigravityTokenUsage.trend.title', 'Token Usage Trend');

  return (
    <section
      className="codex-usage-trend ag-usage-trend"
      aria-labelledby={chartId}
    >
      <div className="codex-usage-trend__header">
        <div className="ag-usage-trend__heading">
          <h2 id={chartId} title={chartTitle}>{chartTitle}</h2>
          <strong className="codex-usage-trend__total">
            {formatMetricValue(total, metric, lang)}
          </strong>
        </div>
        <div
          className="codex-usage-trend__metrics"
          role="group"
          aria-label={chartTitle}
        >
          {metricTabs.map(([value, label]) => (
            <button
              key={value}
              type="button"
              className={`btn btn-secondary btn-sm${metric === value ? ' is-active' : ''}`}
              aria-pressed={metric === value}
              onClick={() => {
                setMetric(value);
                setPointerIndex(null);
                setFocusIndex(null);
              }}
            >
              {label}
            </button>
          ))}
        </div>
      </div>

      {points.length === 0 ? (
        <div className="codex-usage-trend__empty" role="status">
          {emptyLabel ??
            t(
              'antigravityTokenUsage.trend.empty',
              'No token usage recorded in the selected time range',
            )}
        </div>
      ) : (
        <div ref={chartWrapRef} className="codex-usage-trend__chart-wrap">
          <svg
            className="codex-usage-trend__chart"
            viewBox={`0 0 ${width} ${CHART_HEIGHT}`}
            role="slider"
            tabIndex={0}
            aria-label={`${chartTitle} · ${metricLabel}`}
            aria-valuemin={1}
            aria-valuemax={points.length}
            aria-valuenow={cursor.index + 1}
            aria-valuetext={`${bucketLabel(cursor.bucket, unknownTime)} · ${formatMetricValue(cursor.value, metric, lang)}`}
            onFocus={() => setFocusIndex(cursor.index)}
            onBlur={() => setFocusIndex(null)}
            onKeyDown={handleKeyDown}
          >
            <defs>
              <linearGradient
                id={`${chartId}-area`}
                x1="0"
                y1="0"
                x2="0"
                y2="1"
              >
                <stop
                  offset="0%"
                  stopColor="var(--primary)"
                  stopOpacity="0.11"
                />
                <stop
                  offset="100%"
                  stopColor="var(--primary)"
                  stopOpacity="0"
                />
              </linearGradient>
            </defs>
            {[PLOT.top, (PLOT.top + BASELINE) / 2, BASELINE].map((y) => (
              <line
                key={y}
                className="codex-usage-trend__grid"
                x1={PLOT.left} x2={width - PLOT.right} y1={y} y2={y}
              />
            ))}
            {areaPath && <path d={areaPath} fill={`url(#${chartId}-area)`} />}
            {linePath && <path className="codex-usage-trend__line" d={linePath} />}
            {points.length <= 32 && points.map((point) => {
              if (point === peak || (points.length > 1 && point.value === 0)) return null;
              return (
                <circle key={point.bucket.bucketKey} className="codex-usage-trend__point"
                  cx={point.x} cy={point.y} r={3} />
              );
            })}
            {peak && (
              <g className="ag-usage-trend__peak">
                <circle cx={peak.x} cy={peak.y} r={4} />
                <text x={peak.x} y={peak.y - 12} textAnchor="middle">
                  {formatMetricValue(peak.value, metric, lang)}
                </text>
              </g>
            )}
            {active && (
              <>
                <line className="codex-usage-trend__hover-line"
                  x1={active.x} x2={active.x} y1={PLOT.top} y2={BASELINE} />
                <circle className="codex-usage-trend__point is-hovered"
                  cx={active.x} cy={active.y} r={5} />
              </>
            )}
            {axisPoints.map((point) => (
              <g key={point.bucket.bucketKey}>
                <text className="codex-usage-trend__axis-label" x={point.x} y={BASELINE + 21} textAnchor="middle">
                  {point.bucket.label}
                </text>
                <text className="codex-usage-trend__axis-value" x={point.x} y={BASELINE + 38} textAnchor="middle">
                  {formatMetricValue(point.value, metric, lang)}
                </text>
              </g>
            ))}
            <rect
              className="codex-usage-trend__interaction-layer"
              x={0} y={0} width={width} height={CHART_HEIGHT}
              onMouseMove={handleChartMove}
              onMouseLeave={() => setPointerIndex(null)}
            />
          </svg>

          {active && (
            <div
              className="codex-usage-trend__tooltip"
              style={{
                left: tooltipLeft,
                width: tooltipWidth,
                ...(compact && active.y < BASELINE / 2 ? { top: 'auto', bottom: PLOT.bottom } : {}),
              }}
            >
              <strong>{bucketLabel(active.bucket, unknownTime)}</strong>
              {metricTabs.map(([value, label]) => (!compact || value === metric) && (
                <div key={value} className={value === metric ? 'is-active' : undefined}>
                  <span>{label}</span>
                  <b>
                    {value === 'referenceCost' ? '≈ ' : ''}
                    {formatMetricValue(extractMetricValue(active.bucket, value), value, lang)}
                  </b>
                </div>
              ))}
              {!compact && <div>
                <span>{t('antigravityTokenUsage.activity.cacheHit', 'Cache hit rate')}</span>
                <b>{formatAntigravityCacheHitRate(active.bucket.exact, lang)}</b>
              </div>}
            </div>
          )}
        </div>
      )}
    </section>
  );
}
