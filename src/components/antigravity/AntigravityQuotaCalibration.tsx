import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import {
  ArrowUpRight,
  Calendar,
  ChevronDown,
  ChevronUp,
  Cpu,
  Eye,
  EyeOff,
  Gauge,
  RefreshCw,
  ShieldCheck,
  Sparkles,
  Users,
} from 'lucide-react';
import { analyzeAntigravityQuotaCapacity } from '../../services/antigravityTokenUsageService';
import { getPlatformPlanBadge, platformPlanBadgeClasses } from '../../presentation/platformPlanBadge';
import type {
  QuotaCalibrationRequest,
  QuotaCalibrationResponse,
  SmartAccountUsageBreakdown,
  SmartTierEstimate,
} from '../../types/antigravityTokenUsage';
import {
  formatCalibrationTimestamp,
  formatCalibrationUsd,
  formatTierBadgeLabel,
  maskQuotaCalibrationEmail,
  parseLocalDateTimeInputMs,
} from '../../utils/antigravityQuotaCalibration';
import {
  formatSessionUsageCount,
  formatSessionUsageTokensShort,
} from '../../utils/codexSessionUsageFormat';

function ConfidenceBadge({ confidence }: { confidence: string }) {
  const { t } = useTranslation();
  const normalized =
    confidence === 'high' || confidence === 'medium' ? confidence : 'low';
  const label =
    normalized === 'high'
      ? t('antigravityTokenUsage.calibration.confidence.high', 'High confidence')
      : normalized === 'medium'
        ? t('antigravityTokenUsage.calibration.confidence.medium', 'Medium confidence')
        : t('antigravityTokenUsage.calibration.confidence.low', 'Low sample');

  return <span className={`ag-cal-badge is-${normalized}`}>{label}</span>;
}

function formatPctValue(val: number | null | undefined): string {
  if (val == null || !Number.isFinite(val)) return '—';
  return val >= 10 || Number.isInteger(val) ? `${val.toFixed(0)}%` : `${val.toFixed(1)}%`;
}

function toLocalDateTimeInputValue(date: Date): string {
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}T${pad(
    date.getHours(),
  )}:${pad(date.getMinutes())}`;
}

type CalibrationRangePreset = '7d' | '14d' | '30d' | 'custom';

function TierHeroCard({
  estimate,
  rangeLabel,
  lang,
  onSelectTierDetail,
  selected,
}: {
  estimate: SmartTierEstimate;
  rangeLabel: string;
  lang: string;
  onSelectTierDetail: () => void;
  selected: boolean;
}) {
  const { t } = useTranslation();
  const tierLabel = formatTierBadgeLabel(estimate.tier);

  return (
    <article
      className={`ag-cal-tier-card is-${estimate.tier} ${selected ? 'is-selected' : ''}`}
      role="button"
      tabIndex={0}
      aria-pressed={selected}
      onClick={onSelectTierDetail}
      onKeyDown={event => {
        if (event.key !== 'Enter' && event.key !== ' ') return;
        event.preventDefault();
        onSelectTierDetail();
      }}
    >
      <div className="ag-cal-tier-card__head">
        <div className="ag-cal-tier-card__title-wrap">
          <strong className="ag-cal-tier-card__title">
            {t('antigravityTokenUsage.calibration.smart.tierCardTitle', {
              tier: tierLabel,
              defaultValue: '{{tier}} Weekly Quota Equivalent',
            })}
          </strong>
          <span className="ag-cal-tier-card__count">
            {t('antigravityTokenUsage.calibration.smart.accountCountShort', {
              count: estimate.accountCount,
              defaultValue: '{{count}} acct',
            })}
          </span>
        </div>
        <div className="ag-cal-tier-card__badges">
          {estimate.isSharedPoolDetected ? (
            <span
              className="ag-cal-carpool-badge"
              title={t('antigravityTokenUsage.calibration.smart.carpoolTooltip', {
                pct: Math.round(estimate.remoteDropRatio * 100),
                defaultValue:
                  'Shared / family pool detected (~{{pct}}% quota drops occurred with zero local activity). Capacity is auto-calibrated from solo high-spend hours.',
              })}
            >
              <Users size={12} />
              {t('antigravityTokenUsage.calibration.smart.carpoolBadge', 'Shared Pool')}
            </span>
          ) : null}
          <ConfidenceBadge confidence={estimate.confidence} />
        </div>
      </div>

      <div className="ag-cal-tier-card__metrics">
        <div className="ag-cal-tier-card__metric is-primary">
          <span className="ag-cal-tier-card__metric-label">
            <Gauge size={13} />
            {t(
              'antigravityTokenUsage.calibration.smart.weeklyApiValue',
              '100% Weekly Equiv. API Price',
            )}
          </span>
          <strong className="ag-cal-tier-card__metric-value">
            {formatCalibrationUsd(estimate.weeklyUsd)}
          </strong>
          <span className="ag-cal-tier-card__metric-sub">
            {estimate.h5Usd != null
              ? t('antigravityTokenUsage.calibration.smart.h5PoolInline', {
                  usd: formatCalibrationUsd(estimate.h5Usd),
                  ratio: estimate.ratio5hToWeekly?.toFixed(1) ?? '4.0',
                  defaultValue: '5h pool {{usd}} · 5h/wk {{ratio}}×',
                })
              : t(
                  'antigravityTokenUsage.calibration.smart.pendingSample',
                  'Collecting quota samples…',
                )}
          </span>
        </div>

        <div className="ag-cal-tier-card__metric is-neon">
          <span className="ag-cal-tier-card__metric-label">
            <Sparkles size={13} />
            {t(
              'antigravityTokenUsage.calibration.smart.neonWeeklyTokens',
              'Gemini 4 Neon Equiv. Tokens (100% Weekly)',
            )}
          </span>
          <strong className="ag-cal-tier-card__metric-value">
            {estimate.neonWeeklyTokens != null
              ? formatSessionUsageTokensShort(estimate.neonWeeklyTokens, lang, 2)
              : '—'}
          </strong>
          <span className="ag-cal-tier-card__metric-sub">
            {estimate.neonH5Tokens != null
              ? t('antigravityTokenUsage.calibration.smart.neonH5Inline', {
                  h5: formatSessionUsageTokensShort(estimate.neonH5Tokens, lang, 2),
                  rate: formatCalibrationUsd(estimate.neonBlendedUsdPerMillion, 4),
                  defaultValue: '5h {{h5}} · {{rate}}/1M',
                })
              : t('antigravityTokenUsage.calibration.smart.neonRateOnly', {
                  rate: formatCalibrationUsd(estimate.neonBlendedUsdPerMillion, 4),
                  defaultValue: 'Blended {{rate}}/1M',
                })}
          </span>
        </div>
      </div>

      <div className="ag-cal-tier-card__foot">
        <span
          title={estimate.sampleWindowStartMs != null && estimate.sampleWindowEndMs != null
            ? `${formatCalibrationTimestamp(estimate.sampleWindowStartMs, lang, true)} – ${formatCalibrationTimestamp(estimate.sampleWindowEndMs, lang, true)}`
            : undefined}
        >
          <ShieldCheck size={12} />
          {estimate.cacheHitPct == null
            ? rangeLabel
            : t('antigravityTokenUsage.calibration.smart.cacheBasis', {
                range: rangeLabel,
                pct: estimate.cacheHitPct.toFixed(1),
                defaultValue: '{{range}} · Cache hit {{pct}}%',
              })}
        </span>
        {estimate.neonRemainingWeeklyTokens != null ? (
          <span className="ag-cal-tier-card__rem">
            {t('antigravityTokenUsage.calibration.smart.remainingNeon', {
              tokens: formatSessionUsageTokensShort(estimate.neonRemainingWeeklyTokens, lang, 2),
              defaultValue: 'Est. Remaining: {{tokens}} Neon',
            })}
          </span>
        ) : null}
      </div>
    </article>
  );
}

export function AntigravityQuotaCalibration({
  onInspectAccount,
  initiallyMasked = false,
}: {
  onInspectAccount?: (accountId: string) => void;
  initiallyMasked?: boolean;
}) {
  const { t, i18n } = useTranslation();
  const lang = i18n.resolvedLanguage || i18n.language || 'en';

  const [maskEmails, setMaskEmails] = useState(initiallyMasked);
  const [selectedTier, setSelectedTier] = useState<string>('');
  const [showAllModels, setShowAllModels] = useState<boolean>(false);
  const [rangePreset, setRangePreset] = useState<CalibrationRangePreset>('14d');
  const [customSince, setCustomSince] = useState<string>(() =>
    toLocalDateTimeInputValue(new Date(Date.now() - 7 * 86_400_000)),
  );
  const [customUntil, setCustomUntil] = useState<string>(() =>
    toLocalDateTimeInputValue(new Date()),
  );

  const rangeLabels = {
    '7d': t('antigravityTokenUsage.range.7d', 'Last 7 Days'),
    '14d': t('antigravityTokenUsage.calibration.smart.range14d', 'Last 14 Days'),
    '30d': t('antigravityTokenUsage.range.30d', 'Last 30 Days'),
    custom: t('antigravityTokenUsage.range.custom', 'Custom Range'),
  };
  const [data, setData] = useState<
    (QuotaCalibrationResponse & { preset: CalibrationRangePreset }) | null
  >(null);
  const [loading, setLoading] = useState<boolean>(true);
  const [error, setError] = useState<string>('');
  const reqSeqRef = useRef(0);

  const loadCalibration = useCallback(async () => {
    const req: QuotaCalibrationRequest = { tier: 'all' };
    if (rangePreset === 'custom') {
      req.sinceMs = parseLocalDateTimeInputMs(customSince) ?? undefined;
      req.untilMs = parseLocalDateTimeInputMs(customUntil) ?? undefined;
    } else {
      // A manual refresh must also advance the rolling window.
      const days = rangePreset === '7d' ? 7 : rangePreset === '30d' ? 30 : 14;
      req.untilMs = Date.now();
      req.sinceMs = req.untilMs - days * 86_400_000;
    }

    const seq = ++reqSeqRef.current;
    setLoading(true);
    setError('');
    try {
      const res = await analyzeAntigravityQuotaCapacity(req);
      if (seq === reqSeqRef.current) {
        setData({ ...res, preset: rangePreset });
      }
    } catch (err) {
      if (seq === reqSeqRef.current) {
        setError(err instanceof Error ? err.message : String(err));
      }
    } finally {
      if (seq === reqSeqRef.current) {
        setLoading(false);
      }
    }
  }, [customSince, customUntil, rangePreset]);

  useEffect(() => {
    void loadCalibration();
  }, [loadCalibration]);

  // Display Pro & Ultra cards directly (and Free only if no Pro/Ultra exists)
  const visibleTierEstimates = useMemo<SmartTierEstimate[]>(() => {
    const all = data?.tierEstimates ?? [];
    const paid = all.filter((e) => e.tier === 'pro' || e.tier === 'ultra');
    if (paid.length > 0) return paid;
    return all;
  }, [data?.tierEstimates]);

  const activeTierEstimate = useMemo<SmartTierEstimate | null>(() => {
    if (visibleTierEstimates.length === 0) return null;
    if (selectedTier) {
      const match = visibleTierEstimates.find((e) => e.tier === selectedTier);
      if (match) return match;
    }
    return (
      visibleTierEstimates.find((e) => e.tier === 'pro') ??
      visibleTierEstimates[0]
    );
  }, [selectedTier, visibleTierEstimates]);

  const accountBreakdowns = useMemo<SmartAccountUsageBreakdown[]>(() => {
    return data?.accountBreakdowns ?? [];
  }, [data?.accountBreakdowns]);

  const ultraCarpoolAccounts = useMemo(
    () =>
      accountBreakdowns.filter(
        (acc) => acc.tier === 'ultra' && (acc.isSharedCarpool || acc.remoteDropRatio >= 0.08),
      ),
    [accountBreakdowns],
  );

  const displayEmail = (email: string) =>
    maskEmails ? maskQuotaCalibrationEmail(email) : email;
  const planBadge = (account: SmartAccountUsageBreakdown) => {
    const badge = getPlatformPlanBadge('antigravity', {
      quota: { subscription_tier: account.subscriptionTier ?? undefined },
    }, t);
    return <span className={platformPlanBadgeClasses('antigravity', badge.className)} title={badge.title}>{badge.label}</span>;
  };

  return (
    <div className="ag-cal-root">
      <div className="ag-cal-smart-header">
        <div className="ag-cal-smart-header__summary">
          <div className="ag-cal-range-bar">
            <div className="usage-editorial-segmented" role="tablist">
              {(Object.keys(rangeLabels) as CalibrationRangePreset[]).map((presetKey) => (
                <button
                  key={presetKey}
                  type="button"
                  role="tab"
                  aria-selected={rangePreset === presetKey}
                  className={`usage-editorial-segmented__btn ${
                    rangePreset === presetKey ? 'is-active' : ''
                  }`}
                  onClick={() => setRangePreset(presetKey)}
                >
                  {rangeLabels[presetKey]}
                </button>
              ))}
            </div>
            {rangePreset === 'custom' ? (
              <div className="ag-cal-custom-range">
                <Calendar size={13} />
                <input
                  type="datetime-local"
                  className="ag-cal-datetime-input"
                  value={customSince}
                  onChange={(e) => setCustomSince(e.target.value)}
                  aria-label={t('antigravityTokenUsage.calibration.smart.customStart', 'Start time')}
                />
                <span className="ag-cal-range-sep">→</span>
                <input
                  type="datetime-local"
                  className="ag-cal-datetime-input"
                  value={customUntil}
                  onChange={(e) => setCustomUntil(e.target.value)}
                  aria-label={t('antigravityTokenUsage.calibration.smart.customEnd', 'End time')}
                />
              </div>
            ) : null}
          </div>
          <span className="ag-cal-smart-header__note">
            <Cpu size={14} />
            {t('antigravityTokenUsage.calibration.smart.subtitle', {
              range: rangeLabels[rangePreset],
              defaultValue: '{{range}} · Estimates the Pro / Ultra weekly quota in API costs and Gemini 4 Neon tokens from quota drops and local usage.',
            })}
          </span>
        </div>
        <div className="ag-token-usage__actions">
          <button
            type="button"
            className="btn btn-secondary"
            onClick={() => setMaskEmails((prev) => !prev)}
            title={t('antigravityTokenUsage.calibration.actions.toggleMask', 'Mask account emails')}
          >
            {maskEmails ? <EyeOff size={14} /> : <Eye size={14} />}
            {maskEmails
              ? t('antigravityTokenUsage.calibration.actions.unmask', 'Show Emails')
              : t('antigravityTokenUsage.calibration.actions.mask', 'Mask Emails')}
          </button>

          <button
            type="button"
            className="btn btn-secondary"
            onClick={() => void loadCalibration()}
            disabled={loading}
          >
            <RefreshCw size={14} className={loading ? 'spin' : undefined} />
            {t('antigravityTokenUsage.actions.refresh', 'Refresh')}
          </button>
        </div>
      </div>

      {error ? <div className="ag-token-usage__error">{error}</div> : null}

      {loading && !data ? (
        <div className="ag-token-usage__empty">
          {t('common.loading', 'Loading...')}
        </div>
      ) : null}

      {data && !data.hasQuotaHistory ? (
        <div className="ag-token-usage__empty">
          <h4>
            {t(
              'antigravityTokenUsage.calibration.empty.title',
              'No quota observation history recorded yet',
            )}
          </h4>
          <p>
            {t(
              'antigravityTokenUsage.calibration.empty.desc',
              'Refresh your Antigravity accounts in Cockpit Tools while using the IDE so quota drops can be correlated against local token consumption.',
            )}
          </p>
        </div>
      ) : null}

      {data && data.hasQuotaHistory ? (
        <>
          {visibleTierEstimates.length > 0 ? (
            <div
              className={`ag-cal-tier-grid ${
                visibleTierEstimates.length === 1 ? 'is-single' : ''
              }`}
            >
              {visibleTierEstimates.map((estimate) => (
                <TierHeroCard
                  key={estimate.tier}
                  estimate={estimate}
                  rangeLabel={rangeLabels[data.preset]}
                  lang={lang}
                  selected={activeTierEstimate?.tier === estimate.tier}
                  onSelectTierDetail={() => setSelectedTier(estimate.tier)}
                />
              ))}
            </div>
          ) : null}

          {ultraCarpoolAccounts.length > 0 ? (
            <section className="usage-editorial-section ag-cal-carpool-section">
              <div className="usage-editorial-section__head">
                <h4 className="usage-editorial-section__title">
                  <Users size={15} />
                  {t(
                    'antigravityTokenUsage.calibration.smart.carpoolSectionTitle',
                    'Ultra Shared Pool · This Device Usage',
                  )}
                </h4>
                <span className="usage-editorial-section__aside">
                  {t(
                    'antigravityTokenUsage.calibration.smart.carpoolSectionHint',
                    'Separates this machine’s consumption from family / carpool teammates within the current reset window',
                  )}
                </span>
              </div>

              <div className="ag-cal-carpool-cards">
                {ultraCarpoolAccounts.map((acc) => {
                  const wkTotal = acc.currentWeeklyTotalUsedPct;
                  const wkLocal = acc.currentWeeklyLocalUsedPct;
                  const h5Total = acc.currentH5TotalUsedPct;
                  const h5Local = acc.currentH5LocalUsedPct;
                  const emailText = displayEmail(acc.email);

                  return (
                    <article key={acc.accountId} className="ag-cal-carpool-card">
                      <div className="ag-cal-carpool-card__head">
                        <div className="ag-cal-carpool-card__identity">
                          <strong className="workspace-truncate" title={emailText}>{emailText}</strong>
                          {planBadge(acc)}
                          <span className="ag-cal-carpool-badge">
                            <Users size={11} />
                            {t('antigravityTokenUsage.calibration.smart.carpoolTag', 'Family / Shared')}
                          </span>
                        </div>
                        {onInspectAccount ? (
                          <button
                            type="button"
                            className="btn btn-secondary btn-sm ag-cal-inspect-btn"
                            onClick={() => onInspectAccount(acc.accountId)}
                          >
                            {t('antigravityTokenUsage.calibration.smart.viewAccountUsage', 'View Usage')}
                            <ArrowUpRight size={13} />
                          </button>
                        ) : null}
                      </div>

                      <div className="ag-cal-carpool-bars">
                        <div className="ag-cal-carpool-bar-item">
                          <div className="ag-cal-carpool-bar-row">
                            <span className="ag-cal-carpool-bar-label">
                              {t('antigravityTokenUsage.calibration.smart.localWeeklyUsed', 'This Device (Weekly)')}
                            </span>
                            <span className="ag-cal-carpool-bar-nums">
                              <strong>{formatPctValue(wkLocal)}</strong>
                              <span className="ag-cal-carpool-bar-muted">
                                {' / '}
                                {t('antigravityTokenUsage.calibration.smart.poolTotalUsed', {
                                  pct: formatPctValue(wkTotal),
                                  defaultValue: 'Pool used {{pct}}',
                                })}
                                {' · '}
                                {formatCalibrationUsd(acc.currentWeeklyLocalSpendUsd)}
                              </span>
                            </span>
                          </div>
                          <div className="ag-cal-carpool-track">
                            <div
                              className="ag-cal-carpool-fill is-total"
                              style={{ width: `${Math.min(100, wkTotal ?? 0)}%` }}
                            />
                            <div
                              className="ag-cal-carpool-fill is-local"
                              style={{ width: `${Math.min(100, wkLocal ?? 0)}%` }}
                            />
                          </div>
                        </div>

                        <div className="ag-cal-carpool-bar-item">
                          <div className="ag-cal-carpool-bar-row">
                            <span className="ag-cal-carpool-bar-label">
                              {t('antigravityTokenUsage.calibration.smart.localH5Used', 'This Device (5h Window)')}
                            </span>
                            <span className="ag-cal-carpool-bar-nums">
                              <strong>{formatPctValue(h5Local)}</strong>
                              <span className="ag-cal-carpool-bar-muted">
                                {' / '}
                                {t('antigravityTokenUsage.calibration.smart.poolTotalUsed', {
                                  pct: formatPctValue(h5Total),
                                  defaultValue: 'Pool used {{pct}}',
                                })}
                                {' · '}
                                {formatCalibrationUsd(acc.currentH5LocalSpendUsd)}
                              </span>
                            </span>
                          </div>
                          <div className="ag-cal-carpool-track">
                            <div
                              className="ag-cal-carpool-fill is-total"
                              style={{ width: `${Math.min(100, h5Total ?? 0)}%` }}
                            />
                            <div
                              className="ag-cal-carpool-fill is-local"
                              style={{ width: `${Math.min(100, h5Local ?? 0)}%` }}
                            />
                          </div>
                        </div>
                      </div>

                      <div className="ag-cal-carpool-card__foot">
                        <span>
                          {t('antigravityTokenUsage.calibration.smart.weeklyResetLabel', {
                            time: formatCalibrationTimestamp(acc.weeklyResetAt, lang),
                            defaultValue: 'Weekly reset: {{time}}',
                          })}
                        </span>
                        <span>
                          {t('antigravityTokenUsage.calibration.smart.h5ResetLabel', {
                            time: formatCalibrationTimestamp(acc.h5ResetAt, lang),
                            defaultValue: '5h reset: {{time}}',
                          })}
                        </span>
                        <span>
                          {t('antigravityTokenUsage.calibration.smart.local7dSummary', {
                            usd: formatCalibrationUsd(acc.last7dLocalSpendUsd),
                            tokens: formatSessionUsageTokensShort(acc.last7dLocalTokens, lang, 1),
                            defaultValue: 'This device 7d: {{usd}} ({{tokens}})',
                          })}
                        </span>
                      </div>
                    </article>
                  );
                })}
              </div>
            </section>
          ) : null}

          {activeTierEstimate ? (
            <section className="usage-editorial-section">
              <div className="usage-editorial-section__head">
                <div className="ag-cal-section-head-left">
                  <h4 className="usage-editorial-section__title">
                    {t('antigravityTokenUsage.calibration.smart.modelTableTitle', {
                      tier: formatTierBadgeLabel(activeTierEstimate.tier),
                      defaultValue: '{{tier}} Equivalent Model Token Capacity',
                    })}
                  </h4>
                  {visibleTierEstimates.length > 1 ? (
                    <div className="usage-editorial-segmented" role="tablist">
                      {visibleTierEstimates.map((est) => (
                        <button
                          key={est.tier}
                          type="button"
                          role="tab"
                          aria-selected={activeTierEstimate.tier === est.tier}
                          className={`usage-editorial-segmented__btn ${
                            activeTierEstimate.tier === est.tier ? 'is-active' : ''
                          }`}
                          onClick={() => setSelectedTier(est.tier)}
                        >
                          {formatTierBadgeLabel(est.tier)}
                        </button>
                      ))}
                    </div>
                  ) : null}
                </div>
                <button
                  type="button"
                  className="btn btn-secondary btn-sm"
                  onClick={() => setShowAllModels((prev) => !prev)}
                >
                  {showAllModels ? <ChevronUp size={13} /> : <ChevronDown size={13} />}
                  {showAllModels
                    ? t('antigravityTokenUsage.calibration.smart.showNeonOnly', 'Focus Neon')
                    : t('antigravityTokenUsage.calibration.smart.showAllModels', 'All Models')}
                </button>
              </div>
              <div className="usage-editorial-table-wrap">
                <table className="usage-editorial-table">
                  <thead>
                    <tr>
                      <th className="is-left">
                        {t('antigravityTokenUsage.calibration.columns.model', 'Model')}
                      </th>
                      <th>
                        {t('antigravityTokenUsage.calibration.columns.blendedRate', 'Blended $/1M')}
                      </th>
                      <th>
                        {t(
                          'antigravityTokenUsage.calibration.columns.weeklyCapacity',
                          '100% Weekly / Account',
                        )}
                      </th>
                      <th>
                        {t(
                          'antigravityTokenUsage.calibration.columns.h5Capacity',
                          '100% 5h / Account',
                        )}
                      </th>
                      <th>
                        {t(
                          'antigravityTokenUsage.calibration.columns.remainingWeekly',
                          'Est. Remaining (Tier)',
                        )}
                      </th>
                    </tr>
                  </thead>
                  <tbody>
                    {(showAllModels
                      ? activeTierEstimate.modelCapacities
                      : activeTierEstimate.modelCapacities.filter(
                          (m) => m.modelId === 'gemini-4-neon',
                        )
                    ).map((cap) => (
                      <tr
                        key={cap.modelId}
                        className={
                          cap.modelId === 'gemini-4-neon' ? 'ag-cal-row-active' : undefined
                        }
                      >
                        <td className="is-left is-primary">{cap.displayName}</td>
                        <td>{formatCalibrationUsd(cap.blendedUsdPerMillion, 4)}</td>
                        <td className="is-primary">
                          {cap.weeklyTokens != null
                            ? formatSessionUsageTokensShort(cap.weeklyTokens, lang, 2)
                            : '—'}
                        </td>
                        <td>
                          {cap.h5Tokens != null
                            ? formatSessionUsageTokensShort(cap.h5Tokens, lang, 2)
                            : '—'}
                        </td>
                        <td className="is-primary">
                          {cap.estimatedRemainingWeeklyTokens != null
                            ? formatSessionUsageTokensShort(
                                cap.estimatedRemainingWeeklyTokens,
                                lang,
                                2,
                              )
                            : '—'}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </section>
          ) : null}

          <section className="usage-editorial-section">
            <div className="usage-editorial-section__head">
              <h4 className="usage-editorial-section__title">
                {t(
                  'antigravityTokenUsage.calibration.smart.accountsTitle',
                  'Per-Account Quota & This-Device Usage',
                )}
              </h4>
              <span className="usage-editorial-section__aside">
                {t('antigravityTokenUsage.calibration.smart.accountsHint', {
                  total: accountBreakdowns.length,
                  defaultValue: '{{total}} accounts · Click an account to view its Session Usage',
                })}
              </span>
            </div>
            <div className="usage-editorial-table-wrap">
              <table className="usage-editorial-table">
                <thead>
                  <tr>
                    <th className="is-left">
                      {t('antigravityTokenUsage.calibration.columns.account', 'Account')}
                    </th>
                    <th className="is-left">
                      {t('antigravityTokenUsage.calibration.columns.tier', 'Tier')}
                    </th>
                    <th>
                      {t('antigravityTokenUsage.calibration.columns.h5Remaining', '5h Remaining')}
                    </th>
                    <th>
                      {t(
                        'antigravityTokenUsage.calibration.columns.weeklyRemaining',
                        'Weekly Remaining',
                      )}
                    </th>
                    <th>
                      {t(
                        'antigravityTokenUsage.calibration.smart.colLocalQuota',
                        'This Device (Wk / 5h)',
                      )}
                    </th>
                    <th>
                      {data.preset === '7d'
                        ? t(
                            'antigravityTokenUsage.calibration.smart.colLocal7d',
                            'This Device (7d)',
                          )
                        : t(
                            'antigravityTokenUsage.calibration.smart.colLocalWindow',
                            'This Device (Range)',
                          )}
                    </th>
                    <th>
                      {t('antigravityTokenUsage.calibration.columns.resetAt', 'Weekly Reset')}
                    </th>
                    {onInspectAccount ? <th /> : null}
                  </tr>
                </thead>
                <tbody>
                  {accountBreakdowns.map((acc) => {
                    const emailText = displayEmail(acc.email);
                    const winSpend = acc.windowLocalSpendUsd ?? acc.last7dLocalSpendUsd;
                    const winTokens = acc.windowLocalTokens ?? acc.last7dLocalTokens;
                    const winTurns = acc.windowTurns ?? acc.last7dTurns;
                    const hasLocal =
                      winSpend > 0 ||
                      acc.currentWeeklyLocalSpendUsd > 0 ||
                      acc.currentH5LocalSpendUsd > 0;
                    return (
                      <tr
                        key={acc.accountId}
                        className={
                          acc.tier === 'free' || acc.tier === 'unknown'
                            ? 'ag-cal-row-muted'
                            : undefined
                        }
                      >
                        <td className="is-left is-primary" title={emailText}>
                          <span className="ag-cal-acc-cell">
                            <span className="workspace-truncate">{emailText}</span>
                            {acc.isSharedCarpool ? (
                              <span
                                className="ag-cal-carpool-badge is-inline"
                                title={t('antigravityTokenUsage.calibration.smart.carpoolTooltip', {
                                  pct: Math.round(acc.remoteDropRatio * 100),
                                  defaultValue: 'Shared pool (~{{pct}}% remote drops)',
                                })}
                              >
                                <Users size={10} />
                                {t('antigravityTokenUsage.calibration.smart.carpoolShort', 'Shared')}
                              </span>
                            ) : null}
                          </span>
                        </td>
                        <td className="is-left">{planBadge(acc)}</td>
                        <td>
                          {acc.h5Remaining != null ? `${acc.h5Remaining}%` : '—'}
                        </td>
                        <td className="is-primary">
                          {acc.weeklyRemaining != null ? `${acc.weeklyRemaining}%` : '—'}
                        </td>
                        <td>
                          {acc.currentWeeklyLocalUsedPct != null ||
                          acc.currentH5LocalUsedPct != null
                            ? `${formatPctValue(acc.currentWeeklyLocalUsedPct)} / ${formatPctValue(
                                acc.currentH5LocalUsedPct,
                              )}`
                            : '—'}
                        </td>
                        <td>
                          {hasLocal ? (
                            <span
                              title={t('antigravityTokenUsage.calibration.smart.local7dTitle', {
                                turns: formatSessionUsageCount(winTurns),
                                tokens: formatSessionUsageTokensShort(
                                  winTokens,
                                  lang,
                                  2,
                                ),
                                defaultValue: '{{turns}} turns · {{tokens}}',
                              })}
                            >
                              {formatCalibrationUsd(winSpend)}
                            </span>
                          ) : (
                            '—'
                          )}
                        </td>
                        <td>
                          {formatCalibrationTimestamp(acc.weeklyResetAt, lang)}
                        </td>
                        {onInspectAccount ? (
                          <td>
                            <button
                              type="button"
                              className="btn btn-secondary btn-sm ag-cal-inspect-btn"
                              onClick={() => onInspectAccount(acc.accountId)}
                            >
                              {t('antigravityTokenUsage.calibration.smart.inspectBtn', 'Usage')}
                              <ArrowUpRight size={12} />
                            </button>
                          </td>
                        ) : null}
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
          </section>
        </>
      ) : null}
    </div>
  );
}
