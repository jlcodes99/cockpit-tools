export interface ChartPoint {
  readonly x: number;
  readonly y: number;
}

/**
 * Fritsch-Carlson monotone cubic Hermite interpolation tangents.
 * Guarantees smooth curves without overshoot or dipping below the baseline.
 */
export function computeMonotoneTangents(points: readonly ChartPoint[]): number[] {
  const count = points.length;
  if (count === 0) return [];
  if (count === 1) return [0];

  const slopes: number[] = [];
  for (let i = 0; i < count - 1; i += 1) {
    const dx = points[i + 1].x - points[i].x;
    const dy = points[i + 1].y - points[i].y;
    slopes.push(dx === 0 ? 0 : dy / dx);
  }

  const tangents = new Array<number>(count).fill(0);
  tangents[0] = slopes[0];
  tangents[count - 1] = slopes[count - 2];
  for (let i = 1; i < count - 1; i += 1) {
    const prev = slopes[i - 1];
    const next = slopes[i];
    tangents[i] = prev * next <= 0 ? 0 : (prev + next) / 2;
  }

  for (let i = 0; i < count - 1; i += 1) {
    const slope = slopes[i];
    if (slope === 0) {
      tangents[i] = 0;
      tangents[i + 1] = 0;
      continue;
    }
    const alpha = tangents[i] / slope;
    const beta = tangents[i + 1] / slope;
    const mag = alpha * alpha + beta * beta;
    if (mag > 9) {
      const scale = 3 / Math.sqrt(mag);
      tangents[i] = scale * alpha * slope;
      tangents[i + 1] = scale * beta * slope;
    }
  }

  return tangents;
}

export function buildMonotoneSvgPath(
  points: readonly ChartPoint[],
  minY = -Infinity,
  maxY = Infinity,
): string {
  if (points.length === 0) return '';
  if (points.length === 1) {
    return `M ${points[0].x.toFixed(2)} ${points[0].y.toFixed(2)}`;
  }

  const tangents = computeMonotoneTangents(points);
  let path = `M ${points[0].x.toFixed(2)} ${points[0].y.toFixed(2)}`;

  for (let i = 0; i < points.length - 1; i += 1) {
    const p0 = points[i];
    const p1 = points[i + 1];
    const segmentMinY = Math.max(minY, Math.min(p0.y, p1.y));
    const segmentMaxY = Math.min(maxY, Math.max(p0.y, p1.y));
    const clampSegmentY = (y: number) =>
      segmentMinY <= segmentMaxY
        ? Math.max(segmentMinY, Math.min(segmentMaxY, y))
        : Math.max(minY, Math.min(maxY, y));
    const dx = (p1.x - p0.x) / 3;
    const c1x = p0.x + dx;
    const c1y = clampSegmentY(p0.y + tangents[i] * dx);
    const c2x = p1.x - dx;
    const c2y = clampSegmentY(p1.y - tangents[i + 1] * dx);
    path += ` C ${c1x.toFixed(2)} ${c1y.toFixed(2)}, ${c2x.toFixed(2)} ${c2y.toFixed(2)}, ${p1.x.toFixed(2)} ${p1.y.toFixed(2)}`;
  }

  return path;
}

export function computeNiceAxisMax(maxValue: number): number {
  if (!Number.isFinite(maxValue) || maxValue <= 0) {
    return 1;
  }
  const exponent = Math.floor(Math.log10(maxValue));
  const base = 10 ** exponent;
  const fraction = maxValue / base;
  const niceFraction =
    fraction <= 1 ? 1 : fraction <= 2 ? 2 : fraction <= 5 ? 5 : 10;
  return niceFraction * base;
}

export function formatEditorialUsd(value: number, lang = 'en'): string {
  const safe = Number.isFinite(value) ? value : 0;
  const abs = Math.abs(safe);
  const decimals = abs > 0 && abs < 0.01 ? 4 : 2;
  try {
    return new Intl.NumberFormat(lang, {
      style: 'currency',
      currency: 'USD',
      minimumFractionDigits: decimals,
      maximumFractionDigits: decimals,
    }).format(safe);
  } catch {
    return `$${safe.toFixed(decimals)}`;
  }
}

export function formatEditorialPercent(ratio: number): string {
  if (!Number.isFinite(ratio) || ratio <= 0) return '0%';
  const pct = ratio * 100;
  if (pct < 0.1) return '<0.1%';
  return pct >= 99.95 ? '100%' : `${pct.toFixed(1)}%`;
}
