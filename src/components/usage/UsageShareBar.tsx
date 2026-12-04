import type { ReactNode } from 'react';
import { formatEditorialPercent } from './usageMonotoneMath';
import './usageEditorial.css';

export interface UsageShareSegment {
  readonly id: string;
  readonly label: string;
  readonly value: number;
  readonly color: string;
}

export interface UsageShareBarProps {
  readonly title: string;
  readonly segments: readonly UsageShareSegment[];
  readonly formatValue: (value: number) => string;
  readonly aside?: ReactNode;
}

const DEFAULT_GRAYSCALE_TONES = [
  'var(--usage-tone-4)',
  'var(--usage-tone-3)',
  'var(--usage-tone-2)',
  'var(--usage-tone-1)',
  'var(--usage-tone-5)',
];

export function usageGrayscaleTone(index: number): string {
  return DEFAULT_GRAYSCALE_TONES[index % DEFAULT_GRAYSCALE_TONES.length];
}

export function UsageShareBar({
  title,
  segments,
  formatValue,
  aside,
}: UsageShareBarProps) {
  const visible = segments.filter((segment) => Number.isFinite(segment.value) && segment.value > 0);
  const total = visible.reduce((sum, segment) => sum + segment.value, 0);
  if (total <= 0) {
    return null;
  }

  return (
    <div className="usage-editorial-share">
      <div className="usage-editorial-share__head">
        <h3 className="usage-editorial-share__title">{title}</h3>
        {aside ? <span className="usage-editorial-share__aside">{aside}</span> : null}
      </div>

      <div className="usage-editorial-share__bar" role="presentation">
        {visible.map((segment) => {
          const shareText = formatEditorialPercent(segment.value / total);
          return (
            <div
              key={segment.id}
              className="usage-editorial-share__seg"
              style={{ flex: `${segment.value} 1 0`, backgroundColor: segment.color }}
              title={`${segment.label} · ${formatValue(segment.value)} · ${shareText}`}
            />
          );
        })}
      </div>

      <ul className="usage-editorial-share__legend" aria-label={title}>
        {visible.map((segment) => {
          const shareText = formatEditorialPercent(segment.value / total);
          return (
            <li
              key={segment.id}
              className="usage-editorial-share__legend-item"
              title={`${segment.label} · ${formatValue(segment.value)} (${shareText})`}
            >
              <span
                className="usage-editorial-share__swatch"
                style={{ backgroundColor: segment.color }}
                aria-hidden="true"
              />
              <span className="usage-editorial-share__legend-label">{segment.label}</span>
              <span className="usage-editorial-share__legend-val">
                {formatValue(segment.value)}
              </span>
            </li>
          );
        })}
      </ul>
    </div>
  );
}
