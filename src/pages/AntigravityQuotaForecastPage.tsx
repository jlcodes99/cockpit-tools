import { useEffect, useState } from 'react';
import { AlertCircle, RefreshCw } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { OverviewTabsHeader } from '../components/OverviewTabsHeader';
import { AntigravityQuotaForecast } from '../components/antigravity/AntigravityQuotaForecast';
import { analyzeAntigravityQuotaCapacity } from '../services/antigravityTokenUsageService';
import { useAccountStore } from '../stores/useAccountStore';
import type { QuotaCalibrationResponse } from '../types/antigravityTokenUsage';
import type { Page } from '../types/navigation';
import {
  buildAntigravityQuotaForecast, nextForecastMidnight, quotaForecastHistoryRange,
} from '../utils/antigravityQuotaForecast';

type History = ReturnType<typeof quotaForecastHistoryRange>;
let pending: { untilMs: number; request: Promise<QuotaCalibrationResponse> } | undefined;

// Switching tabs can remount the page while the same local analysis is still running.
function readForecastHistory({ sinceMs, untilMs }: History) {
  if (pending?.untilMs === untilMs) return pending.request;
  const request = Promise.all([
    analyzeAntigravityQuotaCapacity({ tier: 'pro', sinceMs, untilMs }),
    useAccountStore.getState().fetchAccounts({ background: true, throwOnError: true }),
  ]).then(([data]) => {
    // A shared read started elsewhere can publish an error without rejecting.
    const { error } = useAccountStore.getState();
    if (error) throw new Error(error);
    return data;
  }).finally(() => {
    if (pending?.request === request) pending = undefined;
  });
  pending = { untilMs, request };
  return request;
}

export default function AntigravityQuotaForecastPage({ onNavigate }: { onNavigate: (page: Page) => void }) {
  const { t } = useTranslation();
  const accounts = useAccountStore(state => state.accounts);
  const [, setObservedTime] = useState(Date.now);
  const [reload, setReload] = useState(0);
  const [result, setResult] = useState<{
    untilMs: number;
    reload: number;
    data?: QuotaCalibrationResponse;
    failed?: boolean;
  }>();
  const now = Date.now();
  const { sinceMs, untilMs } = quotaForecastHistoryRange(now);
  const current = result?.untilMs === untilMs ? result : undefined;
  const loading = current?.reload !== reload;
  const failed = !loading && current?.failed;
  const forecast = current?.data ? buildAntigravityQuotaForecast(current.data, accounts, now) : null;
  const nextRefreshAt = Math.min(
    forecast?.nextRefreshAt ?? nextForecastMidnight(now),
    forecast?.days[0]?.resets[0]?.at ?? Infinity,
  );

  useEffect(() => {
    const refreshWhenVisible = () => {
      if (document.visibilityState === 'visible') setObservedTime(Date.now());
    };
    const timer = window.setTimeout(() => setObservedTime(Date.now()), Math.max(1, nextRefreshAt - Date.now()));
    document.addEventListener('visibilitychange', refreshWhenVisible);
    window.addEventListener('focus', refreshWhenVisible);
    return () => {
      window.clearTimeout(timer);
      document.removeEventListener('visibilitychange', refreshWhenVisible);
      window.removeEventListener('focus', refreshWhenVisible);
    };
  }, [nextRefreshAt]);

  useEffect(() => {
    let active = true;
    const fail = () => {
      if (active) setResult(previous => ({
        untilMs, reload, failed: true, data: previous?.untilMs === untilMs ? previous.data : undefined,
      }));
    };
    // Keep the native read single-flight even when the view stops waiting for it.
    const timer = window.setTimeout(fail, 15_000);
    void readForecastHistory({ sinceMs, untilMs }).then(data => {
      if (active) setResult({ untilMs, reload, data });
    }, fail).finally(() => window.clearTimeout(timer));
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [sinceMs, untilMs, reload]);

  return (
    <main className="main-content accounts-page">
      <OverviewTabsHeader active="antigravity-forecast" onNavigate={onNavigate}
        onOpenManual={() => onNavigate('manual')} subtitle={t('antigravityTokenUsage.forecast.basis')} />
      <section className="ag-quota-forecast" aria-label={t('antigravityTokenUsage.forecast.tab')} aria-busy={loading}>
        <header className="ag-quota-forecast__header">
          <div>
            <h2>{t('antigravityTokenUsage.forecast.title')}</h2>
            <p>{t('antigravityTokenUsage.forecast.basis')}</p>
          </div>
          <button className="btn btn-secondary btn-sm" type="button" onClick={() => setReload(n => n + 1)} disabled={loading}>
            <RefreshCw size={15} aria-hidden className={loading ? 'spin' : undefined} />
            {t(failed ? 'common.retry' : 'common.refresh')}
          </button>
        </header>
        {failed && <p className="ag-quota-forecast__error" role="alert">
          <AlertCircle size={16} aria-hidden />{t('antigravityTokenUsage.forecast.failed')}
        </p>}
        {loading && !forecast && <p role="status">{t('common.loading')}</p>}
        {forecast && <AntigravityQuotaForecast forecast={forecast} accounts={accounts} />}
      </section>
    </main>
  );
}
