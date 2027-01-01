import { getCodexAccountAlias } from '../../../utils/codexAccountAlias';
import { sortedPelicanModels } from './pelicanModelDefaults';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { listen } from '@tauri-apps/api/event';
import { RefreshCw } from 'lucide-react';
import { useCodexAccountStore } from '../../../stores/useCodexAccountStore';
import { useCodexPelicanStore } from '../../../stores/useCodexPelicanStore';
import type { CodexWakeupModelPreset } from '../../../types/codexWakeup';
import { getCodexWakeupState } from '../../../services/codexWakeupService';
import {
  monitorSchedules, monitorHistory, setMonitorSchedule, setMonitorSchedules, releaseMonitorExclusion,
  type MonitorCheck, type MonitorOptions, type MonitorSchedule, type MonitorSettings, type MonitorStatus,
} from '../../../services/codexPelicanService';
import { ModalErrorMessage, useModalErrorState } from '../../ModalErrorMessage';
import { SingleSelectDropdown } from '../../SingleSelectDropdown';
import { PelicanAccountPicker } from './PelicanAccountPicker';
import { PelicanFingerprintBank, usePelicanFingerprintBank } from './PelicanFingerprintBank';
import { eligiblePelicanAccounts, pelicanAccountContext } from './pelicanSetupModel';
import { pelicanError } from './pelicanUtils';
import './PelicanMonitor.css';

const when = (at: number) => new Date(at).toLocaleString();
const statusKey = (status: MonitorStatus) => status === 'normal' ? 'accounts.status.normal' : 'pelicanMonitor.' + status;
const period = (from: number | null, to: number | null) =>
  to == null ? '' : from == null ? when(to) : when(from) + ' – ' + when(to);
const defaultOptions: MonitorOptions = {
  mode: 'reasoning', minimumConfidence: 75, consecutive: 3,
  notify: true, excludeAutoSwitch: false, pauseApi: false,
};
const modes = [
  ['reasoning', 'pelicanMonitor.reasoning'],
  ['fingerprint', 'pelican.fingerprint.modeFingerprint'],
  ['both', 'pelicanMonitor.both'],
] as const;
const within = (value: string, min: number) => /^\d+$/.test(value) && Number(value) >= min && Number(value) <= 100;

type Target = { accountId: string; label: string; saved?: MonitorSchedule };
const configuration = (row?: MonitorSchedule) =>
  row && [row.model, row.effort, row.intervalMinutes, row.options ?? defaultOptions];

export function PelicanMonitor({ mask }: { mask: (s: string) => string }) {
  const { t } = useTranslation();
  const accounts = useCodexAccountStore(state => state.accounts);
  const selected = useCodexPelicanStore(state => state.selectedAccountIds);
  const eligible = useMemo(() => eligiblePelicanAccounts(accounts), [accounts]);
  const [picked, setPicked] = useState<Set<string> | null>(null);
  const [schedules, setSchedules] = useState<Map<string, MonitorSchedule> | null>(null);
  const [presets, setPresets] = useState<CodexWakeupModelPreset[] | null>(null);
  const [presetError, setPresetError] = useState(false);
  const [revision, setRevision] = useState(0);
  const [busy, setBusy] = useState(false);
  const [refresh, setRefresh] = useState(0);
  const error = useModalErrorState();
  const request = useRef(0);
  useEffect(() => {
    let disposed = false;
    setPresets(null);
    setPresetError(false);
    void getCodexWakeupState().then(state => {
      if (disposed) return;
      const choices = new Map<string, CodexWakeupModelPreset>();
      for (const preset of state.model_presets) {
        const model = preset.model.trim();
        if (model && !choices.has(model)) choices.set(model, { ...preset, model });
      }
      setPresets(sortedPelicanModels([...choices.values()]));
    }).catch(() => {
      if (!disposed) { setPresets([]); setPresetError(true); }
    });
    return () => { disposed = true; };
  }, [revision]);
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

  // Never turn an unrelated multi-selection on the manual tab into a bulk edit.
  const preferred = selected.length === 1 && eligible.some(a => a.id === selected[0]) ? selected[0] : null;
  const enabled = eligible.filter(account => schedules?.get(account.id)?.enabled);
  const first = preferred ?? (enabled.length === 1 ? enabled[0].id : eligible.length === 1 ? eligible[0].id : null);
  const checked = picked ?? new Set(first ? [first] : []);
  const targets = eligible.filter(a => checked.has(a.id)).map(account => ({
    accountId: account.id,
    label: [...new Set([getCodexAccountAlias(account), account.email || account.id,
      ...pelicanAccountContext(account, account.id, account.email)].filter(Boolean).map(mask))].join(' · '),
    saved: schedules?.get(account.id),
  }));
  const single = targets.length === 1 ? targets[0] : undefined;
  const reloadAll = () => { void reload(); setRefresh(n => n + 1); setRevision(n => n + 1); };
  return <section className="pelican-setup pelican-monitor">
    <PelicanAccountPicker accounts={eligible} selected={checked} mask={mask} busy={busy}
      onChange={setPicked} actions={<button type="button" className="btn btn-secondary" disabled={busy}
        aria-label={t('common.refresh')} title={t('common.refresh')} onClick={reloadAll}><RefreshCw size={15} /></button>}
      status={id => {
        const item = schedules?.get(id);
        if (!item) return null;
        const suspect = item.confirmed || item.fingerprintStreak >= (item.options?.consecutive ?? 3);
        return <small className="pelican-monitor-state" data-state={item.autoExcluded || suspect ? 'suspect' : item.enabled ? 'normal' : undefined}>
          {t(item.enabled ? 'common.enabled' : 'common.disabled')}
          {item.enabled && ' · ' + item.model}
          {suspect && ' · ' + t('pelicanMonitor.suspect')}
          {item.autoExcluded && ' · ' + t('pelicanMonitor.excluded')}
        </small>;
      }} />
    <ModalErrorMessage message={error.message} scrollKey={error.scrollKey} />
    {!schedules && !error.message && <span role="status">{t('common.loading')}</span>}
    {schedules && eligible.length > 0 && !targets.length && <p className="pelican-muted">{t('pelican.selectAccounts')}</p>}
    {schedules && targets.length > 0 && <>
      <ScheduleEditor key={JSON.stringify(targets.map(({ accountId, saved }) => [accountId, saved?.enabled, configuration(saved)]))}
        busy={busy} setBusy={setBusy} targets={targets} presets={presets} presetError={presetError} revision={revision}
        onSaved={results => {
          ++request.current;
          setPicked(new Set(targets.map(item => item.accountId)));
          setSchedules(previous => {
            const next = new Map(previous);
            for (const result of results) next.set(result.accountId, result);
            return next;
          });
          void reload();
        }} />
      {single && <CheckHistory accountId={single.accountId} key={single.accountId} refresh={refresh} />}
    </>}
  </section>;
}

function ScheduleEditor({ targets, presets, presetError, revision, onSaved, busy, setBusy }: {
  targets: Target[]; presets: CodexWakeupModelPreset[] | null; presetError: boolean; revision: number;
  onSaved: (results: MonitorSchedule[]) => void; busy: boolean; setBusy: (busy: boolean) => void;
}) {
  const { t } = useTranslation();
  const draft = useCodexPelicanStore(state => state.draft);
  const bulk = targets.length > 1;
  const saved = bulk ? undefined : targets[0].saved;
  const activeCount = targets.filter(item => item.saved?.enabled).length;
  const matching = targets.every(item =>
    JSON.stringify(configuration(item.saved)) === JSON.stringify(configuration(targets[0].saved)));
  const template = matching ? targets[0].saved : undefined;
  const [model, setModel] = useState(template?.model ?? (bulk ? '' : draft.model.trim()));
  const [effort, setEffort] = useState(template?.effort ?? draft.effort);
  const [minutes, setMinutes] = useState(String(template?.intervalMinutes ?? 30));
  const [pending, setPending] = useState<MonitorSettings[] | null>(null);
  const initial = template?.options ?? defaultOptions;
  const [policy, setPolicy] = useState(initial);
  const [confidence, setConfidence] = useState(String(initial.minimumConfidence));
  const [consecutive, setConsecutive] = useState(String(initial.consecutive));
  const fingerprint = policy.mode !== 'reasoning';
  const options: MonitorOptions = fingerprint
    ? { ...policy, minimumConfidence: Number(confidence), consecutive: Number(consecutive) }
    : { ...initial, mode: 'reasoning' };
  const thresholdsValid = !fingerprint || (within(confidence, 1) && within(consecutive, 3));
  const error = useModalErrorState();
  const submitting = useRef(false);
  const modelIds = useMemo(() => presets?.map(preset => preset.model) ?? [], [presets]);
  const bank = usePelicanFingerprintBank(fingerprint && presets !== null, modelIds, revision);
  const referenceReady = bank.ready && bank.status?.calibrated === true;
  const supported = new Set(referenceReady ? bank.status?.supportedModels : []);
  const choices = (presets ?? []).filter(preset => !fingerprint || supported.has(preset.model));
  const current = choices.find(preset => preset.model === model);
  const allowedEfforts = fingerprint ? current?.allowed_reasoning_efforts ?? []
    : ['none', 'minimal', 'low', 'medium', 'high', 'xhigh', 'max', 'ultra'];
  const modelReady = (fingerprint ? !!current : !!model.trim()) && allowedEfforts.some(value => value === effort);
  const intervalValid = /^\d+$/.test(minutes) && Number(minutes) > 0 && Number(minutes) <= 4294967295;
  const unchanged = matching && activeCount === targets.length && template?.intervalMinutes === Number(minutes)
    && template.model === model && template.effort === effort
    && (Object.keys(options) as (keyof MonitorOptions)[]).every(key => initial[key] === options[key]);
  const canSave = !busy && !unchanged && modelReady && intervalValid && thresholdsValid;
  const locked = busy || !!pending;
  const commit = async (changes: MonitorSettings[]) => {
    if (submitting.current || busy || !changes.length || (changes[0].enabled && !canSave)) return;
    error.clear();
    submitting.current = true;
    setBusy(true);
    try {
      onSaved(bulk ? await setMonitorSchedules(changes) : [await setMonitorSchedule(changes[0])]);
    } catch (cause) {
      if (cause === 'pelican.error.fingerprintDataUnavailable' || cause === 'pelican.error.fingerprintModelUnavailable') bank.check();
      error.report(pelicanError(cause, t));
    } finally {
      setPending(null);
      submitting.current = false;
      setBusy(false);
    }
  };
  const save = (enabled: boolean) => {
    if (locked || (enabled && !canSave)) return;
    const changes: MonitorSettings[] = [];
    for (const target of targets) {
      if (!enabled && !target.saved?.enabled) continue;
      const values = !enabled && target.saved ? target.saved : { intervalMinutes: Number(minutes), model, effort, options };
      changes.push({ accountId: target.accountId, enabled, intervalMinutes: values.intervalMinutes,
        model: values.model, effort: values.effort, ...(values.options && { options: values.options }) });
    }
    if (!changes.length) return;
    if (bulk) setPending(changes);
    else void commit(changes);
  };
  const release = async () => {
    if (submitting.current || !saved || (!saved.autoExcluded && saved.apiAction !== 'paused')) return;
    error.clear();
    submitting.current = true;
    setBusy(true);
    try { onSaved([await releaseMonitorExclusion(saved.accountId)]); }
    catch (cause) { error.report(pelicanError(cause, t)); }
    finally { submitting.current = false; setBusy(false); }
  };
  const active = saved?.enabled;
  const range = period(saved?.lastNormal ?? null, saved?.firstWrong ?? null);
  return <form className="pelican-setup" noValidate onSubmit={event => {
    event.preventDefault();
    save(true);
  }}>
    {bulk && <p className="pelican-muted">{t('pelicanMonitor.bulkHelp', { count: targets.length, active: activeCount })}</p>}
    <div className="pelican-mode-switcher" role="group" aria-label={t('pelican.fingerprint.modeSwitchAria')}>
      {modes.map(([mode, label]) => <button key={mode} type="button" disabled={locked}
        className={'btn pelican-mode-pill' + (mode === policy.mode ? ' is-active' : '')}
        aria-pressed={mode === policy.mode}
        onClick={() => { error.clear(); setPolicy({ ...policy, mode }); }}>{t(label)}</button>)}
    </div>
    <p className="pelican-muted">
      {t(fingerprint ? 'pelicanMonitor.fingerprintHelp' : 'pelicanMonitor.help')}
      {policy.mode === 'both' && ' ' + t('pelicanMonitor.reasoningExtra')}
    </p>
    {fingerprint && <PelicanFingerprintBank bank={bank} busy={locked} scheduled />}
    <div className="pelican-monitor-fields">
      <label>{t('pelican.model')}
        {!fingerprint && <input type="text" value={model} disabled={locked}
          aria-label={t('pelican.model')} onChange={e => { setModel(e.target.value); error.clear(); }} />}
        <SingleSelectDropdown value={model} disabled={locked || !choices.length} ariaLabel={t('pelican.model')}
          placeholder={model || t(presets === null ? 'common.loading' : 'codex.wakeup.taskModelLabel')}
          search={{ label: t('workspaceUi.searchModels'), emptyLabel: t('workspaceUi.noMatches') }}
          options={choices.map(preset => ({
            value: preset.model, label: preset.name || preset.model, title: preset.model,
            searchText: [preset.name, preset.model].join(' '),
          }))}
          onChange={value => {
            const preset = choices.find(option => option.model === value);
            if (!preset) return;
            error.clear();
            setModel(preset.model);
            setEffort(preset.default_reasoning_effort);
          }} />
      </label>
      <label>{t('pelican.effort')}
        <SingleSelectDropdown value={effort} disabled={locked || !allowedEfforts.length} ariaLabel={t('pelican.effort')}
          placeholder={effort ? t('codex.wakeup.reasoningEfforts.' + effort) : t('pelican.effort')}
          options={allowedEfforts.map(value => ({ value, label: t('codex.wakeup.reasoningEfforts.' + value) }))}
          onChange={value => { error.clear(); setEffort(value); }} />
      </label>
      <label>{t('codex.quotaHistory.interval')}
        <input type="text" inputMode="numeric" required aria-invalid={!intervalValid} disabled={locked} value={minutes}
          onChange={event => { error.clear(); setMinutes(event.target.value); }} />
        {!intervalValid && <span className="pelican-field-error" role="alert">{t('pelicanMonitor.intervalError')}</span>}
      </label>
    </div>
    {fingerprint && presets && (presetError || !presets.length || (model && !modelIds.includes(model))) &&
      <span role="alert" className="pelican-field-error">
        {t(presetError ? 'workspaceUi.relayModelsError' : !presets.length ? 'codex.wakeup.presetEmpty' : 'pelican.error.modelUnavailable')}
      </span>}
    {fingerprint && referenceReady && modelIds.length > 0 && (!choices.length || (modelIds.includes(model) && !current)) &&
      <span role="alert" className="pelican-field-error">{t('pelican.error.fingerprintModelUnavailable')}</span>}
    {current && !modelReady && <span className="pelican-field-error" role="alert">{t('codex.wakeup.taskModelHint')}</span>}
    {fingerprint && <div className="pelican-monitor-policy">
      <div className="pelican-monitor-thresholds">
        <label>{t('pelicanMonitor.minimumConfidence')}
          <input type="text" inputMode="numeric" value={confidence} required disabled={locked} aria-invalid={!within(confidence, 1)}
            onChange={event => { error.clear(); setConfidence(event.target.value); }} />
        </label>
        <label>{t('pelicanMonitor.consecutive')}
          <input type="text" inputMode="numeric" value={consecutive} required disabled={locked} aria-invalid={!within(consecutive, 3)}
            onChange={event => { error.clear(); setConsecutive(event.target.value); }} />
        </label>
      </div>
      {!thresholdsValid && <span className="pelican-field-error" role="alert">{t('pelicanMonitor.thresholdError')}</span>}
      <div className="pelican-monitor-actions">
        {(['notify', 'excludeAutoSwitch', 'pauseApi'] as const).map(key =>
          <label className="pelican-fp-option-row" key={key}>
            <input type="checkbox" disabled={locked} checked={policy[key]}
              onChange={event => { error.clear(); setPolicy({ ...policy, [key]: event.target.checked }); }} />
            {t('pelicanMonitor.' + key)}
          </label>)}
      </div>
      {(policy.excludeAutoSwitch || policy.pauseApi) && <small className="pelican-muted">
        {t('pelicanMonitor.safety')}{policy.pauseApi && ' ' + t('pelicanMonitor.apiScope')}
      </small>}
    </div>}
    {pending ? <div className="pelican-monitor-confirm" role="group" aria-label={t('common.confirm')}>
      <strong>{t(pending[0].enabled ? 'pelicanMonitor.confirmApply' : 'pelicanMonitor.confirmDisable', { count: pending.length })}</strong>
      <ul>{targets.filter(target => pending[0].enabled || target.saved?.enabled).map(target =>
        <li key={target.accountId}>{target.label}</li>)}</ul>
      <div className="pelican-actions">
        <button type="button" className="btn btn-secondary" disabled={busy} onClick={() => setPending(null)}>{t('common.cancel')}</button>
        <button type="button" className="btn btn-primary" disabled={busy || (pending[0].enabled && !canSave)}
          onClick={() => void commit(pending)}>{t(busy ? 'common.saving' : 'common.confirm')}</button>
      </div>
    </div> : <div className="pelican-monitor-controls">
      <div role="status">
        {bulk ? <strong>{t('common.enabled')} · {activeCount}/{targets.length}</strong>
          : <strong>{t(active ? 'common.enabled' : 'common.disabled')}</strong>}
        {active && <span className="pelican-muted">{saved.nextAt <= Date.now() ? t('pelican.queued')
          : t('wakeup.taskCard.nextRun', { time: when(saved.nextAt) })}</span>}
      </div>
      {activeCount > 0 && <button type="button" className="btn btn-secondary" disabled={busy} onClick={() => save(false)}>
        {t('common.disable')}{bulk && ' (' + activeCount + ')'}
      </button>}
      <button type="submit" className="btn btn-primary" disabled={!canSave}>
        {t(busy ? 'common.saving' : bulk ? 'pelicanMonitor.apply' : active ? 'common.save' : 'common.enable')}
        {bulk && ' (' + targets.length + ')'}
      </button>
    </div>}
    {range && <div className="pelican-monitor-state" data-state={saved?.confirmed ? 'suspect' : 'pending'}>
      {t(saved?.confirmed ? 'pelicanMonitor.suspect' : 'pelicanMonitor.pending')} · {range}
    </div>}
    {active && saved.options && saved.options.mode !== 'reasoning' && <div className="pelican-monitor-state"
      data-state={saved.fingerprintStreak >= saved.options.consecutive ? 'suspect' : saved.fingerprintStreak ? 'pending' : undefined}>
      {t('pelicanMonitor.streak')} · {saved.fingerprintStreak}/{saved.options.consecutive}
    </div>}
    {(saved?.autoExcluded || saved?.apiAction) && <div className="pelican-monitor-protection" role="status">
      <div className="pelican-monitor-controls">
        {saved.autoExcluded && <strong>{t('pelicanMonitor.excluded')}</strong>}
        <button type="button" className="btn btn-secondary" disabled={busy} onClick={() => void release()}>{t('pelicanMonitor.release')}</button>
      </div>
      {saved.apiAction && <span className="pelican-monitor-state" data-state="suspect">
        {t('pelicanMonitor.lastAction')} · {t('pelicanMonitor.api.' + saved.apiAction)}
      </span>}
      {saved.apiAction === 'paused' && <small className="pelican-muted">{t('pelicanMonitor.manualRecovery')}</small>}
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
      const fp = row.fingerprint;
      return <div key={row.id} className="pelican-monitor-log">
        <time>{when(row.checkedAt)}</time>
        <span className="pelican-monitor-state" data-state={row.status}>
          {(!fp || fp.withReasoning) && t('pelicanMonitor.reasoning') + ' · '}{t(statusKey(row.status))}
          {row.score != null && ' · ' + row.score + '/3'}</span>
        <span className="pelican-muted pelican-monitor-model" title={model}>{model}</span>
        {fp && <div className="pelican-monitor-window pelican-monitor-result">
          <strong className="pelican-monitor-state" data-state={fp.status}>
            {t('pelican.fingerprint.modeFingerprint')} · {t(fp.verdict === 'failed' ? 'pelicanMonitor.failed'
              : fp.verdict === 'reference_unavailable' ? 'pelican.fingerprint.bankUnavailable'
              : fp.verdict === 'preset_unavailable' ? 'pelican.error.modelUnavailable'
              : fp.verdict === 'uncalibrated' ? 'pelican.fingerprint.probUnavailable' : 'pelican.fingerprint.verdict.' + fp.verdict)}
          </strong>
          {fp.prediction && <span>{t('pelican.fingerprint.prediction')} · {fp.prediction}</span>}
          {fp.probability != null && <span>{t('pelican.fingerprint.probability')} · {(fp.probability * 100).toFixed(1)}%</span>}
          <span>{t('pelicanMonitor.streak')} · {fp.streak}/{fp.limit}</span>
          {fp.withReasoning && fp.status === 'recovered' && <span>{t('pelicanMonitor.recovered')}</span>}
          {fp.autoExcluded && <span>{t('pelicanMonitor.excluded')}</span>}
          {fp.apiAction && <span>{t('pelicanMonitor.api.' + fp.apiAction)}</span>}
        </div>}
        {range && <span className="pelican-monitor-window">{t(row.windowFrom == null ? 'pelicanMonitor.first' : 'pelicanMonitor.window')} · {range}</span>}
      </div>;
    })}
    {loading && <span role="status">{t('common.loading')}</span>}
    {more && <button type="button" className="btn btn-secondary" disabled={loading}
      onClick={() => void load(checks[checks.length - 1]?.id)}>{t('pelican.loadMore')}</button>}
  </section>;
}
