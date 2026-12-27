import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { listen } from '@tauri-apps/api/event';
import { RefreshCw } from 'lucide-react';
import { useCodexAccountStore } from '../../../stores/useCodexAccountStore';
import { useCodexPelicanStore } from '../../../stores/useCodexPelicanStore';
import { isCodexApiKeyAccount, isCodexWebSessionAccount } from '../../../types/codex';
import {
  monitorSchedules, monitorHistory, setMonitorSchedule,
  type MonitorCheck, type MonitorSchedule, type MonitorStatus,
} from '../../../services/codexPelicanService';
import { ModalErrorMessage, useModalErrorState } from '../../ModalErrorMessage';
import { SingleSelectDropdown } from '../../SingleSelectDropdown';
import { PelicanPlanBadge } from './PelicanAccountSummary';
import { pelicanAccountContext } from './pelicanSetupModel';
import { pelicanError } from './pelicanUtils';
import './PelicanMonitor.css';

const when = (at: number) => new Date(at).toLocaleString();
const statusKey = (status: MonitorStatus) => status === 'normal' ? 'accounts.status.normal' : 'pelicanMonitor.' + status;
const period = (from: number | null, to: number | null) =>
  to == null ? '' : from == null ? when(to) : when(from) + ' – ' + when(to);

export function PelicanMonitor({ mask }: { mask: (s: string) => string }) {
  const { t } = useTranslation();
  const accounts = useCodexAccountStore(state => state.accounts);
  const selected = useCodexPelicanStore(state => state.selectedAccountIds);
  const eligible = useMemo(() => accounts.filter(a => !isCodexApiKeyAccount(a) && !isCodexWebSessionAccount(a)), [accounts]);
  const [picked, setPicked] = useState('');
  const [schedules, setSchedules] = useState<Map<string, MonitorSchedule> | null>(null);
  const [busy, setBusy] = useState(false);
  const [refresh, setRefresh] = useState(0);
  const error = useModalErrorState();
  const request = useRef(0);
  const reload = useCallback(async () => {
    const seq = ++request.current;
    try {
      const result = await monitorSchedules();
      if (seq === request.current) {
        setSchedules(new Map(result.map(row => [row.accountId, row])));
        error.clear();
      }
    } catch (cause) {
      if (seq === request.current) error.report(pelicanError(cause, t));
    }
  }, [t, error.report, error.clear]);
  useEffect(() => {
    let disposed = false;
    let stop: (() => void) | undefined;
    void reload();
    void listen<string>('codex://pelican-monitor', () => {
      if (!disposed) { void reload(); setRefresh(n => n + 1); }
    }).then(unlisten => {
      if (disposed) unlisten(); else stop = unlisten;
    }).catch(cause => { if (!disposed) error.report(pelicanError(cause, t)); });
    return () => { disposed = true; request.current++; stop?.(); };
  }, [reload, error.report, t]);

  const options = eligible.map(account => {
    const saved = schedules?.get(account.id);
    const context = pelicanAccountContext(account, account.id, account.email);
    const label = [mask(account.email || account.id), ...context.map(mask)].join(' · ');
    const state = saved?.enabled ? t(saved.confirmed ? 'pelicanMonitor.suspect' : 'common.enabled') + ' · #' + account.id.slice(-6) + ' · ' : '';
    return { value: account.id, label: state + label, badge: <PelicanPlanBadge account={account} /> };
  });
  const ids = new Set(options.map(option => option.value));
  const accountId = ids.has(picked) ? picked : selected.find(id => ids.has(id))
    ?? eligible.find(a => schedules?.get(a.id)?.enabled)?.id ?? eligible[0]?.id;
  const saved = schedules?.get(accountId);
  return <section className="pelican-setup pelican-monitor">
    <p className="pelican-muted">{t('pelicanMonitor.help')}</p>
    <div className="pelican-monitor-picker">
      <SingleSelectDropdown value={accountId ?? ''} disabled={busy || !options.length}
        onChange={setPicked} options={options} ariaLabel={t('pelican.accounts')} placeholder={t('pelican.emptyAccounts')}
        search={{ label: t('pelican.search'), emptyLabel: t('pelican.emptyAccounts') }} />
      <button type="button" className="btn btn-secondary" disabled={busy} aria-label={t('common.refresh')} title={t('common.refresh')}
        onClick={() => { void reload(); setRefresh(n => n + 1); }}><RefreshCw size={15} /></button>
    </div>
    <ModalErrorMessage message={error.message} scrollKey={error.scrollKey} />
    {!schedules && !error.message && <span role="status">{t('common.loading')}</span>}
    {schedules && accountId && <>
      <ScheduleEditor key={JSON.stringify([accountId, saved?.enabled, saved?.model, saved?.effort, saved?.intervalMinutes])}
        busy={busy} setBusy={setBusy} accountId={accountId} saved={saved} onSaved={result => {
          ++request.current;
          setPicked(accountId);
          setSchedules(previous => new Map(previous).set(result.accountId, result));
          void reload();
        }} />
      <CheckHistory accountId={accountId} key={accountId} refresh={refresh} />
    </>}
  </section>;
}

function ScheduleEditor({ accountId, saved, onSaved, busy, setBusy }: {
  accountId: string; saved?: MonitorSchedule; onSaved: (result: MonitorSchedule) => void;
  busy: boolean; setBusy: (busy: boolean) => void;
}) {
  const { t } = useTranslation();
  const draft = useCodexPelicanStore(state => state.draft);
  const [model, setModel] = useState(saved?.model ?? draft.model);
  const [effort, setEffort] = useState(saved?.effort ?? draft.effort);
  const [minutes, setMinutes] = useState(String(saved?.intervalMinutes ?? 30));
  const error = useModalErrorState();
  const submitting = useRef(false);
  const unchanged = saved?.enabled && saved.intervalMinutes === Number(minutes) && saved.model === model.trim() && saved.effort === effort;
  const save = async (enabled: boolean) => {
    if (submitting.current) return;
    error.clear();
    submitting.current = true;
    setBusy(true);
    try {
      const values = !enabled && saved ? saved : { intervalMinutes: Number(minutes), model: model.trim(), effort };
      const result = await setMonitorSchedule({ accountId, enabled, intervalMinutes: values.intervalMinutes,
        model: values.model, effort: values.effort });
      onSaved(result);
    } catch (cause) { error.report(pelicanError(cause, t)); }
    finally { submitting.current = false; setBusy(false); }
  };
  const active = saved?.enabled;
  const range = period(saved?.lastNormal ?? null, saved?.firstWrong ?? null);
  const intervalValid = /^\d+$/.test(minutes) && Number(minutes) > 0 && Number(minutes) <= 4294967295;
  return <form className="pelican-setup" noValidate onSubmit={event => {
    event.preventDefault();
    if (!unchanged && intervalValid && model.trim()) void save(true);
  }}>
    <div className="pelican-monitor-fields">
      <label>{t('pelican.model')}
        <input required disabled={busy} maxLength={200} value={model} title={model}
          onChange={event => { error.clear(); setModel(event.target.value); }} />
      </label>
      <label>{t('pelican.effort')}
        <SingleSelectDropdown value={effort} disabled={busy} ariaLabel={t('pelican.effort')}
          options={['low','medium','high','xhigh','max','ultra'].map(value => ({ value, label: t('codex.wakeup.reasoningEfforts.' + value) }))}
          onChange={value => { error.clear(); setEffort(value); }} />
      </label>
      <label>{t('codex.quotaHistory.interval')}
        <input type="text" inputMode="numeric" required aria-invalid={!intervalValid} disabled={busy} value={minutes}
          onChange={event => { error.clear(); setMinutes(event.target.value); }} />
        {!intervalValid && <span className="pelican-field-error" role="alert">{t('pelicanMonitor.intervalError')}</span>}
      </label>
    </div>
    <div className="pelican-monitor-controls">
      <div role="status">
        <strong>{t(active ? 'common.enabled' : 'common.disabled')}</strong>
        {active && <span className="pelican-muted">{saved.nextAt <= Date.now() ? t('pelican.queued')
          : t('wakeup.taskCard.nextRun', { time: when(saved.nextAt) })}</span>}
      </div>
      {active && <button type="button" className="btn btn-secondary" disabled={busy} onClick={() => void save(false)}>{t('common.disable')}</button>}
      <button type="submit" className="btn btn-primary" disabled={busy || unchanged || !model.trim() || !intervalValid}>
        {t(busy ? 'common.saving' : active ? 'common.save' : 'common.enable')}
      </button>
    </div>
    {range && <div className="pelican-monitor-state" data-state={saved?.confirmed ? 'suspect' : 'pending'}>
      {t(saved?.confirmed ? 'pelicanMonitor.suspect' : 'pelicanMonitor.pending')} · {range}
    </div>}
    <ModalErrorMessage message={error.message} scrollKey={error.scrollKey} />
  </form>;
}

function CheckHistory({ accountId, refresh }: { accountId: string; refresh: number }) {
  const { t } = useTranslation();
  const [checks, setChecks] = useState<MonitorCheck[]>([]);
  const [loading, setLoading] = useState(false);
  const [more, setMore] = useState(false);
  const error = useModalErrorState();
  const seq = useRef(0);
  const load = useCallback(async (before?: number) => {
    const n = ++seq.current;
    setLoading(true);
    error.clear();
    try {
      const page = await monitorHistory(accountId, before);
      if (seq.current === n) {
        setChecks(previous => before ? [...previous, ...page.items] : page.items);
        setMore(page.hasMore);
      }
    } catch (cause) { if (seq.current === n) error.report(pelicanError(cause, t)); }
    finally { if (seq.current === n) setLoading(false); }
  }, [t, accountId, error.clear, error.report]);
  useEffect(() => { void load(); return () => { seq.current++; }; }, [refresh, load]);
  return <section className="pelican-monitor-history">
    <strong>{t('pelican.history')}</strong>
    <ModalErrorMessage message={error.message} scrollKey={error.scrollKey} />
    {!loading && !error.message && !checks.length && <p className="pelican-muted">{t('pelican.historyEmpty')}</p>}
    {checks.map(row => {
      const model = row.model + ' · ' + t('codex.wakeup.reasoningEfforts.' + row.effort);
      const range = period(row.windowFrom, row.windowTo);
      return <div key={row.id} className="pelican-monitor-log">
        <time>{when(row.checkedAt)}</time>
        <span className="pelican-monitor-state" data-state={row.status}>{t(statusKey(row.status))}
          {row.score != null && ' · ' + row.score + '/3'}</span>
        <span className="pelican-muted pelican-monitor-model" title={model}>{model}</span>
        {range && <span className="pelican-monitor-window">{t(row.windowFrom == null ? 'pelicanMonitor.first' : 'pelicanMonitor.window')} · {range}</span>}
      </div>;
    })}
    {loading && <span role="status">{t('common.loading')}</span>}
    {more && <button type="button" className="btn btn-secondary" disabled={loading}
      onClick={() => void load(checks[checks.length - 1]?.id)}>{t('pelican.loadMore')}</button>}
  </section>;
}
