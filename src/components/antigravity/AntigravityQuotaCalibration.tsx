import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import {
  AlertTriangle,
  Calendar,
  Cpu,
  Eye,
  EyeOff,
  Gauge,
  RefreshCw,
  ShieldCheck,
  Sparkles,
} from 'lucide-react';
import { SingleSelectDropdown, type SingleSelectOption } from '../SingleSelectDropdown';
import { analyzeAntigravityQuotaCapacity } from '../../services/antigravityTokenUsageService';
import { getAntigravityTierBadge } from '../../utils/account';
import type {
  QuotaCalibrationEra,
  QuotaCalibrationRequest,
  QuotaCalibrationResponse,
} from '../../types/antigravityTokenUsage';
import {
  formatCalibrationTimestamp,
  formatCalibrationUsd,
  formatTierBadgeLabel,
  maskQuotaCalibrationEmail,
  parseLocalDateTimeInputMs,
  resolveActiveCalibrationEra,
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

export function AntigravityQuotaCalibration() {
  const { t, i18n } = useTranslation();
  const lang = i18n.resolvedLanguage || i18n.language || 'en';

  const [tierFilter, setTierFilter] = useState<string>('auto');
  const [accountFilter, setAccountFilter] = useState<string>('');
  const [sinceInput, setSinceInput] = useState<string>('');
  const [selectedEraId, setSelectedEraId] = useState<string | null>(null);
  const [maskEmails, setMaskEmails] = useState<boolean>(false);

  const [data, setData] = useState<QuotaCalibrationResponse | null>(null);
  const [loading, setLoading] = useState<boolean>(true);
  const [error, setError] = useState<string>('');
  const reqSeqRef = useRef(0);

  const loadCalibration = useCallback(
    async (req: QuotaCalibrationRequest) => {
      const seq = ++reqSeqRef.current;
      setLoading(true);
      setError('');
      try {
        const res = await analyzeAntigravityQuotaCapacity(req);
        if (seq === reqSeqRef.current) {
          setData(res);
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
    },
    [],
  );

  const requestPayload = useMemo<QuotaCalibrationRequest>(() => {
    const sinceMs = parseLocalDateTimeInputMs(sinceInput);
    return {
      tier: accountFilter ? undefined : tierFilter,
      accountId: accountFilter || undefined,
      sinceMs: sinceMs ?? undefined,
    };
  }, [accountFilter, sinceInput, tierFilter]);

  useEffect(() => {
    void loadCalibration(requestPayload);
  }, [loadCalibration, requestPayload]);

  const tierOptions = useMemo<SingleSelectOption[]>(() => {
    const base: SingleSelectOption[] = [
      {
        value: 'auto',
        label: t('antigravityTokenUsage.calibration.scope.auto', 'Auto (Most active tier)'),
      },
      {
        value: 'all',
        label: t('antigravityTokenUsage.calibration.scope.all', 'All tiers'),
      },
    ];
    const tiers = data?.availableTiers ?? ['pro', 'ultra', 'free'];
    for (const tier of tiers) {
      if (tier === 'unknown') continue;
      base.push({
        value: tier,
        label: formatTierBadgeLabel(tier),
      });
    }
    return base;
  }, [data?.availableTiers, t]);

  const accountOptions = useMemo<SingleSelectOption[]>(() => {
    const opts: SingleSelectOption[] = [
      {
        value: '',
        label: t('antigravityTokenUsage.calibration.scope.allAccounts', 'All accounts in tier'),
      },
    ];
    for (const acc of data?.accounts ?? []) {
      const displayEmailText = maskEmails
        ? maskQuotaCalibrationEmail(acc.email)
        : acc.email;
      const tierBadge = getAntigravityTierBadge({
        subscription_tier: acc.subscriptionTier ?? undefined,
      });
      opts.push({
        value: acc.accountId,
        label: displayEmailText,
        title: displayEmailText,
        badge: (
          <span
            className={`tier-badge ${tierBadge.className}`}
            title={tierBadge.rawTier || tierBadge.label}
          >
            {tierBadge.label}
          </span>
        ),
      });
    }
    return opts;
  }, [data?.accounts, maskEmails, t]);

  const activeEra: QuotaCalibrationEra | null = useMemo(
    () => resolveActiveCalibrationEra(data, selectedEraId),
    [data, selectedEraId],
  );

  const displayEmail = (email: string) =>
    maskEmails ? maskQuotaCalibrationEmail(email) : email;

  const formatEraLabel = (era: QuotaCalibrationEra) => {
    if (era.id === 'custom') {
      return t('antigravityTokenUsage.calibration.era.custom', 'Custom window');
    }
    return era.isCurrent
      ? t('antigravityTokenUsage.calibration.era.current', {
          index: era.index,
          defaultValue: 'Cycle {{index}} (Current)',
        })
      : t('antigravityTokenUsage.calibration.era.historical', {
          index: era.index,
          defaultValue: 'Cycle {{index}}',
        });
  };

  return (
    <div className="ag-cal-root">
      <div className="ag-token-usage__toolbar ag-cal-toolbar">
        <label className="ag-token-usage__field">
          <span>{t('antigravityTokenUsage.calibration.scope.tierLabel', 'Tier Scope')}</span>
          <SingleSelectDropdown
            variant="compact"
            value={tierFilter}
            options={tierOptions}
            onChange={(val) => {
              setAccountFilter('');
              setSelectedEraId(null);
              setTierFilter(val || 'auto');
            }}
            ariaLabel={t('antigravityTokenUsage.calibration.scope.tierLabel', 'Tier Scope')}
            menuWidth={210}
            menuMaxHeight={240}
          />
        </label>

        <label className="ag-token-usage__field">
          <span>{t('antigravityTokenUsage.calibration.scope.accountLabel', 'Account')}</span>
          <SingleSelectDropdown
            variant="compact"
            value={accountFilter}
            options={accountOptions}
            onChange={(val) => {
              setSelectedEraId(null);
              setAccountFilter(val);
            }}
            ariaLabel={t('antigravityTokenUsage.calibration.scope.accountLabel', 'Account')}
            menuWidth={260}
            menuMaxHeight={280}
          />
        </label>

        <label className="ag-token-usage__field">
          <span>{t('antigravityTokenUsage.calibration.filters.sinceLabel', 'Custom Start')}</span>
          <input
            type="datetime-local"
            className="ag-cal-datetime-input"
            value={sinceInput}
            onChange={(e) => {
              setSelectedEraId(e.target.value ? 'custom' : null);
              setSinceInput(e.target.value);
            }}
            aria-label={t('antigravityTokenUsage.calibration.filters.sinceLabel', 'Custom Start')}
          />
        </label>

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
            onClick={() => void loadCalibration(requestPayload)}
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

      {data && data.hasQuotaHistory && activeEra ? (
        <>
          <div className="ag-cal-notices">
            <div className="usage-editorial-notice">
              <span className="usage-editorial-notice__text">
                <ShieldCheck size={14} />
                <span>
                  {data.attributionMode === 'attributed'
                    ? t(
                        'antigravityTokenUsage.calibration.attribution.attributed',
                        'Token spend is attributed per account using desktop session ownership spans.',
                      )
                    : t(
                        'antigravityTokenUsage.calibration.attribution.localPool',
                        'Local token logs are pooled across Antigravity sessions on this device; filter to the tier actively consuming quota for highest accuracy.',
                      )}
                </span>
              </span>
              <span className="ag-cal-scope-chip">
                {t('antigravityTokenUsage.calibration.scope.resolved', {
                  tier: formatTierBadgeLabel(data.resolvedTier),
                  defaultValue: 'Scope: {{tier}}',
                })}
              </span>
            </div>

            {activeEra.confidence === 'low' ? (
              <div className="usage-editorial-notice is-warning">
                <span className="usage-editorial-notice__text">
                  <AlertTriangle size={14} />
                  <span>
                    {t('antigravityTokenUsage.calibration.confidence.lowHint', {
                      weeklyDrop: activeEra.weeklyDrop,
                      h5Drop: activeEra.h5Drop,
                      defaultValue:
                        'Sample drop in this window is small ({{weeklyDrop}}% weekly / {{h5Drop}}% 5h). Integer percentage rounding can amplify variance until ≥15% weekly quota is consumed.',
                    })}
                  </span>
                </span>
              </div>
            ) : null}
          </div>

          {data.eras.length > 0 ? (
            <div className="ag-cal-era-bar">
              <div className="usage-editorial-segmented" role="tablist">
                {data.eras.map((era) => (
                  <button
                    key={era.id}
                    type="button"
                    role="tab"
                    aria-selected={activeEra.id === era.id}
                    className={`usage-editorial-segmented__btn ${
                      activeEra.id === era.id ? 'is-active' : ''
                    }`}
                    onClick={() => setSelectedEraId(era.id)}
                  >
                    {formatEraLabel(era)}
                  </button>
                ))}
                {data.customWindow ? (
                  <button
                    type="button"
                    role="tab"
                    aria-selected={activeEra.id === 'custom'}
                    className={`usage-editorial-segmented__btn ${
                      activeEra.id === 'custom' ? 'is-active' : ''
                    }`}
                    onClick={() => setSelectedEraId('custom')}
                  >
                    {t('antigravityTokenUsage.calibration.era.custom', 'Custom window')}
                  </button>
                ) : null}
              </div>
              <span className="ag-cal-era-window">
                <Calendar size={13} />
                {formatCalibrationTimestamp(activeEra.startMs, lang)} →{' '}
                {activeEra.isCurrent
                  ? t('antigravityTokenUsage.calibration.era.now', 'Now')
                  : formatCalibrationTimestamp(activeEra.endMs, lang)}
              </span>
            </div>
          ) : null}

          <div className="ag-token-usage__cards ag-cal-kpis">
            <article className="ag-cal-kpi">
              <div className="ag-token-usage__card-head">
                <Gauge size={15} />
                <span>
                  {t(
                    'antigravityTokenUsage.calibration.kpi.weeklyPool',
                    'Est. 100% Weekly Pool / Account',
                  )}
                </span>
              </div>
              <strong className="ag-cal-kpi__value">
                {formatCalibrationUsd(activeEra.bestWeeklyUsd)}
              </strong>
              <span className="ag-token-usage__card-foot ag-cal-kpi__foot">
                <ConfidenceBadge confidence={activeEra.confidence} />
                {activeEra.estWeeklyUsd == null && activeEra.projWeeklyFrom5hUsd != null ? (
                  <span>
                    {t('antigravityTokenUsage.calibration.kpi.projectedFrom5h', {
                      usd: formatCalibrationUsd(activeEra.projWeeklyFrom5hUsd),
                      defaultValue: '5h×4 ref: {{usd}}',
                    })}
                  </span>
                ) : null}
              </span>
            </article>

            <article className="ag-cal-kpi">
              <div className="ag-token-usage__card-head">
                <Sparkles size={15} />
                <span>
                  {t(
                    'antigravityTokenUsage.calibration.kpi.h5Pool',
                    'Est. 100% 5h Pool / Account',
                  )}
                </span>
              </div>
              <strong className="ag-cal-kpi__value">
                {formatCalibrationUsd(activeEra.best5hUsd)}
              </strong>
              <span className="ag-token-usage__card-foot">
                {activeEra.ratio5hToWeekly != null
                  ? t('antigravityTokenUsage.calibration.kpi.ratio5hWeekly', {
                      ratio: activeEra.ratio5hToWeekly.toFixed(2),
                      defaultValue: '5h / Weekly drop ratio: {{ratio}}×',
                    })
                  : t(
                      'antigravityTokenUsage.calibration.kpi.no5hRatio',
                      '5h drop sample unavailable',
                    )}
              </span>
            </article>

            <article className="ag-cal-kpi">
              <div className="ag-token-usage__card-head">
                <Cpu size={15} />
                <span>
                  {t(
                    'antigravityTokenUsage.calibration.kpi.windowSpend',
                    'Window Spend & Quota Drop',
                  )}
                </span>
              </div>
              <strong className="ag-cal-kpi__value">
                {formatCalibrationUsd(activeEra.geminiCostUsd)}
              </strong>
              <span className="ag-token-usage__card-foot">
                {t('antigravityTokenUsage.calibration.kpi.dropSummary', {
                  weekly: activeEra.weeklyDrop,
                  h5: activeEra.h5Drop,
                  turns: formatSessionUsageCount(activeEra.geminiTurns),
                  defaultValue: '-{{weekly}}% weekly · -{{h5}}% 5h · {{turns}} turns',
                })}
              </span>
            </article>

            <article className="ag-cal-kpi">
              <div className="ag-token-usage__card-head">
                <ShieldCheck size={15} />
                <span>
                  {t(
                    'antigravityTokenUsage.calibration.kpi.cacheMix',
                    'Prompt Cache Hit & Mix',
                  )}
                </span>
              </div>
              <strong className="ag-cal-kpi__value">
                {`${activeEra.cacheHitPct.toFixed(1)}%`}
              </strong>
              <span className="ag-token-usage__card-foot">
                {activeEra.mixIsObserved
                  ? t('antigravityTokenUsage.calibration.kpi.mixObserved', {
                      tokens: formatSessionUsageTokensShort(activeEra.totalTokens, lang, 1),
                      defaultValue: 'Observed mix ({{tokens}})',
                    })
                  : t(
                      'antigravityTokenUsage.calibration.kpi.mixFallback',
                      'Reference mix (90% cache / 9% in / 1% out)',
                    )}
              </span>
            </article>
          </div>

          <section className="usage-editorial-section">
            <div className="usage-editorial-section__head">
              <h4 className="usage-editorial-section__title">
                {t(
                  'antigravityTokenUsage.calibration.sections.modelCapacity',
                  'Equivalent Model Token Capacity',
                )}
              </h4>
              <span className="usage-editorial-section__aside">
                {t(
                  'antigravityTokenUsage.calibration.sections.modelCapacityHint',
                  'Time-aware official rates weighted by active cache structure',
                )}
              </span>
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
                        'Est. Remaining (Scope)',
                      )}
                    </th>
                  </tr>
                </thead>
                <tbody>
                  {activeEra.modelCapacities.map((cap) => (
                    <tr key={cap.modelId}>
                      <td className="is-left is-primary">{cap.displayName}</td>
                      <td>{formatCalibrationUsd(cap.blendedUsdPerMillion, 4)}</td>
                      <td>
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

          {data.eras.length > 1 ? (
            <section className="usage-editorial-section">
              <div className="usage-editorial-section__head">
                <h4 className="usage-editorial-section__title">
                  {t(
                    'antigravityTokenUsage.calibration.sections.cycleHistory',
                    'Reset Cycle Calibration History',
                  )}
                </h4>
                <span className="usage-editorial-section__aside">
                  {t('antigravityTokenUsage.calibration.sections.cycleCount', {
                    count: data.eras.length,
                    defaultValue: '{{count}} detected cycles',
                  })}
                </span>
              </div>
              <div className="usage-editorial-table-wrap">
                <table className="usage-editorial-table">
                  <thead>
                    <tr>
                      <th className="is-left">
                        {t('antigravityTokenUsage.calibration.columns.cycle', 'Cycle')}
                      </th>
                      <th className="is-left">
                        {t('antigravityTokenUsage.calibration.columns.window', 'Time Window')}
                      </th>
                      <th>
                        {t('antigravityTokenUsage.calibration.columns.drops', 'Weekly / 5h Drop')}
                      </th>
                      <th>
                        {t('antigravityTokenUsage.calibration.columns.geminiSpend', 'Gemini API Spend')}
                      </th>
                      <th>
                        {t('antigravityTokenUsage.calibration.columns.weeklyUsd', '100% Weekly USD')}
                      </th>
                      <th>
                        {t('antigravityTokenUsage.calibration.columns.h5Usd', '100% 5h USD')}
                      </th>
                      <th>
                        {t('antigravityTokenUsage.calibration.columns.confidence', 'Confidence')}
                      </th>
                    </tr>
                  </thead>
                  <tbody>
                    {data.eras.map((era) => (
                      <tr
                        key={era.id}
                        className={activeEra.id === era.id ? 'ag-cal-row-active' : undefined}
                        onClick={() => setSelectedEraId(era.id)}
                        style={{ cursor: 'pointer' }}
                      >
                        <td className="is-left is-primary">{formatEraLabel(era)}</td>
                        <td className="is-left">
                          {formatCalibrationTimestamp(era.startMs, lang)} →{' '}
                          {era.isCurrent
                            ? t('antigravityTokenUsage.calibration.era.now', 'Now')
                            : formatCalibrationTimestamp(era.endMs, lang)}
                        </td>
                        <td>{`-${era.weeklyDrop}% / -${era.h5Drop}%`}</td>
                        <td>{formatCalibrationUsd(era.geminiCostUsd)}</td>
                        <td className="is-primary">{formatCalibrationUsd(era.bestWeeklyUsd)}</td>
                        <td>{formatCalibrationUsd(era.best5hUsd)}</td>
                        <td>
                          <ConfidenceBadge confidence={era.confidence} />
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
                  'antigravityTokenUsage.calibration.sections.accounts',
                  'Accounts & Quota Observations',
                )}
              </h4>
              <span className="usage-editorial-section__aside">
                {t('antigravityTokenUsage.calibration.sections.accountCount', {
                  count: data.accounts.filter((a) => a.inScope).length,
                  total: data.accounts.length,
                  defaultValue: '{{count}} in scope / {{total}} total',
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
                      {t('antigravityTokenUsage.calibration.columns.resetAt', 'Weekly Reset')}
                    </th>
                    <th>
                      {t('antigravityTokenUsage.calibration.columns.windowDrop', 'Window Drop')}
                    </th>
                  </tr>
                </thead>
                <tbody>
                  {data.accounts.map((acc) => {
                    const dropRow = activeEra.perAccount.find(
                      (p) => p.accountId === acc.accountId,
                    );
                    const tierBadge = getAntigravityTierBadge({
                      subscription_tier: acc.subscriptionTier ?? undefined,
                    });
                    const emailText = displayEmail(acc.email);
                    return (
                      <tr
                        key={acc.accountId}
                        className={acc.inScope ? undefined : 'ag-cal-row-muted'}
                      >
                        <td className="is-left is-primary" title={emailText}>
                          {emailText}
                        </td>
                        <td className="is-left">
                          <span
                            className={`tier-badge ${tierBadge.className}`}
                            title={tierBadge.rawTier || tierBadge.label}
                          >
                            {tierBadge.label}
                          </span>
                        </td>
                        <td>
                          {acc.h5Remaining != null ? `${acc.h5Remaining}%` : '—'}
                        </td>
                        <td className="is-primary">
                          {acc.weeklyRemaining != null ? `${acc.weeklyRemaining}%` : '—'}
                        </td>
                        <td>
                          {formatCalibrationTimestamp(acc.weeklyResetAt, lang)}
                        </td>
                        <td>
                          {dropRow
                            ? `-${dropRow.weeklyDrop}% / -${dropRow.h5Drop}%`
                            : '—'}
                        </td>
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
