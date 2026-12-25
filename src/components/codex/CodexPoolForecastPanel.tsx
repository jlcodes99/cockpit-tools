import { useEffect, useMemo, useRef, useState, type PointerEvent, type ReactNode } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { useTranslation } from 'react-i18next';
import { formatCodexResetTime, type CodexAccount } from '../../types/codex';
import { CodexAccountPlanBadge } from './CodexAccountPlanBadge';
import { subscribeTauriEvent } from '../../utils/tauriEventListener';
import type { QuotaHistory } from './codexQuotaHistoryChart';
import {
  DAY, PERIOD, poolSeries, poolWindows, poolTimeline, poolSteps, poolReserveSeries, poolTotals, poolViewport,
} from './codexPoolForecast';

function usePoolFormats() {
  const { i18n } = useTranslation();
  const language = i18n.resolvedLanguage || i18n.language;
  return useMemo(() => {
    const percentage = new Intl.NumberFormat(language, { style: 'percent', maximumFractionDigits: 1 });
    const date = new Intl.DateTimeFormat(language, {
      year: 'numeric', month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit',
    });
    const weeks = new Intl.NumberFormat(language, { style: 'unit', unit: 'week', unitDisplay: 'short' });
    return { pct: (value: number) => percentage.format(value / 100), time: date.format, week: weeks.format };
  }, [language]);
}
type Row = ReturnType<typeof poolWindows>[number];

function PoolMeter({ label, rows }: { label: string; rows: Row[] }) {
  const { pct } = usePoolFormats();
  const { total, maximum } = poolTotals(rows);
  if (!maximum) return null;
  return <div className="codex-pool-forecast__meter">
    <svg viewBox="0 0 40 40" aria-hidden="true">
      <circle cx="20" cy="20" r="16" />
      <circle cx="20" cy="20" r="16" pathLength="100" transform="rotate(-90 20 20)"
        strokeDasharray={String(total / maximum * 100) + ' 100'} />
    </svg>
    <div><small>{label}</small><strong>{pct(total)} / {pct(maximum)}</strong></div>
  </div>;
}

type PlotPoint = { at: number; value: number | null; guide?: number | null };

type AccountSeries = { name: string; values: (number | null)[] };
const fullView = {offset: 0, span: 1};

function HistoryPlot({ points, end, maximum, label, guideLabel, accounts, children }: {
  points: PlotPoint[]; end: number; maximum: number; label: string; guideLabel: string;
  accounts?: AccountSeries[];
  children?: (left: number, right: number) => ReactNode;
}) {
  const { t } = useTranslation();
  const { pct, time } = usePoolFormats();
  const [hover, setHover] = useState<number>();
  const [view, setView] = useState(fullView);
  const svg = useRef<SVGSVGElement>(null);
  const pointers = useRef(new Map<number, number>());
  const start = points[0].at;
  const duration = end - start;
  const minimum = PERIOD / duration;
  const left = start + duration * view.offset;
  const right = start + duration * (view.offset + view.span);
  const x = (time: number) => (time - start) / duration * 800;

  useEffect(() => {
    const node = svg.current;
    if (!node) return;
    const wheel = (event: WheelEvent) => {
      if (!event.ctrlKey) return;
      event.preventDefault();
      const rect = node.getBoundingClientRect();
      const anchor = (event.clientX - rect.left) / rect.width;
      setHover(undefined);
      setView(v => poolViewport(v, Math.exp(event.deltaY / 100), anchor, anchor, minimum));
    };
    node.addEventListener('wheel', wheel, {passive: false});
    return () => node.removeEventListener('wheel', wheel);
  }, [minimum]);
  function drag(e: PointerEvent<SVGSVGElement>) {
    const active = pointers.current;
    if (!active.has(e.pointerId)) return;
    const rect = e.currentTarget.getBoundingClientRect();
    const previous = active.get(e.pointerId)!;
    const other = [...active].find(([id]) => id !== e.pointerId)?.[1];
    active.set(e.pointerId, e.clientX);
    const centre = (at: number) => ((other == null ? at : (at + other) / 2) - rect.left) / rect.width;
    const factor = other == null ? 1 : Math.max(1, Math.abs(previous - other)) / Math.max(1, Math.abs(e.clientX - other));
    const from = centre(previous);
    const to = centre(e.clientX);
    setView(v => poolViewport(v, factor, from, to, minimum));
  }
  const paths = useMemo(() => {
    const y = (value: number) => 96 - 92 * value / maximum;
    function steps(values: (number | null | undefined)[]) {
      const path: string[] = [];
      let active = false;
      values.forEach((value, i) => {
        if (value == null) { active = false; return; }
        path.push((active ? 'V' : 'M' + x(points[i].at) + ' ') + y(value) + 'H' + x(points[i+1]?.at ?? end));
        active = true;
      });
      return path.join(' ');
    }
    return {
      total: steps(points.map(point => point.value)),
      guide: steps(points.map(point => point.guide)),
      details: accounts && accounts.length > 1 ? accounts.map(a => steps(a.values)).join(' ') : '',
    };
  }, [points, accounts, maximum, end]);
  const selected = hover == null ? undefined : points[hover];
  const describe = (point: PlotPoint) => [
    time(point.at), label + ' ' + (point.value == null ? '—' : pct(point.value)),
    point.guide == null ? '' : guideLabel + ' ' + pct(point.guide),
  ].filter(Boolean).join(' · ');
  return <>
    <div className="codex-pool-forecast__plot">
      <svg ref={svg} viewBox={[800 * view.offset, 0, 800 * view.span, 100].join(' ')}
        preserveAspectRatio="none" role="img" aria-label={label} data-zoomed={view.span < 1}
        onPointerDown={e => {
          if (e.button !== 0) return;
          e.currentTarget.setPointerCapture(e.pointerId);
          pointers.current.set(e.pointerId, e.clientX);
          setHover(undefined);
        }}
        onPointerMove={drag}
        onLostPointerCapture={e => pointers.current.delete(e.pointerId)}
        onPointerLeave={() => setHover(undefined)}>
        {[4,50,96].map(v => <line key={v} x1={0} x2={800} y1={v} y2={v} />)}
        <path className="codex-pool-forecast__details" d={paths.details} />
        <path d={paths.total} />
        <path className="codex-pool-forecast__guide" d={paths.guide} />
        {points.map((point,i) => <rect key={point.at} x={x(point.at)} y="0" height="100"
          width={x(points[i+1]?.at ?? end) - x(point.at)} onPointerEnter={() => setHover(i)}>
          <title>{[describe(point), ...(hover === i && accounts ? accounts.map(a =>
            a.name + ' · ' + (a.values[i] == null ? '—' : pct(a.values[i]))) : [])].join('\n')}</title>
        </rect>)}
      </svg>
      <div className="codex-pool-forecast__range">
        {selected ? <small>{describe(selected)}</small> : <>
          <small>{time(left)}</small><small>{time(right)}</small>
        </>}
        <div className="codex-quota-history__periods">
          <button className="codex-quota-history__control" type="button" aria-label={t('codex.quotaHistory.zoomOut')}
            disabled={view.span === 1} onClick={() => setView(v => poolViewport(v, 2, .5, .5, minimum))}>−</button>
          <button className="codex-quota-history__control" type="button" disabled={view.span === 1}
            onClick={() => setView(fullView)}>1×</button>
          <button className="codex-quota-history__control" type="button" aria-label={t('codex.quotaHistory.zoomIn')}
            disabled={view.span <= minimum} onClick={() => setView(v => poolViewport(v, .5, .5, .5, minimum))}>+</button>
        </div>
      </div>
    </div>
    {children?.(left, right)}
  </>;
}

type Member = Pick<CodexAccount, 'id' | 'created_at' | 'user_id' | 'account_id' | 'organization_id'>;
type HistoryResult = { key: string; histories: Map<string, QuotaHistory>; failed: Set<string> };
type Batch = { id: string; history: QuotaHistory | null }[];

function usePoolHistory(members: string, to: number, revision: number) {
  const key = JSON.stringify([members, to, revision]);
  const retry = useRef<(() => void) | undefined>(undefined);
  const [result, setResult] = useState<HistoryResult>();
  const pending = useRef(new Map<string, Promise<Batch>>());
  useEffect(() => {
    let stopped = false;
    const histories = new Map<string, QuotaHistory>();
    const failed = new Set<string>();
    const all = JSON.parse(members) as Member[];
    const waiting = all.slice();
    let running = false;
    const publish = () => {
      if (stopped) return;
      setResult({ key, histories: new Map(histories), failed: new Set(failed) });
    };
    async function load() {
      if (stopped || running) return;
      running = true;
      let offset = 0;
      while (offset < waiting.length && !stopped) {
        const group = waiting.slice(offset, offset + 32);
        offset += group.length;
        const requestKey = JSON.stringify([group, to, revision]);
        let timer: ReturnType<typeof setTimeout> | undefined;
        try {
          const jobs = pending.current;
          const job = jobs.get(requestKey) ?? invoke<Batch>('get_codex_pool_quota_history', {
            members: group, from: to - DAY, to,
          }).finally(() => jobs.delete(requestKey));
          jobs.set(requestKey, job);
          const batch = await Promise.race([
            job,
            new Promise<never>((_, reject) => { timer = setTimeout(() => reject(new Error('timeout')), 10000); }),
          ]);
          const loaded = new Map(batch.map(row => [row.id, row.history]));
          for (const {id} of group) {
            const history = loaded.get(id);
            if (history) histories.set(id, history);
            else failed.add(id);
          }
        } catch {
          for (const {id} of group) failed.add(id);
        } finally {
          clearTimeout(timer);
        }
        publish();
      }
      waiting.length = 0;
      running = false;
    }
    retry.current = () => {
      // Keep the current batch alive. A retry only queues members already
      // reported as missing, without restarting the rest of the pool.
      for (const member of all) {
        if (failed.delete(member.id)) waiting.push(member);
      }
      publish();
      void load();
    };
    publish();
    void Promise.resolve().then(load);
    return () => {
      stopped = true;
      retry.current = undefined;
    };
  }, [members, key, to, revision]);
  return { key, result: result?.key === key ? result : undefined, retry: () => retry.current?.() };
}

export function CodexPoolForecast({accounts, resolveDisplayName}: {
  accounts: CodexAccount[];
  resolveDisplayName: (a: CodexAccount) => string;
}) {
  const { t } = useTranslation();
  const { pct, time, week } = usePoolFormats();
  const [weekly, setWeekly] = useState(true);
  const [weeks, setWeeks] = useState(2);
  const horizon = weekly ? weeks * 7 * DAY : DAY / 4;
  const [now, setNow] = useState(Date.now);
  const [revision, setRevision] = useState(0);
  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 60_000);
    const stop = subscribeTauriEvent('codex:quota-history-cleaned', () => setRevision(n => n + 1));
    return () => { window.clearInterval(timer); stop(); };
  }, []);
  const windows = poolWindows(accounts, now);
  const long = windows.filter(row => row.weekly);
  const short = windows.filter(row => !row.weekly);
  const rows = (weekly ? long : short).sort((a,b) => (a.reset ?? Infinity) - (b.reset ?? Infinity));
  const { maximum, floor, spendable } = poolTotals(rows);
  const to = Math.floor(now / PERIOD) * PERIOD;
  // The history command returns both windows. Reuse it when switching tabs and
  // discard stale rows when a workspace or owner changes under the same ID.
  const members = JSON.stringify([...new Map(windows.map(({account: a}) =>
    [a.id, { id: a.id, created_at: a.created_at, user_id: a.user_id, account_id: a.account_id, organization_id: a.organization_id }])).values()]
    .sort((a,b) => a.id.localeCompare(b.id)));
  const { key, result, retry } = usePoolHistory(members, to, revision);
  const missing = rows.filter(row => result?.failed.has(row.account.id));
  const loading = rows.some(row => !result?.histories.has(row.account.id) && !result?.failed.has(row.account.id));
  const samples = result && !loading && !missing.length
    ? rows.map(row => result.histories.get(row.account.id)!) : undefined;
  const values = samples && poolSeries(samples.map(h => h.points), weekly, to - DAY);
  const reserve = weekly && poolReserveSeries(rows, to - DAY);
  const totals = samples?.map(h => weekly ? h.weeklyConsumed : h.shortConsumed);
  const consumed = totals?.length && totals.every(v => v != null) ? totals.reduce((sum,v) => sum+v, 0) : null;
  const forecast = poolSteps(rows, weekly, now, horizon);
  const rise = forecast.findIndex((step,i) => i > 0 && step.value > forecast[i-1].value);
  const guideLabel = t('codex.quotaHistory.observedDay');
  const label = t(weekly ? 'codex.quotaHistory.dailyCapacity' : 'codex.quotaHistory.shortRemaining');
  const tracks = (left: number, right: number) => rows.map(row => {
    const {account, remaining, reset, expiresFirst, blocked} = row;
    const name = resolveDisplayName(account);
    const next = expiresFirst ? t('codex.quotaHistory.expiresFirst') :
      reset && !blocked ? formatCodexResetTime(reset/1000,t,now) + ' · +' + pct(100-remaining) : '—';
    return <div key={account.id} className="codex-pool-forecast__item">
      <span title={name}>{name}</span><CodexAccountPlanBadge account={account}/>
      <strong>{pct(remaining)}</strong><span className="codex-pool-forecast__next" title={next}>{next}</span>
      <div className="codex-pool-forecast__track">
        {poolTimeline(row,now,horizon).filter(s => s.stop > left && s.start < right).map(({start,stop,value}) => (
          <span key={start} data-end={stop === row.until && stop <= right} data-future={start > now}
            title={time(start) + ' – ' + time(stop) + ' · ' + pct(value)}
            style={{width:(Math.min(stop,right)-Math.max(start,left))/(right-left)*100+'%',height:Math.max(1,value)+'%'}} />
        ))}
      </div>
    </div>;
  });
  return <div className="codex-pool-forecast">
    <div className="codex-pool-forecast__meters">
      <PoolMeter label={t('codex.quotaHistory.weeklyRemaining')} rows={long} />
      <PoolMeter label={t('codex.thresholds.shortCycle')} rows={short} />
      <span className="codex-pool-forecast__scope">{t('codex.quotaHistory.included')} <strong>{rows.length}</strong></span>
    </div>
    <div className="codex-quota-history__periods">
      {[true,false].map(w => <button key={String(w)} type="button" className="codex-quota-history__control"
        aria-pressed={weekly === w} onClick={() => setWeekly(w)}>
        {t(w ? 'codex.thresholds.weekly' : 'codex.thresholds.shortCycle')}
      </button>)}
    </div>
    {!rows.length ? <small>{t('codex.quotaHistory.empty')}</small> : <>
      {(floor != null || consumed != null) && <div className="codex-pool-forecast__metrics">
        {floor != null && spendable != null && <>
          <span>{t('codex.quotaHistory.spendable')} <strong>{pct(spendable)}</strong></span>
          <span className="codex-pool-forecast__legend">{t('codex.quotaHistory.reserve')} <strong>{pct(floor)}</strong></span>
        </>}
        {consumed != null && <span>{guideLabel} <strong>{pct(consumed)}</strong></span>}
      </div>}
      {missing.length > 0 && (
        <div role="alert" className="codex-pool-forecast__failure">
          <span>{t('codex.quotaHistory.incomplete', { failed: missing.length, total: rows.length })}</span>
          <button className="codex-quota-history__control" type="button" onClick={retry}>{t('common.retry')}</button>
          <div className="codex-pool-forecast__missing">
            {missing.map(({account}) => <span key={account.id} title={resolveDisplayName(account)}>
              <span>{resolveDisplayName(account)}</span><CodexAccountPlanBadge account={account} />
            </span>)}
          </div>
        </div>
      )}
      {loading ? <small>{t('common.loading')}</small> : !values ? null
        : !values.some(v => v != null) ? <small>{t('codex.quotaHistory.empty')}</small>
        : <HistoryPlot key={key+weekly} label={t(weekly ? 'codex.quotaHistory.weeklyRemaining' : 'codex.quotaHistory.shortRemaining')}
            points={values.map((value,i) => ({value, at:to-DAY+i*PERIOD, guide: reserve ? reserve[i] : null}))}
            accounts={samples?.map((h,i) => ({ name: resolveDisplayName(rows[i].account),
              values: poolSeries([h.points], weekly, to - DAY) }))}
            end={to} maximum={maximum} guideLabel={t('codex.quotaHistory.reserve')} />}
      <small className="codex-pool-forecast__hint">{t('codex.quotaHistory.poolHint')}</small>
      <div className="codex-pool-forecast__range codex-pool-forecast__projection">
        <small>{t('codex.quotaHistory.projection')}</small>
        {weekly && Array.from({ length: 8 }, (_, i) => i + 1).map(n => <button key={n} type="button"
          className="codex-quota-history__control" aria-pressed={weeks === n} onClick={() => setWeeks(n)}>
          {week(n)}
        </button>)}
      </div>
      {forecast.length > 0 && <>
        <div className="codex-pool-forecast__metrics">
          <span>{label} <strong>{pct(forecast[0].value)}</strong></span>
          {weekly && consumed != null && <span className="codex-pool-forecast__legend">{guideLabel}</span>}
          {!weekly && rise > 0 && <span>{t('codex.quotaHistory.nextRise')} {formatCodexResetTime(forecast[rise].at/1000,t,now)}
            <strong>+{pct(forecast[rise].value - forecast[rise-1].value)}</strong></span>}
        </div>
        <HistoryPlot key={String(weekly)+weeks} points={forecast.map(point => ({ ...point, guide: weekly ? consumed : null }))}
          maximum={weekly ? Math.max(maximum/7, consumed ?? 0) : maximum} end={now+horizon} label={label} guideLabel={guideLabel}>{tracks}</HistoryPlot>
      </>}
      {!forecast.length && <div className="codex-pool-forecast__range">
        <small>{time(now)}</small>
        <small>{time(now + horizon)}</small>
      </div>}
      {!forecast.length && tracks(now, now + horizon)}
    </>}
  </div>;
}
