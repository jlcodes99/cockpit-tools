import type {
  QuotaCalibrationEra,
  QuotaCalibrationResponse,
} from '../types/antigravityTokenUsage';

export function maskQuotaCalibrationEmail(email: string): string {
  const trimmed = email.trim();
  if (!trimmed) return '***';
  const atIndex = trimmed.indexOf('@');
  if (atIndex === -1) {
    return trimmed.length > 2 ? `${trimmed.slice(0, 2)}***` : '***';
  }
  const local = trimmed.slice(0, atIndex);
  const domain = trimmed.slice(atIndex + 1);
  const prefix = local.length >= 2 ? local.slice(0, 2) : local.slice(0, 1);
  return `${prefix}***@${domain}`;
}

export function formatCalibrationTimestamp(
  ms: number | null | undefined,
  lang: string,
  withYear = false,
): string {
  if (ms == null || !Number.isFinite(ms) || ms <= 0) return '—';
  const date = new Date(ms);
  if (Number.isNaN(date.getTime())) return '—';
  return date.toLocaleString(lang, {
    ...(withYear ? { year: 'numeric' } : {}),
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
  });
}

export function formatCalibrationUsd(
  val: number | null | undefined,
  decimals = 2,
): string {
  if (val == null || !Number.isFinite(val)) return '—';
  return `$${val.toFixed(decimals)}`;
}

export function parseLocalDateTimeInputMs(raw: string): number | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  const parsed = new Date(trimmed);
  const ms = parsed.getTime();
  return Number.isFinite(ms) ? ms : null;
}

export function resolveActiveCalibrationEra(
  data: QuotaCalibrationResponse | null,
  selectedEraId: string | null,
): QuotaCalibrationEra | null {
  if (!data) return null;
  if (selectedEraId === 'custom' && data.customWindow) {
    return data.customWindow;
  }
  if (selectedEraId) {
    const matched = data.eras.find((era) => era.id === selectedEraId);
    if (matched) return matched;
  }
  if (data.customWindow) {
    return data.customWindow;
  }
  return data.eras.length > 0 ? data.eras[data.eras.length - 1] : null;
}

export function formatTierBadgeLabel(tier: string): string {
  switch (tier.toLowerCase()) {
    case 'ultra':
      return 'Ultra';
    case 'pro':
      return 'Pro';
    case 'free':
      return 'Free';
    case 'all':
      return 'All';
    case 'account':
      return 'Account';
    default:
      return tier.toUpperCase();
  }
}
