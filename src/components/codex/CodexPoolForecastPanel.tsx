import { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { useTranslation } from 'react-i18next';
import { formatCodexResetTime, type CodexAccount } from '../../types/codex';
import { CodexAccountPlanBadge } from './CodexAccountPlanBadge';
import type { QuotaHistory } from './codexQuotaHistoryChart';
import { DAY, PERIOD, poolSeries, poolWindows, poolTimeline } from './codexPoolForecast';

export function CodexPoolForecast({accounts, resolveDisplayName}: {
  accounts: CodexAccount[];
  resolveDisplayName: (a: CodexAccount) => string;
}) {
  const { t } = useTranslation();
  const [weekly, setWeekly] = useState(true);
  const [weeks, setWeeks] = useState(2);
  const horizon = weekly ? weeks * 7 * DAY : DAY / 4;
  const [now, setNow] = useState(Date.now);
  const [result, setResult] = useState<{key: string; values?: (number | null)[]}>();
  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 60_000);
    return () => window.clearInterval(timer);
  }, []);
  const rows = poolWindows(accounts, now).filter(row => row.weekly === weekly)
    .sort((a,b) => (a.reset ?? Infinity) - (b.reset ?? Infinity));
  const total = rows.reduce((sum, row) => sum + row.remaining, 0);
  const floor = rows.every(r => r.floor != null && !r.expiresFirst)
    ? rows.reduce((sum,r) => sum + (r.floor ?? 0), 0) : null;
  const to = Math.floor(now / PERIOD) * PERIOD;
  const ids = JSON.stringify(rows.map(r => r.account.id).sort());
  const key = JSON.stringify([ids, weekly, to]);
  useEffect(() => {
    let stopped = false;
    async function load() {
      const histories = [];
      for (const accountId of JSON.parse(ids) as string[]) {
        if (stopped) return;
        const data = await invoke<QuotaHistory>('get_codex_quota_history', {
          accountId, from: to - DAY, to, intervalMinutes: 15,
        });
        histories.push(data.points);
      }
      if (!stopped) setResult({key, values: poolSeries(histories, weekly, to - DAY)});
    }
    void load().catch(() => { if (!stopped) setResult({key}); });
    return () => { stopped = true; };
  }, [ids, key, to, weekly]);
  const max = rows.length * 100;
  const pct = (n: number) => n.toLocaleString(undefined, {maximumFractionDigits: 1}) + '%';
  const values = result?.key === key ? result.values : undefined;
  return <div className="codex-pool-forecast">
    <div className="codex-quota-history__periods">
      {[true,false].map(w => <button key={String(w)} type="button" className="codex-quota-history__control"
        aria-pressed={weekly === w} onClick={() => setWeekly(w)}>
        {t(w ? 'codex.thresholds.weekly' : 'codex.thresholds.shortCycle')}
      </button>)}
    </div>
    {!rows.length ? t('codex.quotaHistory.empty') : <>
      <strong>{pct(total)} / {pct(max)}</strong>
      {floor != null && <span>{t('codex.quotaHistory.reserve')} {pct(floor)}</span>}
      <div className="codex-pool-forecast__plot">
        {result?.key !== key ? t('common.loading') : !values ? t('codex.quotaHistory.readFailed')
          : !values.some(v => v != null) ? t('codex.quotaHistory.empty')
          : values.map((v,i) => {
            const time = new Date(to - DAY + i * PERIOD).toLocaleString();
            const hint = time + ' · ' + (v == null ? '—' : pct(v));
            return <span key={i} title={hint} aria-label={hint} style={{height:v == null ? 0 : Math.max(1,v/max*100)+'%'}} />;
          })}
      </div>
      <small>{t('codex.quotaHistory.poolHint')}</small>
      <div className="codex-pool-forecast__range">
        <small>{t('codex.quotaHistory.projection')}</small>
        {weekly && [1, 2, 4, 8].map(n => <button key={n} type="button"
          className="codex-quota-history__control" aria-pressed={weeks === n} onClick={() => setWeeks(n)}>
          {new Intl.NumberFormat(undefined, {style:'unit',unit:'week',unitDisplay:'short'}).format(n)}
        </button>)}
      </div>
      <div className="codex-pool-forecast__range">
        <small>{new Date(now).toLocaleString()}</small>
        <small>{new Date(now + horizon).toLocaleString()}</small>
      </div>
      {rows.map(row => {
        const {account, remaining, reset, expiresFirst, blocked} = row;
        const name = resolveDisplayName(account);
        const next = expiresFirst ? t('codex.quotaHistory.expiresFirst') :
          reset && !blocked ? formatCodexResetTime(reset/1000,t,now) + ' · +' + pct(100-remaining) : '—';
        return <div key={account.id} className="codex-pool-forecast__item">
          <span title={name}>{name}</span><CodexAccountPlanBadge account={account}/>
          <strong>{pct(remaining)}</strong><span className="codex-pool-forecast__next" title={next}>{next}</span>
          <div className="codex-pool-forecast__track">
            {poolTimeline(row,now,horizon).map(({start,stop,value}) => (
              <span key={start} data-end={stop === row.until} data-future={start > now}
                title={new Date(start).toLocaleString() + ' – ' + new Date(stop).toLocaleString() + ' · ' + pct(value)}
                style={{width:(stop-start)/horizon*100+'%',height:Math.max(1,value)+'%'}} />
            ))}
          </div>
        </div>;
      })}
    </>}
  </div>;
}
