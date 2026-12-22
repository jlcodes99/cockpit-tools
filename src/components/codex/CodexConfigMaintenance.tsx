import { useCallback, useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { useTranslation } from 'react-i18next';
import { Radio, RotateCcw } from 'lucide-react';
import { startInstance, type CodexMaintenanceAction } from '../../services/codexInstanceService';
import './CodexConfigMaintenance.css';

interface Status {
  name: string;
  exists: boolean;
  provider: string | null;
  websocket: boolean | null;
  backupTime: number | null;
  cli: boolean;
}

interface Props {
  instanceId?: string;
  preview?: boolean;
  generalSettings?: boolean;
  disabled?: boolean;
  onChanged?: () => void;
}

const changeEvent = 'codex:config-maintenance';

export function CodexConfigMaintenance(props: Props) {
  return <MaintenanceRows key={props.instanceId ?? '__default__'} {...props} />;
}

function MaintenanceRows({ instanceId = '__default__', preview, generalSettings, disabled, onChanged }: Props) {
  const { t } = useTranslation();
  const [status, setStatus] = useState<Status>();
  const [pending, setPending] = useState<CodexMaintenanceAction>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [done, setDone] = useState(false);
  const request = useRef(0);
  const submitting = useRef(false);
  const alert = useRef<HTMLDivElement>(null);
  const load = useCallback(async () => {
    const id = ++request.current;
    try {
      const result = await invoke<Status>('codex_config_maintenance_status', { instanceId });
      if (id === request.current) setStatus(result);
    } catch (err) {
      if (id === request.current) {
        setStatus(undefined);
        setError(String(err));
      }
    }
  }, [instanceId]);

  useEffect(() => {
    const refresh = (event: Event) => {
      if ((event as CustomEvent).detail !== instanceId) return;
      setPending(undefined);
      void load();
    };
    void load();
    window.addEventListener(changeEvent, refresh);
    return () => {
      request.current++;
      window.removeEventListener(changeEvent, refresh);
    };
  }, [instanceId, load]);

  useEffect(() => {
    if (pending || error) alert.current?.scrollIntoView({ block: 'nearest' });
  }, [pending, error]);

  const select = (action: CodexMaintenanceAction) => {
    setError('');
    setDone(false);
    setPending(action);
  };

  const apply = async () => {
    if (!pending || submitting.current || disabled) return;
    submitting.current = true;
    setBusy(true);
    setError('');
    try {
      await startInstance(instanceId, { maintenance: pending });
      setDone(true);
    } catch (err) {
      const message = String(err).replace(/^Error:\s*/, '');
      setError(message === 'CODEX_HTTP_CONFLICT' ? t('codexRepair.conflict') :
        message === 'CODEX_CONFIG_CHANGED' ? t('codexRepair.changed') :
        message === 'CODEX_CONFIG_INVALID' ? t('codexRepair.invalid') : message);
    } finally {
      submitting.current = false;
      setBusy(false);
      setPending(undefined);
      window.dispatchEvent(new CustomEvent(changeEvent, { detail: instanceId }));
      onChanged?.();
    }
  };

  const name = instanceId === '__default__' ? t('instances.defaultName') : status?.name || instanceId;
  const locked = busy || disabled || !status;
  const row = preview ? 'codex-launch-preview-tool-row' : generalSettings ? 'settings-row codex-repair-settings' : 'codex-repair-row';
  const copy = preview ? 'codex-launch-preview-tool-copy' : 'codex-repair-copy';
  const action = typeof pending === 'string' ? pending : pending?.websocket.enabled ? 'enable' : 'disable';
  return (
    <>
      <section className={row}>
        {preview && <div className="codex-launch-preview-tool-icon"><Radio size={16} /></div>}
        <div className={copy}>
          <h3>{t('codexRepair.transport')}</h3>
          <p>{status?.websocket === null ? t('codexRepair.invalid') : t('codexRepair.hint')}</p>
          <div className="codex-repair-target" title={name}>{t('codexRepair.target', { name })}</div>
        </div>
        <label className={generalSettings ? 'switch' : 'qs-switch codex-repair-toggle'}>
          <input type="checkbox" role="switch" aria-label={t('codexRepair.transport')}
            checked={status?.websocket === true} disabled={locked || !status?.provider}
            onChange={e => status?.provider && select({ websocket: { provider: status.provider, enabled: e.target.checked } })} />
          <span className={generalSettings ? 'slider' : 'qs-switch-slider'} />
        </label>
      </section>
      <section className={row}>
        {preview && <div className="codex-launch-preview-tool-icon"><RotateCcw size={16} /></div>}
        <div className={copy}>
          <h3>{t('codexRepair.title')}</h3>
          <p>{t('codexRepair.description')}</p>
          {status?.backupTime != null && <p>{t('codexRepair.backup', { time: new Date(status.backupTime * 1000).toLocaleString() })}</p>}
        </div>
        <div className="codex-repair-actions">
          {status?.backupTime != null && <button type="button" className="btn btn-sm btn-outline" disabled={locked} onClick={() => select('undo')}>{t('codexRepair.undo')}</button>}
          <button type="button" className="btn btn-sm btn-outline" disabled={locked || !status?.exists} onClick={() => select('reset')}>{t('codexRepair.reset')}</button>
        </div>
      </section>
      {(pending || error || done) && <div ref={alert} className={generalSettings ? 'settings-row codex-repair-feedback codex-repair-settings' : 'codex-repair-feedback'} role={error ? 'alert' : 'status'}>
        {error && <span className="codex-repair-error">{error}</span>}
        {!status && error && <button type="button" className="btn btn-sm btn-outline" onClick={() => { setError(''); void load(); }}>{t('common.retry')}</button>}
        {done && t('codexRepair.saved')}
        {pending && <>
          <strong>{t('codexRepair.target', { name })} · {t('codexRepair.' + action)}</strong>
          <p>{t('codexRepair.' + action + 'Confirm')}</p>
          <div className="codex-repair-actions">
            <button type="button" className="btn btn-sm btn-secondary" disabled={busy} onClick={() => setPending(undefined)}>{t('common.cancel')}</button>
            <button type="button" className="btn btn-sm btn-primary" disabled={locked} onClick={() => void apply()}>
              {busy ? t('common.loading') : t(status?.cli ? 'codexRepair.prepare' : 'codexRepair.restart')}
            </button>
          </div>
        </>}
      </div>}
    </>
  );
}
