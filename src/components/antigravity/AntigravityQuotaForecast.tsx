import { useId, useState, type KeyboardEvent } from 'react';
import { CalendarClock, CheckCircle2, ChevronDown, CircleAlert, CircleHelp, Info } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useDurableUiSetting } from '../../hooks/useDurableUiSetting';
import { getPlatformPlanBadge, platformPlanBadgeClasses } from '../../presentation/platformPlanBadge';
import type { Account } from '../../types/account';
import type { buildAntigravityQuotaForecast, ForecastDay } from '../../utils/antigravityQuotaForecast';
import { formatSessionUsageTokensShort } from '../../utils/codexSessionUsageFormat';
import { maskSensitiveValue } from '../../utils/privacy';
import './AntigravityQuotaForecast.css';

type Forecast = ReturnType<typeof buildAntigravityQuotaForecast>;
type Period = ForecastDay['slots'][number];
type Status = ForecastDay['status'];
const statusIcons = { covered: CheckCircle2, gap: CircleAlert, unknown: CircleHelp };

// A zero here can mean that no further resets are known, not that quota is exhausted.
function showCoverage(period: Period) {
  return period.status === 'gap' || (period.status === 'unknown' && (period.covered ?? 0) > 0);
}

export function AntigravityQuotaForecast({ accounts, forecast }: {
  accounts: readonly Account[];
  forecast: Forecast;
}) {
  const { t, i18n } = useTranslation();
  const privateMode = useDurableUiSetting('agtools.privacy_mode_enabled') === '1';
  const [selectedStart, setSelectedStart] = useState<number>();
  const [showMethod, setShowMethod] = useState(false);
  const detailId = useId();
  const methodId = useId();
  const lang = i18n.resolvedLanguage || i18n.language;
  const date = new Intl.DateTimeFormat(lang, { weekday: 'short', month: 'short', day: 'numeric' });
  const shortDate = new Intl.DateTimeFormat(lang, { month: 'numeric', day: 'numeric' });
  const time = new Intl.DateTimeFormat(lang, { hour: '2-digit', minute: '2-digit' });
  const tokens = (value: number) => formatSessionUsageTokensShort(Math.round(value), lang);
  const count = (value: number) => Math.round(value).toLocaleString(lang);
  const { days, confirmedAccounts, dailyDemand } = forecast;
  const today = days[0];
  const day = days.find(entry => entry.from === selectedStart) ?? today;
  const statusText = {
    covered: t('antigravityTokenUsage.forecast.statusCovered'),
    gap: t('antigravityTokenUsage.forecast.statusGap'),
    unknown: t('antigravityTokenUsage.forecast.statusUnknown'),
  };
  const demandLabel = t('antigravityTokenUsage.forecast.demand');
  const coverageLabel = (period: Period) => period.status === 'unknown'
    ? t('antigravityTokenUsage.forecast.knownCoverage')
    : t('antigravityTokenUsage.forecast.covered');
  const resetLabel = t('antigravityTokenUsage.forecast.resets');
  const accountById = new Map(accounts.map(account => [account.id, account]));
  const accountLabel = (id: string) => {
    const account = accountById.get(id)!;
    const name = maskSensitiveValue(account.email || account.id, privateMode);
    const badge = getPlatformPlanBadge('antigravity', account, t);
    return (
      <span className="ag-quota-forecast__account">
        <bdi className="workspace-truncate" title={name}>{name}</bdi>
        <span className={platformPlanBadgeClasses('antigravity', badge.className)} title={badge.title}>{badge.label}</span>
      </span>
    );
  };
  const renderStatus = (status: Status) => {
    const Icon = statusIcons[status];
    return <span className="ag-quota-forecast__status" data-status={status}>
      <Icon size={15} aria-hidden />{statusText[status]}
    </span>;
  };
  const resetSchedule = (entries: ForecastDay[], showDates: boolean) => (
    <section className="ag-quota-forecast__schedule">
      <h4><CalendarClock size={16} aria-hidden />{resetLabel}</h4>
      {entries.map(entry => (
        <div key={entry.from}>
          {showDates && <h5>{date.format(entry.from)}</h5>}
          <ul>
            {entry.resets.map(reset => (
              <li key={reset.accountId + ':' + reset.kind}>
                <time dateTime={new Date(reset.at).toISOString()}>{time.format(reset.at)}</time>
                {accountLabel(reset.accountId)}
                <span>{t(reset.kind === 'weekly'
                  ? 'antigravityTokenUsage.forecast.weeklyReset'
                  : 'antigravityTokenUsage.forecast.shortReset')}</span>
              </li>
            ))}
          </ul>
        </div>
      ))}
    </section>
  );

  // Reset times remain useful even when history or current readings cannot establish coverage.
  if (dailyDemand === null || !confirmedAccounts) {
    const scheduled = days.filter(entry => entry.resets.length > 0);
    return (
      <>
        <div className="ag-quota-forecast__notice" role="status">
          <Info size={18} aria-hidden />
          <div>
            <h3>{t('antigravityTokenUsage.forecast.unavailable')}</h3>
            {dailyDemand === null && <p>{t('antigravityTokenUsage.forecast.needHistory')}</p>}
            {!confirmedAccounts && <p>{t('antigravityTokenUsage.forecast.needQuota')}</p>}
          </div>
        </div>
        {dailyDemand !== null && today.expected !== null && (
          <dl className="ag-quota-forecast__totals">
            <div><dt>{t('antigravityTokenUsage.forecast.todayDemand')}</dt>
              <dd title={count(today.expected)}>{tokens(today.expected)}</dd></div>
            <div><dt>{t('antigravityTokenUsage.forecast.dailyDemand')}</dt>
              <dd title={count(dailyDemand)}>{tokens(dailyDemand)}</dd></div>
          </dl>
        )}
        {scheduled.length > 0 && resetSchedule(scheduled, true)}
      </>
    );
  }

  const changeDay = (event: KeyboardEvent<HTMLButtonElement>, index: number) => {
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    const step = i18n.dir(lang) === 'rtl' ? -1 : 1;
    const target = event.key === 'Home' ? 0 : event.key === 'End' ? days.length - 1
      : event.key === 'ArrowRight' ? index + step : event.key === 'ArrowLeft' ? index - step : null;
    if (target === null) return;
    event.preventDefault();
    if (!days[target]) return;
    setSelectedStart(days[target].from);
    event.currentTarget.parentElement?.querySelectorAll('button')[target]?.focus();
  };
  const dayCount = new Intl.NumberFormat(lang, { style: 'unit', unit: 'day', unitDisplay: 'long' });
  const periodLabel = (entry: Period) => [
    statusText[entry.status],
    showCoverage(entry) && coverageLabel(entry) + ' ' + count(entry.covered!),
    entry.expected !== null && demandLabel + ' ' + count(entry.expected),
  ].filter(Boolean).join(' · ');

  return (
    <>
      <div className="ag-quota-forecast__legend">
        {(['covered', 'gap', 'unknown'] as const).map(status => {
          const total = days.filter(entry => entry.status === status).length;
          return total > 0 && (
            <span key={status} data-status={status}>
              <i aria-hidden />{statusText[status]} <strong>{dayCount.format(total)}</strong>
            </span>
          );
        })}
        <button type="button" className="ag-quota-forecast__method" aria-expanded={showMethod}
          aria-controls={methodId} onClick={() => setShowMethod(value => !value)}>
          {t('antigravityTokenUsage.forecast.method')}<ChevronDown size={14} aria-hidden />
        </button>
      </div>
      <p className="ag-quota-forecast__note" id={methodId} hidden={!showMethod}>
        {t('antigravityTokenUsage.forecast.assumptions')}
      </p>
      <div className="ag-quota-forecast__days" role="group" aria-label={t('antigravityTokenUsage.forecast.title')}>
        {days.map((entry, index) => {
          const label = [
            date.format(entry.from), periodLabel(entry), entry.resets.length && resetLabel + ' ' + entry.resets.length,
          ].filter(Boolean).join(' · ');
          return (
            <button key={entry.from} type="button" aria-pressed={entry === day} aria-controls={detailId}
              aria-current={entry === today ? 'date' : undefined} tabIndex={entry === day ? 0 : -1}
              data-status={entry.status} title={label} aria-label={label}
              onKeyDown={event => changeDay(event, index)} onClick={() => setSelectedStart(entry.from)}>
              <span className="ag-quota-forecast__coverage" aria-hidden>
                <span style={{ width: (entry.covered! / entry.expected! * 100) + '%' }} />
              </span>
              <span className="ag-quota-forecast__date">
                <span className="workspace-truncate">{shortDate.format(entry.from)}</span>
                {entry.resets.length > 0 && <CalendarClock size={12} aria-hidden />}
              </span>
            </button>
          );
        })}
      </div>
      {forecast.unconfirmedAccounts && <p className="ag-quota-forecast__note">{t('antigravityTokenUsage.forecast.missingAccounts')}</p>}
      <section id={detailId} className="ag-quota-forecast__detail" aria-label={date.format(day.from)}>
        <div className="ag-quota-forecast__day-heading">
          <h3>{date.format(day.from)}</h3>
          {renderStatus(day.status)}
          <dl className="ag-quota-forecast__totals">
            {showCoverage(day) && (
              <div><dt>{coverageLabel(day)}</dt><dd title={count(day.covered!)}>{tokens(day.covered!)}</dd></div>
            )}
            <div><dt>{demandLabel}</dt><dd title={count(day.expected!)}>{tokens(day.expected!)}</dd></div>
          </dl>
        </div>
        <div className="ag-quota-forecast__columns">
          {day === today && (
            <section className="ag-quota-forecast__slots">
              <h4>{t('antigravityTokenUsage.forecast.todaySlots')}<small>{demandLabel}</small></h4>
              <ul>
                {day.slots.map(slot => {
                  const Icon = statusIcons[slot.status];
                  return (
                    <li key={slot.from} data-status={slot.status} title={periodLabel(slot)}>
                      <bdi>{time.format(slot.from)} – {time.format(slot.to)}</bdi>
                      {slot.status !== 'covered' && (
                        <span className="ag-quota-forecast__exception">
                          <Icon size={14} role="img" aria-label={statusText[slot.status]} />
                          {showCoverage(slot) ? coverageLabel(slot) + ' ' + tokens(slot.covered!) : statusText[slot.status]}
                        </span>
                      )}
                      <strong>{tokens(slot.expected!)}</strong>
                    </li>
                  );
                })}
              </ul>
            </section>
          )}
          {(day.resets.length > 0 || day.contributions.size > 0) && (
            <div className="ag-quota-forecast__accounts">
              {day.resets.length > 0 && resetSchedule([day], false)}
              {day.contributions.size > 0 && (
                <section>
                  <h4>{t('antigravityTokenUsage.forecast.splits')}</h4>
                  <ul>
                    {[...day.contributions].map(([id, value]) => (
                      <li key={id}>{accountLabel(id)}<strong title={count(value)}>{tokens(value)}</strong></li>
                    ))}
                  </ul>
                </section>
              )}
            </div>
          )}
        </div>
      </section>
    </>
  );
}
