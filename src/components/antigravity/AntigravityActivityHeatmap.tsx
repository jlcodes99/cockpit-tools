import { useId, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent } from 'react';
import { useTranslation } from 'react-i18next';
import { Calendar, X } from 'lucide-react';
import type { HeatmapDayPoint } from '../../types/antigravityTokenUsage';
import {
  formatSessionUsageCount,
  formatSessionUsageTokensShort,
} from '../../utils/codexSessionUsageFormat';

interface HeatmapCell {
  date: string;
  point: HeatmapDayPoint | null;
  level: number;
}

const HEATMAP_DAYS = 365;

function moveDayFocus(event: KeyboardEvent<HTMLDivElement>) {
  if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
  const days = Array.from(event.currentTarget.querySelectorAll('button'));
  const index = days.findIndex((day) => day === event.target);
  if (index < 0) return;
  let next: number;
  switch (event.key) {
    case 'ArrowLeft': next = index - 7; break;
    case 'ArrowRight': next = index + 7; break;
    case 'ArrowUp': next = index - 1; break;
    case 'ArrowDown': next = index + 1; break;
    case 'Home': next = 0; break;
    case 'End': next = days.length - 1; break;
    default: return;
  }
  event.preventDefault();
  days[next]?.focus();
}

export function formatUsdShort(usd: number | undefined | null): string {
  const val = Number(usd ?? 0);
  if (!Number.isFinite(val) || val <= 0) return '$0.00';
  if (val < 0.01) return `$${val.toFixed(4)}`;
  return `$${val.toFixed(2)}`;
}

export function AntigravityActivityHeatmap({
  points,
  selectedDate,
  onSelectDate,
  lang,
}: {
  points: HeatmapDayPoint[];
  selectedDate: string | null;
  onSelectDate: (date: string | null) => void;
  lang: string;
}) {
  const { t } = useTranslation();
  const headingId = useId();
  const gridWrapRef = useRef<HTMLDivElement>(null);
  const [focusedDate, setFocusedDate] = useState<string | null>(null);

  const { weeks, activeDaysCount, peakDay, today, firstDay, byDate } = useMemo(() => {
    const now = new Date();
    // Start from the user's local date and do calendar arithmetic in UTC.
    const cursor = new Date(Date.UTC(now.getFullYear(), now.getMonth(), now.getDate()));
    const today = cursor.toISOString().slice(0, 10);
    cursor.setUTCDate(cursor.getUTCDate() - HEATMAP_DAYS + 1);
    const firstDay = cursor.toISOString().slice(0, 10);
    const leadingDays = cursor.getUTCDay();
    const daysThroughToday = leadingDays + HEATMAP_DAYS;
    const columnCount = Math.ceil(daysThroughToday / 7);
    cursor.setUTCDate(cursor.getUTCDate() - leadingDays);

    const byDate = new Map(points.map((point) => [point.date, point]));
    const monthFormat = new Intl.DateTimeFormat(lang, { month: 'short', timeZone: 'UTC' });
    const weeks: { days: HeatmapCell[]; month: string }[] = [];
    let activeDaysCount = 0;
    let peakDay: HeatmapDayPoint | null = null;
    for (let week = 0; week < columnCount; week += 1) {
      const days: HeatmapCell[] = [];
      let month = '';
      for (let weekday = 0; weekday < 7; weekday += 1) {
        const index = week * 7 + weekday;
        const inRange = index >= leadingDays && index < daysThroughToday;
        const date = inRange ? cursor.toISOString().slice(0, 10) : '';
        const point = date ? byDate.get(date) ?? null : null;
        if (inRange && cursor.getUTCDate() === 1) month = monthFormat.format(cursor);
        days.push({ date, point, level: point?.level ?? 0 });
        if (point && point.totalTokens > 0) {
          activeDaysCount += 1;
          if (!peakDay || point.totalTokens > peakDay.totalTokens) peakDay = point;
        }
        cursor.setUTCDate(cursor.getUTCDate() + 1);
      }
      weeks.push({ days, month });
    }

    return { weeks, activeDaysCount, peakDay, today, firstDay, byDate };
  }, [points, lang]);

  const tabDate = [focusedDate, selectedDate].find(
    (date) => date && date >= firstDay && date <= today,
  ) ?? today;

  useLayoutEffect(() => {
    // Keep the current week in view on narrower windows.
    const wrap = gridWrapRef.current;
    if (wrap) wrap.scrollLeft = wrap.scrollWidth;
  }, []);

  return (
    <section className="ag-token-section ag-heatmap-card">
      <div className="ag-token-section__head">
        <div className="ag-heatmap-head__title">
          <Calendar size={15} />
          <h4 id={headingId}>
            {t(
              'antigravityTokenUsage.heatmap.title',
              'Activity Heatmap (Click a Day to Filter)',
            )}
          </h4>
          {focusedDate && (
            <span className="ag-heatmap-head__meta" aria-hidden="true">
              {focusedDate} · {t('antigravityTokenUsage.cards.total', 'Total Tokens')}{' '}
              {formatSessionUsageCount(byDate.get(focusedDate)?.totalTokens ?? 0)}
            </span>
          )}
          <span className="ag-heatmap-head__meta" hidden={Boolean(focusedDate)}>
            {t('antigravityTokenUsage.heatmap.activeDays', {
              count: activeDaysCount,
              defaultValue: '{{count}} active days',
            })}
            {peakDay ? (
              <>
                {' · '}
                {t('antigravityTokenUsage.heatmap.peak', {
                  date: peakDay.date,
                  tokens: formatSessionUsageTokensShort(
                    peakDay.totalTokens,
                    lang,
                    1,
                  ),
                  defaultValue: 'Peak {{date}} ({{tokens}})',
                })}
              </>
            ) : null}
          </span>
        </div>

        <div className="ag-heatmap-head__controls">
          {selectedDate ? (
            <button
              type="button"
              className="btn btn-secondary btn-sm ag-heatmap-clear-btn"
              onClick={() => onSelectDate(null)}
            >
              <span>{selectedDate}</span>
              <X size={12} />
            </button>
          ) : null}
          <div className="ag-heatmap-legend" aria-hidden="true">
            <span>{t('antigravityTokenUsage.heatmap.less', 'Less')}</span>
            {[0, 1, 2, 3, 4].map((lv) => (
              <i
                key={lv}
                className={`ag-heatmap-cell is-level-${lv}`}
              />
            ))}
            <span>{t('antigravityTokenUsage.heatmap.more', 'More')}</span>
          </div>
        </div>
      </div>

      <div ref={gridWrapRef} className="ag-heatmap-grid-wrap">
        <div
          className="ag-heatmap-grid"
          role="group"
          aria-labelledby={headingId}
          onKeyDown={moveDayFocus}
          onBlur={(event) => {
            if (!event.currentTarget.contains(event.relatedTarget)) setFocusedDate(null);
          }}
        >
          {weeks.map(({ days, month }, wIdx) => (
            <div key={wIdx} className="ag-heatmap-col">
              {month && <span className="ag-heatmap-month" aria-hidden="true">{month}</span>}
              {days.map((cell, dIdx) => {
                if (!cell.date) {
                  return (
                    <span
                      key={dIdx}
                      className="ag-heatmap-cell is-padding"
                      aria-hidden="true"
                    />
                  );
                }
                const isSelected = selectedDate === cell.date;
                const tok = cell.point?.totalTokens ?? 0;
                const turns = cell.point?.turnCount ?? 0;
                const cost = formatUsdShort(cell.point?.estimatedCostUsd);
                const tip =
                  tok > 0
                    ? `${cell.date}\n${formatSessionUsageCount(tok)} tokens (${turns} turns · ≈ ${cost})`
                    : `${cell.date} · 0 tokens`;
                return (
                  <button
                    key={cell.date}
                    type="button"
                    className={`ag-heatmap-cell is-level-${cell.level}${isSelected ? ' is-selected' : ''}`}
                    title={tip}
                    aria-label={tip}
                    aria-pressed={isSelected}
                    tabIndex={cell.date === tabDate ? 0 : -1}
                    onFocus={(event) => {
                      setFocusedDate(cell.date);
                      event.currentTarget.scrollIntoView({ block: 'nearest', inline: 'nearest' });
                    }}
                    onClick={() =>
                      onSelectDate(isSelected ? null : cell.date)
                    }
                  />
                );
              })}
            </div>
          ))}
        </div>
      </div>
    </section>
  );
}
