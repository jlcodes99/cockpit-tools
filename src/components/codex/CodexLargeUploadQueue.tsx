import { invoke, isTauri } from '@tauri-apps/api/core';
import { useEffect, useRef, useState, type FormEvent } from 'react';
import { useTranslation } from 'react-i18next';
import {
  isMainWindowContentVisible,
  subscribeMainWindowContentVisibility,
} from '../../utils/mainWindowContentVisibility';

const fields = [
  ['thresholdMib', 8, 128, 'MiB'],
  ['maxParallel', 1, 6, ''],
  ['waitSeconds', 30, 900, 's'],
  ['recoverySeconds', 30, 120, 's'],
] as const;

type Key = typeof fields[number][0];
type Settings = { enabled: boolean } & Record<Key, number>;
type Draft = { enabled: boolean } & Record<Key, string>;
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
  const [readFailed, setReadFailed] = useState(false);
  const [retry, setRetry] = useState(0);
  // Keep a complete edit snapshot separate from live counters and server settings.
  const [draft, setDraft] = useState<Draft | null>(null);
  const [saveState, setSaveState] = useState<'idle' | 'saving' | 'failed' | 'timeout' | 'saved'>('idle');
  const saving = saveState === 'saving';
  const revision = useRef(0);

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
        if (!next?.settings) throw new Error('Missing queue settings');
        if (visible()) {
          setStatus(next);
          setReadFailed(false);
        }
      } catch {
        if (visible()) setReadFailed(true);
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
  const valid = values && fields.every(([key, min, max]) =>
    /^\d+$/.test(values[key]) && Number(values[key]) >= min && Number(values[key]) <= max,
  );
  const dirty = draft && (!status || draft.enabled !== status.settings.enabled ||
    fields.some(([key]) => Number(draft[key]) !== status.settings[key]));

  function edit(next: Draft | null) {
    setDraft(next);
    setSaveState('idle');
  }

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!draft || !valid || !dirty || saving || !active) return;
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
      const next = await invoke<Status>('codex_large_upload_update', { settings });
      if (!next?.settings) throw new Error('Missing queue settings');
      setStatus(next);
      setReadFailed(false);
      setDraft(null);
      setSaveState('saved');
    } catch (error) {
      setSaveState(String(error) === 'large_upload_settings_timeout' ? 'timeout' : 'failed');
    } finally {
      setRetry(n => n + 1);
    }
  }

  return (
    <details ref={card} style={{
      marginTop: 16, paddingTop: 12, borderTop: '1px solid var(--codex-api-border)',
      minWidth: 0, overflowWrap: 'anywhere',
    }}>
      <summary style={{ cursor: 'pointer', fontSize: 13, color: 'var(--text-primary)' }}>
        <strong>{t('codex.apiService.largeUpload.title')}</strong>
        {status && !readFailed && (
          <strong style={{ marginInlineStart: 8, fontSize: 12, color: status.settings.enabled ? 'var(--primary)' : 'var(--text-muted)' }}>
            {status.settings.enabled ? t('common.enabled') : t('common.disabled')}
          </strong>
        )}
        <span className="codex-api-service-panel-desc" style={{ display: 'block', fontVariantNumeric: 'tabular-nums' }}>
          {readFailed ? t('codex.apiService.largeUpload.readFailed')
            : status ? t('codex.apiService.largeUpload.status', {
              preparing: status.preparing, active: status.active, waiting: status.waiting, limit: status.limit,
            }) : t('common.loading')}
        </span>
      </summary>
      {status && !readFailed && (
        <p className="codex-api-service-panel-desc" style={{ marginBlock: 8, fontVariantNumeric: 'tabular-nums' }}>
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
      <p className="codex-api-service-panel-desc" style={{ marginBlock: 10 }}>
        {t('codex.apiService.largeUpload.hint')}
      </p>
      {readFailed && (
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6, marginBlockEnd: 8 }}>
          <button type="button" className="btn btn-secondary btn-sm" disabled={saving} onClick={() => setRetry(n => n + 1)}>
            {t('common.retry')}
          </button>
          {!values && (
            <button type="button" className="btn btn-secondary btn-sm" onClick={() => edit(defaults)}>
              {t('codex.apiService.timeouts.resetDefaults')}
            </button>
          )}
        </div>
      )}
      {values && (
        <form className="codex-api-service-config-list" onSubmit={submit}>
          <label>
            <span>{t('common.enabled')}</span>
            <input type="checkbox" role="switch" disabled={saving} checked={values.enabled}
              onChange={e => edit({ ...values, enabled: e.target.checked })} />
          </label>
          {fields.map(([key, min, max, unit]) => (
            <label key={key} style={{ gridTemplateColumns: 'minmax(0, 1fr) minmax(72px, 0.65fr)' }}>
              <span>
                {fieldLabels[key]}
                <small className="codex-api-service-field-hint" style={{ display: 'block', fontWeight: 400 }}>
                  {min}–{max} {unit === 's' ? t('common.secondUnit') : unit}
                </small>
              </span>
              <input type="number" required min={min} max={max} step={1} disabled={saving}
                value={values[key]} onChange={e => edit({ ...values, [key]: e.target.value })} />
            </label>
          ))}
          <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6, alignItems: 'center' }}>
            <button type="submit" className="btn btn-primary btn-sm" disabled={!active || saving || !dirty || !valid}>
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
          {(saveState === 'failed' || saveState === 'timeout') && <span role="alert" style={{ color: 'var(--danger)', fontSize: 12 }}>
            {saveState === 'timeout' ? t('common.configSaveTimeout') : t('codex.apiService.largeUpload.saveFailed')}
          </span>}
          {saveState === 'saved' && <span role="status" className="codex-api-service-field-hint">
            {t('common.saved')}
          </span>}
        </form>
      )}
    </details>
  );
}
