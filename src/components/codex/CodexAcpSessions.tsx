import { invoke, isTauri } from '@tauri-apps/api/core';
import { Layers, RefreshCw, X } from 'lucide-react';
import { useEffect, useId, useRef, useState, type FormEvent } from 'react';
import { createPortal } from 'react-dom';
import { useTranslation } from 'react-i18next';
import { useDialogControls } from '../../hooks/useDialogControls';
import { useModalScrollLock } from '../../hooks/useModalScrollLock';
import { subscribeVisibleInterval } from '../../utils/mainWindowContentVisibility';
import './CodexAcpSessions.css';

const ranges = {
  maxResident: [1, 64],
  maxConcurrent: [1, 64],
  workbuddyMaxConcurrent: [0, 64],
  antigravityMaxConcurrent: [0, 64],
  workbuddyIdleMinutes: [0, 60],
  antigravityIdleMinutes: [0, 60],
} as const;
type Field = keyof typeof ranges;
type Limits = Record<Field, number>;
type Action = 'save' | 'release';
type Status = {
  limits: Limits;
  running: boolean;
  resident: number;
  executing: number;
  waiting: number;
  releasable: number;
  released: number;
};
const fields = Object.keys(ranges) as Field[];

export function CodexAcpSessions({ disabled, waitMs }: { disabled: boolean; waitMs: number }) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  if (!isTauri()) return null;
  return <>
    <button type="button" className="btn btn-secondary btn-sm" aria-haspopup="dialog"
      disabled={disabled} onClick={() => setOpen(true)}>
      <Layers size={14} />{t('codex.apiService.acpSessions.title')}
    </button>
    {open && createPortal(
      <CodexAcpSessionsDialog waitMs={waitMs} onClose={() => setOpen(false)} />, document.body,
    )}
  </>;
}

export function CodexAcpSessionsDialog({ waitMs, onClose }: { waitMs: number; onClose: () => void }) {
  const { t } = useTranslation();
  const titleId = useId();
  const [status, setStatus] = useState<Status | null>(null);
  const [readFailed, setReadFailed] = useState(false);
  const [draft, setDraft] = useState<Partial<Record<Field, string>>>({});
  const [action, setAction] = useState<Action | null>(null);
  const [feedback, setFeedback] = useState<{ message: string; error?: boolean }>();
  const [refreshing, setRefreshing] = useState(false);
  const revision = useRef(0);
  const writing = useRef(false);
  const reading = useRef(false);
  const dialog = useDialogControls(true, onClose, !action);
  useModalScrollLock(true);

  async function refresh(manual = false) {
    if (reading.current || writing.current) return;
    reading.current = true;
    const id = revision.current;
    if (manual) setRefreshing(true);
    try {
      const next = await invoke<Status>('get_codex_local_access_acp_status');
      if (id !== revision.current) return;
      setStatus(next);
      setReadFailed(false);
    } catch {
      if (id === revision.current) setReadFailed(true);
    } finally {
      if (id === revision.current) {
        reading.current = false;
        setRefreshing(false);
      }
    }
  }

  useEffect(() => {
    void refresh();
    const unsubscribe = subscribeVisibleInterval(() => void refresh(), 5_000);
    return () => {
      revision.current++;
      reading.current = false;
      unsubscribe();
    };
  }, []);

  const value = (key: Field) => draft[key] ?? String(status?.limits[key] ?? '');
  const invalid = (key: Field) => !/^\d+$/.test(value(key))
    || Number(value(key)) < ranges[key][0] || Number(value(key)) > ranges[key][1];
  const dirty = !!status && fields.some(key => Number(value(key)) !== status.limits[key]);
  const tooHigh = Number(value('maxConcurrent')) > Number(value('maxResident'));
  const validation = !status ? '' : fields.some(invalid) ? t('codex.apiService.largeUpload.invalid')
    : tooHigh ? t('codex.apiService.acpSessions.tooHigh') : '';
  const canSave = dirty && !validation && !readFailed && !action;
  const canRelease = status?.running && status.releasable > 0 && !readFailed && !action;

  async function apply(kind: Action) {
    if (writing.current || (kind === 'save' ? !canSave : !canRelease)) return;
    // An outstanding status read must not overwrite a newer write or a release.
    const id = ++revision.current;
    reading.current = false;
    writing.current = true;
    setRefreshing(false);
    setAction(kind);
    setFeedback(undefined);
    try {
      const next = kind === 'save'
        ? await invoke<Status>('update_codex_local_access_acp_limits', {
          limits: Object.fromEntries(fields.map(key => [key, Number(value(key))])),
        })
        : await invoke<Status>('release_codex_local_access_acp_idle');
      if (id !== revision.current) return;
      setStatus(next);
      if (kind === 'save') setDraft({});
      setFeedback({ message: kind === 'save' ? t('common.saved')
        : t('codex.apiService.acpSessions.released', { value: next.released }) });
    } catch {
      if (id === revision.current) setFeedback({
        error: true, message: kind === 'save' ? t('codex.apiService.largeUpload.saveFailed')
          : t('codex.apiService.acpSessions.releaseFailed'),
      });
    } finally {
      writing.current = false;
      if (id === revision.current) setAction(null);
    }
  }

  function field(key: Field, label: string, platform?: string) {
    const [min, max] = ranges[key];
    return <label className="form-group" key={key}>
      <span>{label} <small>{min}–{max}</small></span>
      <input name={key} type="number" min={min} max={max} step={1} required disabled={!!action}
        aria-label={platform ? `${platform} · ${label}` : label}
        aria-invalid={invalid(key) || (key === 'maxConcurrent' && tooHigh)}
        value={value(key)} onChange={e => {
          setDraft({ ...draft, [key]: e.target.value });
          setFeedback(undefined);
        }} />
    </label>;
  }

  function submit(e: FormEvent) {
    e.preventDefault();
    void apply('save');
  }

  return <div className="modal-overlay">
    <div className="modal codex-acp-dialog" {...dialog} aria-labelledby={titleId}>
      <div className="modal-header">
        <h2 id={titleId}>{t('codex.apiService.acpSessions.title')}</h2>
        <button type="button" className="modal-close" aria-label={t('common.close')} disabled={!!action} onClick={onClose}>
          <X size={18} />
        </button>
      </div>
      <div className="modal-body">
        <p>{t('codex.apiService.acpSessions.scope')}</p>
        {status?.running && !readFailed && (
          <dl className="codex-acp-metrics">
            <div><dt>{t('codex.apiService.acpSessions.resident')}</dt><dd>{status.resident} <span>/ {status.limits.maxResident}</span></dd></div>
            <div><dt>{t('codex.apiService.acpSessions.executing')}</dt><dd>{status.executing} <span>/ {status.limits.maxConcurrent}</span></dd></div>
            <div><dt>{t('codex.apiService.acpSessions.waiting')}</dt><dd>{status.waiting}</dd></div>
            <div><dt>{t('codex.apiService.acpSessions.releasable')}</dt><dd>{status.releasable}</dd></div>
          </dl>
        )}
        <div className="codex-acp-actions">
          {readFailed ? <span role="alert">{t('codex.apiService.acpSessions.loadFailed')}</span>
            : !status ? <span role="status">{t('common.loading')}</span>
              : !status.running && <span>{t('codex.apiService.acpSessions.stopped')}</span>}
          <button type="button" className="btn btn-secondary btn-sm" disabled={!!action || refreshing}
            onClick={() => void refresh(true)}>
            <RefreshCw size={14} className={refreshing ? 'spin' : undefined} />
            {readFailed ? t('common.retry') : t('common.refresh')}
          </button>
          {status?.running && !readFailed && <button type="button" className="btn btn-secondary btn-sm"
            disabled={!canRelease} onClick={() => void apply('release')}>
            {action === 'release' && <span className="loading-spinner small" />}
            {t('codex.apiService.acpSessions.release')}
          </button>}
        </div>
        {status && <form id={`${titleId}-form`} className="codex-acp-limits" onSubmit={submit}>
          <div className="codex-acp-pair">
            {field('maxResident', t('codex.apiService.acpSessions.maxResident'))}
            {field('maxConcurrent', t('codex.apiService.acpSessions.maxConcurrent'))}
          </div>
          {(['workbuddy', 'antigravity'] as const).map(id => {
            const name = id === 'workbuddy' ? 'WorkBuddy' : 'Antigravity';
            return <fieldset key={id}>
              <legend>{name}</legend>
              <div className="codex-acp-pair">
                {field(`${id}MaxConcurrent`, t('codex.apiService.acpSessions.platformMax'), name)}
                {field(`${id}IdleMinutes`, t('codex.apiService.acpSessions.idleMinutes'), name)}
              </div>
            </fieldset>;
          })}
          <p>{t('codex.apiService.acpSessions.hint')}</p>
          <p>{t('codex.apiService.acpSessions.reserve')}</p>
          <p>{t('codex.apiService.routing.accountConcurrencyWait')}: {waitMs / 1000}</p>
        </form>}
      </div>
      <div className="modal-footer">
        {validation ? <span role="alert">{validation}</span>
          : feedback && <span role={feedback.error ? 'alert' : 'status'}>{feedback.message}</span>}
        <button type="button" className="btn btn-secondary" disabled={!!action} onClick={onClose}>
          {dirty ? t('common.cancel') : t('common.close')}
        </button>
        <button type="submit" form={`${titleId}-form`} className="btn btn-primary" disabled={!canSave}>
          {action === 'save' ? t('common.saving') : t('common.save')}
        </button>
      </div>
    </div>
  </div>;
}
