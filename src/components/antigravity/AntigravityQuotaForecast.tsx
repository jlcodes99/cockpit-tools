import { useEffect, useState } from 'react';
import { CalendarDays } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { analyzeAntigravityQuotaCapacity } from '../../services/antigravityTokenUsageService';
import type { Account } from '../../types/account';
import type { QuotaCalibrationResponse } from '../../types/antigravityTokenUsage';
import { getAntigravityTierBadge } from '../../utils/account';
import {
  buildAntigravityQuotaForecast, nextForecastMidnight, quotaForecastHistoryRange,
} from '../../utils/antigravityQuotaForecast';
import './AntigravityQuotaForecast.css';

interface Props {
  accounts: readonly Account[];
  maskAccountText: (value: string) => string;
}

export function AntigravityQuotaForecast(props: Props) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  return (
    <details className="ag-quota-forecast" onToggle={(event) => setOpen(event.currentTarget.open)}>
      <summary>
        <CalendarDays size={16} aria-hidden="true" />
        {t('antigravityTokenUsage.forecast.title')}
      </summary>
      {open && <ForecastBody {...props} />}
    </details>
  );
}

function ForecastBody({ accounts, maskAccountText }: Props) {
  const { t, i18n } = useTranslation();
  const lang = i18n.resolvedLanguage || i18n.language;
  const [, setObservedTime] = useState(Date.now);
  const [reload, setReload] = useState(0);
  const [selectedStart, setSelectedStart] = useState<number>();
  const [result, setResult] = useState<{ requestKey: string; data?: QuotaCalibrationResponse }>();
  const now = Date.now();
  const { sinceMs, untilMs } = quotaForecastHistoryRange(now);
  const requestKey = `${sinceMs}:${untilMs}:${reload}`;
  const current = result?.requestKey === requestKey ? result : undefined;
  const forecast = current?.data ? buildAntigravityQuotaForecast(current.data, accounts, now) : null;
  const nextRefreshAt = forecast?.nextRefreshAt ?? nextForecastMidnight(now);

  useEffect(() => {
    const refreshWhenVisible = () => {
      if (document.visibilityState === 'visible') setObservedTime(Date.now());
    };
    const timer = window.setTimeout(
      () => setObservedTime(Date.now()),
      Math.max(1, nextRefreshAt - Date.now()),
    );
    document.addEventListener('visibilitychange', refreshWhenVisible);
    window.addEventListener('focus', refreshWhenVisible);
    return () => {
      window.clearTimeout(timer);
      document.removeEventListener('visibilitychange', refreshWhenVisible);
      window.removeEventListener('focus', refreshWhenVisible);
    };
  }, [nextRefreshAt, now]);

  useEffect(() => {
    let active = true;
    void analyzeAntigravityQuotaCapacity({ tier: 'pro', sinceMs, untilMs }).then((data) => {
      if (active) setResult({ requestKey, data });
    }, () => {
      if (active) setResult({ requestKey });
    });
    return () => { active = false; };
  }, [requestKey, sinceMs, untilMs]);

  const date = new Intl.DateTimeFormat(lang, { weekday: 'short', month: 'short', day: 'numeric' });
  const time = new Intl.DateTimeFormat(lang, { hour: 'numeric', minute: '2-digit' });
  const compact = new Intl.NumberFormat(lang, { notation: 'compact', maximumFractionDigits: 1 });
  const tokens = (value: number | null) => value === null ? '—' : compact.format(Math.round(value));
  const statusText = {
    covered: t('antigravityTokenUsage.forecast.statusCovered'),
    gap: t('antigravityTokenUsage.forecast.statusGap'),
    unknown: t('antigravityTokenUsage.forecast.statusUnknown'),
  };
  const day = forecast?.days.find(({ from }) => from === selectedStart) ?? forecast?.days[0];
  const today = day === forecast?.days[0];
  const accountById = new Map(accounts.map((account) => [account.id, account]));
  const demandLabel = t('antigravityTokenUsage.forecast.demand');
  const coveredLabel = t('antigravityTokenUsage.forecast.covered');
  const resetLabel = t('antigravityTokenUsage.forecast.resets');
  const accountName = (id: string) => maskAccountText(accountById.get(id)?.email ?? id);
  const renderAccount = (id: string) => {
    const account = accountById.get(id);
    const name = accountName(id);
    const badge = getAntigravityTierBadge(account?.quota);
    return (
      <span className="ag-quota-forecast__account">
        <span className="ag-quota-forecast__account-name" title={name}>{name}</span>
        <span className={`tier-badge ${badge.className}`}>{badge.label}</span>
      </span>
    );
  };
  const amount = (expected: number | null, covered: number | null) =>
    expected === null && covered === null ? '—' : `${tokens(covered)} / ${tokens(expected)}`;

  return (
    <div className="ag-quota-forecast__body">
      <div className="ag-quota-forecast__toolbar">
        <p>{t('antigravityTokenUsage.forecast.basis')}</p>
        <button type="button" className="header-action-btn" disabled={!current}
          aria-label={`${t('common.refresh')} · ${t('antigravityTokenUsage.forecast.title')}`}
          onClick={() => setReload((previous) => previous + 1)}>{t('common.refresh')}</button>
      </div>
      {!current && <p role="status">{t('common.loading')}</p>}
      {current && !current.data && <p role="alert">{t('antigravityTokenUsage.forecast.failed')}</p>}
      {forecast && day && <>
        <p>{t('antigravityTokenUsage.forecast.assumptions')}</p>
        {forecast.dailyDemand === null && <p>{t('antigravityTokenUsage.forecast.needHistory')}</p>}
        {forecast.confirmedAccounts === 0
          ? <p>{t('antigravityTokenUsage.forecast.needQuota')}</p>
          : forecast.unconfirmedAccounts && <p>{t('antigravityTokenUsage.forecast.missingAccounts')}</p>}
        <p className="ag-quota-forecast__legend">{coveredLabel} / {demandLabel}</p>
        <div className="ag-quota-forecast__days">
          {forecast.days.map((entry) => {
            const label = date.format(entry.from);
            const accessibleLabel = [label, statusText[entry.status]];
            if (entry.expected !== null) accessibleLabel.push(`${demandLabel} ${tokens(entry.expected)}`);
            if (entry.covered !== null) accessibleLabel.push(`${coveredLabel} ${tokens(entry.covered)}`);
            if (entry.resets.length) accessibleLabel.push(resetLabel);
            return (
              <button key={entry.from} type="button" aria-pressed={entry.from === day.from}
                aria-current={entry === forecast.days[0] ? 'date' : undefined} data-status={entry.status}
                aria-label={accessibleLabel.join(', ')}
                onClick={() => setSelectedStart(entry.from)}>
                <strong>{label}</strong>
                <span>{amount(entry.expected, entry.covered)}</span>
                {entry.resets.length > 0 && <span className="ag-quota-forecast__reset-dot" title={resetLabel} aria-hidden="true" />}
              </button>
            );
          })}
        </div>
        <section className="ag-quota-forecast__day" aria-label={date.format(day.from)}>
          <div className="ag-quota-forecast__day-heading">
            <h3>{date.format(day.from)}</h3>
            <span data-status={day.status}>{statusText[day.status]}</span>
          </div>
          <dl className="ag-quota-forecast__totals">
            <div><dt>{demandLabel}</dt><dd>{tokens(day.expected)}</dd></div>
            <div><dt>{coveredLabel}</dt><dd>{tokens(day.covered)}</dd></div>
          </dl>
          {today && day.slots.length > 0 && <>
            <h4>{t('antigravityTokenUsage.forecast.todaySlots')}</h4>
            <ul className="ag-quota-forecast__slots">
              {day.slots.map((slot) => (
                <li key={slot.from} data-status={slot.status}>
                  <span>{time.format(slot.from)} – {time.format(slot.to)}</span>
                  <span>{amount(slot.expected, slot.covered)}</span>
                  <span>{statusText[slot.status]}</span>
                </li>
              ))}
            </ul>
          </>}
          {day.resets.length > 0 && <>
            <h4>{resetLabel}</h4>
            <ul>
              {day.resets.map((reset) => (
                <li key={`${reset.accountId}:${reset.kind}`}>
                  {renderAccount(reset.accountId)}
                  <span>{reset.kind === 'weekly'
                    ? t('antigravityTokenUsage.calibration.columns.resetAt')
                    : t('antigravityTokenUsage.forecast.shortReset')}</span>
                  <time dateTime={new Date(reset.at).toISOString()}>{time.format(reset.at)}</time>
                </li>
              ))}
            </ul>
          </>}
          {day.contributions.size > 0 && <>
            <h4>{t('antigravityTokenUsage.forecast.splits')}</h4>
            <ul>
              {[...day.contributions].map(([id, value]) => (
                <li key={id}>{renderAccount(id)}<span>{tokens(value)}</span></li>
              ))}
            </ul>
          </>}
        </section>
      </>}
    </div>
  );
}
