import { invoke, isTauri } from '@tauri-apps/api/core';
import { useEffect, useRef, useState, type FormEvent } from 'react';
import { useTranslation } from 'react-i18next';
import {
  isMainWindowContentVisible,
  subscribeMainWindowContentVisibility,
} from '../../utils/mainWindowContentVisibility';

const fields = [
  ['thresholdMib', 8, 128, 'MiB'],
  ['maxParallel', 1, 15, ''],
  ['waitSeconds', 30, 900, 's'],
  ['recoverySeconds', 30, 120, 's'],
] as const;

type Key = typeof fields[number][0];
type Settings = { enabled: boolean } & Record<Key, number>;
type Draft = { enabled: boolean } & Record<Key, string>;

function validSettings(settings: Settings | null | undefined): settings is Settings {
  return typeof settings?.enabled === 'boolean' && fields.every(([key, min, max]) =>
    Number.isInteger(settings[key]) && settings[key] >= min && settings[key] <= max,
  );
}

function sameSettings(a: Settings, b: Settings) {
  return a.enabled === b.enabled && fields.every(([key]) => a[key] === b[key]);
}

function validValue(value: string, min: number, max: number) {
  return /^\d+$/.test(value) && Number(value) >= min && Number(value) <= max;
}

interface Status {
  settings: Settings;
  active: number;
  preparing: number;
  waiting: number;
  waitingBytes: number;
  waitingLimitBytes: number;
  waitingLimit: number;
  preOutputBytes: number;
  preOutputWatermark: number;
  rejected: number;
  limit: number;
  admitted: number;
  timedOut: number;
}

function toDraft(settings: Settings): Draft {
  return {
    enabled: settings.enabled,
    thresholdMib: String(settings.thresholdMib),
    maxParallel: String(settings.maxParallel),
    waitSeconds: String(settings.waitSeconds),
    recoverySeconds: String(settings.recoverySeconds),
  };
}

const defaults = toDraft({ enabled: false, thresholdMib: 20, maxParallel: 3, waitSeconds: 300, recoverySeconds: 60 });

export function CodexLargeUploadQueue({ active }: { active: boolean }) {
  const { t } = useTranslation();
  const fieldLabels = {
    thresholdMib: t('codex.apiService.largeUpload.thresholdMib'),
    maxParallel: t('codex.apiService.largeUpload.maxParallel'),
    waitSeconds: t('codex.apiService.largeUpload.waitSeconds'),
    recoverySeconds: t('codex.apiService.largeUpload.recoverySeconds'),
  };
  const card = useRef<HTMLDetailsElement>(null);
  const [status, setStatus] = useState<Status | null>(null);
  const [readFailure, setReadFailure] = useState<'invalid' | 'unavailable' | null>(null);
  const readFailed = readFailure !== null;
  const [retry, setRetry] = useState(0);
  // Keep a complete edit snapshot separate from live counters and server settings.
  const [draft, setDraft] = useState<Draft | null>(null);
  const [saveState, setSaveState] = useState<'idle' | 'saving' | 'failed' | 'timeout' | 'changed' | 'saved'>('idle');
  const saving = saveState === 'saving';
  const revision = useRef(0);
  const writing = useRef(false);
  const editBase = useRef<Settings | undefined>(undefined);
  const timedOutWrite = useRef<Settings | null>(null);

  useEffect(() => {
    if (!active || saving || !card.current || !isTauri()) return;
    let stopped = false;
    let inView = typeof IntersectionObserver === 'undefined';
    let pending = false;
    let timer: number | undefined;
    const version = revision.current;
    const visible = () => !stopped && version === revision.current && inView && isMainWindowContentVisible();

    async function refresh() {
      if (pending || !visible()) return;
      pending = true;
      try {
        const next = await invoke<Status>('codex_large_upload_status');
        if (!validSettings(next?.settings)) throw new Error('Invalid queue settings');
        if (visible()) {
          setStatus(next);
          setReadFailure(null);
          // A timed-out IPC write may finish later. Confirm it by reading, never by resending.
          if (timedOutWrite.current && sameSettings(timedOutWrite.current, next.settings)) {
            timedOutWrite.current = null;
            setDraft(null);
            setSaveState('saved');
          }
        }
      } catch (error) {
        if (visible()) {
          setReadFailure(String(error) === 'large_upload_settings_invalid' ? 'invalid' : 'unavailable');
        }
      } finally {
        pending = false;
        if (visible()) timer = window.setTimeout(refresh, 5_000);
      }
    }

    function syncVisibility() {
      window.clearTimeout(timer);
      if (visible()) void refresh();
    }
    const observer = inView ? null : new IntersectionObserver(([entry]) => {
      inView = entry.isIntersecting;
      syncVisibility();
    });
    observer?.observe(card.current);
    const unsubscribe = subscribeMainWindowContentVisibility(syncVisibility);
    syncVisibility();
    return () => {
      stopped = true;
      window.clearTimeout(timer);
      observer?.disconnect();
      unsubscribe();
    };
  }, [active, saving, retry]);

  if (!isTauri()) return null;
  const values = draft ?? (status ? toDraft(status.settings) : null);
  const valid = values && fields.every(([key, min, max]) => validValue(values[key], min, max));
  const dirty = draft && (!status || draft.enabled !== status.settings.enabled ||
    fields.some(([key]) => Number(draft[key]) !== status.settings[key]));
  const changed = saveState === 'changed'
    || !!(dirty && status && (!editBase.current || !sameSettings(editBase.current, status.settings)));
  // An explicit reset can recover unreadable settings. Never overwrite a known
  // configuration from a stale snapshot while refreshing it is failing.
  const canResetInvalid = !status && readFailure === 'invalid';
  const canSave = !!(active && valid && dirty && !changed && !saving && (!readFailed || canResetInvalid));

  function edit(next: Draft | null) {
    if (writing.current) return;
    if (!draft || !next) editBase.current = status ? { ...status.settings } : undefined;
    timedOutWrite.current = null;
    setDraft(next);
    setSaveState(state => next && state === 'changed' ? 'changed' : 'idle');
  }

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!draft || !canSave || writing.current) return;
    writing.current = true;
    timedOutWrite.current = null;
    // A status read that started before the save must never replace its result.
    revision.current++;
    setSaveState('saving');
    const settings: Settings = {
      enabled: draft.enabled,
      thresholdMib: Number(draft.thresholdMib),
      maxParallel: Number(draft.maxParallel),
      waitSeconds: Number(draft.waitSeconds),
      recoverySeconds: Number(draft.recoverySeconds),
    };
    try {
      // The backend checks the original snapshot under its write lock. No
      // snapshot exists only when explicitly resetting an unreadable file.
      const next = await invoke<Status>('codex_large_upload_update', {
        settings, expectedSettings: editBase.current ?? null,
        ...(canResetInvalid ? { repairInvalid: true } : {}),
      });
      if (!validSettings(next?.settings)) throw new Error('Invalid queue settings');
      setStatus(next);
      setReadFailure(null);
      if (!sameSettings(settings, next.settings)) throw new Error('Queue settings did not match');
      setDraft(null);
      setSaveState('saved');
    } catch (error) {
      const code = String(error);
      const timeout = code === 'large_upload_settings_timeout';
      const conflict = code === 'large_upload_settings_changed';
      if (timeout) timedOutWrite.current = settings;
      setSaveState(conflict ? 'changed' : timeout ? 'timeout' : 'failed');
    } finally {
      writing.current = false;
      setRetry(n => n + 1);
    }
  }

  const activity = readFailure === 'invalid' ? t('codex.apiService.largeUpload.invalidSettings')
    : readFailed ? t('codex.apiService.largeUpload.readFailed')
    : status ? <>
      {t('codex.apiService.largeUpload.limits', {
        max: status.settings.maxParallel, limit: status.settings.enabled ? status.limit : '—',
      })}
      <br />
      {t('codex.apiService.largeUpload.status', {
        preparing: status.preparing, active: status.active, waiting: status.waiting,
      })}
    </> : t('common.loading');

  return (
    <details ref={card} className="codex-large-upload">
      <summary>
        <strong>{t('codex.apiService.largeUpload.title')}</strong>
        {status && !readFailed && (
          <strong style={{ marginInlineStart: 8, color: status.settings.enabled ? 'var(--primary)' : 'var(--text-secondary)' }}>
            {status.settings.enabled ? t('common.enabled') : t('common.disabled')}
          </strong>
        )}
        <span className={status && !readFailed ? 'codex-large-upload-preview' : undefined}>
          {activity}
        </span>
      </summary>
      {readFailed && (
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6, marginBlockEnd: 8 }}>
          <button type="button" className="btn btn-secondary btn-sm" disabled={saving} onClick={() => setRetry(n => n + 1)}>
            {t('common.retry')}
          </button>
          {!values && canResetInvalid && (
            <button type="button" className="btn btn-secondary btn-sm" onClick={() => edit(defaults)}>
              {t('codex.apiService.timeouts.resetDefaults')}
            </button>
          )}
        </div>
      )}
      {values && (
        <form className="codex-api-service-config-list codex-api-service-routing-form" onSubmit={submit}>
          <label className="codex-large-upload-switch">
            <span>{t('common.enabled')}</span>
            <input type="checkbox" role="switch" disabled={saving} checked={values.enabled}
              onChange={e => edit({ ...values, enabled: e.target.checked })} />
            {status && !readFailed && <span className="codex-large-upload-activity">{activity}</span>}
          </label>
          {fields.map(([key, min, max, unit]) => (
            <label key={key}>
              <span>
                {fieldLabels[key]}
                <small className="codex-large-upload-range">
                  {min}–{max} {unit === 's' ? t('common.secondUnit') : unit}
                </small>
              </span>
              <input name={key} type="number" required min={min} max={max} step={1} disabled={saving}
                aria-invalid={!validValue(values[key], min, max)}
                value={values[key]} onChange={e => edit({ ...values, [key]: e.target.value })} />
            </label>
          ))}
          <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6, alignItems: 'center' }}>
            <button type="submit" className="btn btn-primary btn-sm" disabled={!canSave}>
              {saving ? t('common.saving') : t('common.save')}
            </button>
            <button type="button" className="btn btn-secondary btn-sm" disabled={saving} onClick={() => edit(defaults)}>
              {t('codex.apiService.timeouts.resetDefaults')}
            </button>
            {draft && <button type="button" className="btn btn-secondary btn-sm" disabled={saving} onClick={() => edit(null)}>
              {t('common.cancel')}
            </button>}
          </div>
          {!valid && <span role="alert" className="codex-api-service-field-hint">
            {t('codex.apiService.largeUpload.invalid')}
          </span>}
          {(changed || saveState === 'failed' || saveState === 'timeout') && <span role="alert" style={{ color: 'var(--danger)', fontSize: 12 }}>
            {changed ? t('codex.apiService.largeUpload.changed') :
              saveState === 'timeout' ? t('common.configSaveTimeout') : t('codex.apiService.largeUpload.saveFailed')}
          </span>}
          {saveState === 'saved' && <span role="status" className="codex-api-service-field-hint">
            {t('common.saved')}
          </span>}
        </form>
      )}
      {status && !readFailed && (
        <p className="codex-large-upload-stats">
          {status.settings.enabled && status.preparing + status.active > status.limit && (
            <>{t('codex.apiService.largeUpload.draining')}<br /></>
          )}
          {t('codex.apiService.largeUpload.budget', {
            slots: `${status.waiting}/${status.waitingLimit}`,
            size: `${Math.ceil(status.waitingBytes / 1048576)}/${status.waitingLimitBytes / 1048576} MiB`,
          })}
          <br />
          {status.waiting > 0 && status.preOutputBytes >= status.preOutputWatermark && (
            <>{t('codex.apiService.largeUpload.pressure')}<br /></>
          )}
          {t('codex.apiService.largeUpload.counts', {
            rejected: status.rejected, timedOut: status.timedOut,
          })}
        </p>
      )}
      <p className="codex-large-upload-hint">
        {t('codex.apiService.largeUpload.dynamicHint')}<br />
        {t('codex.apiService.largeUpload.hint').replace(/(。|\. +)(?!\p{Ll})/gu, end => end.trimEnd() + '\n')}
      </p>
    </details>
  );
}
