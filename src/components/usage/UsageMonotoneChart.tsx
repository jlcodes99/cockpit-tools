import { useMemo, useRef, useState, type MouseEvent } from 'react';
import {
  buildMonotoneSvgPath,
  computeNiceAxisMax,
  type ChartPoint,
} from './usageMonotoneMath';
import './usageEditorial.css';

export interface UsageMonotoneSeries {
  readonly id: string;
  readonly label: string;
  readonly color: string;
  readonly values: readonly number[];
  readonly strokeWidth?: number;
}

export interface UsageMonotoneChartProps {
  readonly title: string;
  readonly meta?: string;
  readonly labels: readonly string[];
  readonly tooltipLabels?: readonly string[];
  readonly series: readonly UsageMonotoneSeries[];
  readonly formatValue: (value: number) => string;
  readonly formatAxisValue?: (value: number) => string;
  readonly totalLabel?: string;
  readonly emptyLabel: string;
}

const VIEW_WIDTH = 720;
const VIEW_HEIGHT = 216;
const PAD = { left: 66, right: 12, top: 10, bottom: 26 };

export function UsageMonotoneChart({
  title,
  meta,
  labels,
  tooltipLabels,
  series,
  formatValue,
  formatAxisValue,
  totalLabel,
  emptyLabel,
}: UsageMonotoneChartProps) {
  const [hoverIndex, setHoverIndex] = useState<number | null>(null);
  const wrapRef = useRef<HTMLDivElement>(null);

  const count = labels.length;
  const plotWidth = VIEW_WIDTH - PAD.left - PAD.right;
  const plotHeight = VIEW_HEIGHT - PAD.top - PAD.bottom;
  const baselineY = PAD.top + plotHeight;

  const { axisMax, paths, hasData } = useMemo(() => {
    let rawMax = 0;
    for (const s of series) {
      for (let i = 0; i < count; i += 1) {
        const v = s.values[i] ?? 0;
        if (v > rawMax) rawMax = v;
      }
    }
    if (count === 0 || rawMax <= 0) {
      return { axisMax: 1, paths: [] as Array<{ series: UsageMonotoneSeries; d: string; points: ChartPoint[] }>, hasData: false };
    }
    const niceMax = computeNiceAxisMax(rawMax);
    const computed = series.map((s) => {
      const pts: ChartPoint[] = [];
      for (let i = 0; i < count; i += 1) {
        const x =
          count === 1
            ? PAD.left + plotWidth / 2
            : PAD.left + (i / (count - 1)) * plotWidth;
        const v = Math.max(0, s.values[i] ?? 0);
        const y = baselineY - (v / niceMax) * plotHeight;
        pts.push({ x, y });
      }
      return {
        series: s,
        d: buildMonotoneSvgPath(pts, PAD.top, baselineY),
        points: pts,
      };
    });
    return { axisMax: niceMax, paths: computed, hasData: true };
  }, [series, count, plotWidth, plotHeight, baselineY]);

  const yTicks = useMemo(
    () => [
      { value: axisMax, y: PAD.top },
      { value: axisMax / 2, y: PAD.top + plotHeight / 2 },
      { value: 0, y: baselineY },
    ],
    [axisMax, plotHeight, baselineY],
  );

  const xTicks = useMemo(() => {
    if (count === 0) return [];
    if (count === 1) {
      return [{ label: labels[0], x: PAD.left + plotWidth / 2, anchor: 'middle' as const }];
    }
    const mid = Math.floor((count - 1) / 2);
    const items: Array<{ label: string; x: number; anchor: 'start' | 'middle' | 'end' }> = [
      { label: labels[0], x: PAD.left, anchor: 'start' },
    ];
    if (count >= 4) {
      items.push({
        label: labels[mid],
        x: PAD.left + (mid / (count - 1)) * plotWidth,
        anchor: 'middle',
      });
    }
    items.push({
      label: labels[count - 1],
      x: PAD.left + plotWidth,
      anchor: 'end',
    });
    return items;
  }, [count, labels, plotWidth]);

  const handleMouseMove = (event: MouseEvent<SVGRectElement>) => {
    if (count === 0) return;
    const svg = event.currentTarget.ownerSVGElement;
    if (!svg) return;
    const rect = svg.getBoundingClientRect();
    if (rect.width <= 0) return;
    const svgX = ((event.clientX - rect.left) / rect.width) * VIEW_WIDTH;
    const clamped = Math.max(PAD.left, Math.min(PAD.left + plotWidth, svgX));
    const index =
      count === 1
        ? 0
        : Math.round(((clamped - PAD.left) / plotWidth) * (count - 1));
    setHoverIndex(Math.max(0, Math.min(count - 1, index)));
  };

  const activeX =
    hoverIndex !== null && count > 0
      ? count === 1
        ? PAD.left + plotWidth / 2
        : PAD.left + (hoverIndex / (count - 1)) * plotWidth
      : null;
  const markerIndex = count === 1 ? 0 : hoverIndex;

  const tooltipAlignRight =
    activeX !== null && activeX > PAD.left + plotWidth * 0.58;
  const tooltipLeftPct =
    activeX !== null ? (activeX / VIEW_WIDTH) * 100 : 0;

  const activeEntries =
    hoverIndex !== null
      ? series.map((s) => ({
          id: s.id,
          label: s.label,
          color: s.color,
          value: s.values[hoverIndex] ?? 0,
        }))
      : [];
  const activeTotal = activeEntries.reduce((sum, item) => sum + item.value, 0);
  const axisFormatter = formatAxisValue ?? formatValue;

  return (
    <div className="usage-editorial-chart">
      <div className="usage-editorial-chart__head">
        <h3 className="usage-editorial-chart__title">{title}</h3>
        {meta ? <span className="usage-editorial-chart__meta">{meta}</span> : null}
      </div>

      {!hasData ? (
        <div className="usage-editorial-chart__empty">{emptyLabel}</div>
      ) : (
        <div className="usage-editorial-chart__wrap" ref={wrapRef}>
          <svg
            className="usage-editorial-chart__svg"
            viewBox={`0 0 ${VIEW_WIDTH} ${VIEW_HEIGHT}`}
            preserveAspectRatio="none"
            role="img"
            aria-label={title}
          >
            {yTicks.map((tick) => (
              <g key={tick.y}>
                <line
                  className="usage-editorial-chart__grid"
                  x1={PAD.left}
                  x2={PAD.left + plotWidth}
                  y1={tick.y}
                  y2={tick.y}
                />
                <text
                  className="usage-editorial-chart__axis-label"
                  x={PAD.left - 8}
                  y={tick.y + 4}
                  textAnchor="end"
                >
                  {tick.value === 0 ? '0' : axisFormatter(tick.value)}
                </text>
              </g>
            ))}

            {xTicks.map((tick, idx) => (
              <text
                key={`${tick.label}-${idx}`}
                className="usage-editorial-chart__axis-label"
                x={tick.x}
                y={VIEW_HEIGHT - 6}
                textAnchor={tick.anchor}
              >
                {tick.label}
              </text>
            ))}

            {count > 1 && paths.map(({ series: s, d }) => (
              <path
                key={s.id}
                className="usage-editorial-chart__line"
                d={d}
                stroke={s.color}
                strokeWidth={s.strokeWidth ?? 1.75}
                vectorEffect="non-scaling-stroke"
              />
            ))}

            {activeX !== null ? (
              <line
                className="usage-editorial-chart__cursor"
                x1={activeX}
                x2={activeX}
                y1={PAD.top}
                y2={baselineY}
                vectorEffect="non-scaling-stroke"
              />
            ) : null}

            {markerIndex !== null
              ? paths.map(({ series: s, points }) => {
                  const pt = points[markerIndex];
                  if (!pt) return null;
                  return (
                    <circle
                      key={s.id}
                      cx={pt.x}
                      cy={pt.y}
                      r={3.2}
                      fill={s.color}
                    />
                  );
                })
              : null}

            <rect
              x={PAD.left}
              y={PAD.top}
              width={plotWidth}
              height={plotHeight}
              fill="transparent"
              onMouseMove={handleMouseMove}
              onMouseLeave={() => setHoverIndex(null)}
            />
          </svg>

          {hoverIndex !== null ? (
            <div
              className="usage-editorial-chart__tooltip"
              style={
                tooltipAlignRight
                  ? { right: `calc(${(100 - tooltipLeftPct).toFixed(2)}% + 12px)` }
                  : { left: `calc(${tooltipLeftPct.toFixed(2)}% + 12px)` }
              }
            >
              <p className="usage-editorial-chart__tooltip-date">
                {tooltipLabels?.[hoverIndex] ?? labels[hoverIndex]}
              </p>
              <ul className="usage-editorial-chart__tooltip-list">
                {activeEntries.map((entry) => (
                  <li key={entry.id} className="usage-editorial-chart__tooltip-item">
                    <span className="usage-editorial-chart__tooltip-name">
                      <span
                        className="usage-editorial-hero__row-dot"
                        style={{ backgroundColor: entry.color }}
                      />
                      {entry.label}
                    </span>
                    <span className="usage-editorial-chart__tooltip-val">
                      {formatValue(entry.value)}
                    </span>
                  </li>
                ))}
              </ul>
              {series.length > 1 && totalLabel ? (
                <div className="usage-editorial-chart__tooltip-total">
                  <span>{totalLabel}</span>
                  <span>{formatValue(activeTotal)}</span>
                </div>
              ) : null}
            </div>
          ) : null}
        </div>
      )}
    </div>
  );
}
