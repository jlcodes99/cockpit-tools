import { useCallback, useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { confirm, message } from '@tauri-apps/plugin-dialog';
import { useTranslation } from 'react-i18next';
import { useGlobalModal } from '../../hooks/useGlobalModal';
import { Radio, Trash2 } from 'lucide-react';
import './CodexConfigMaintenance.css';

interface Status {
  name: string;
  exists: boolean;
  provider: string | null;
  websocket: boolean | null;
  backupTime: number | null;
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
  const { showModal, closeModal } = useGlobalModal();
  const [status, setStatus] = useState<Status>();
  const [opening, setOpening] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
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
    if (error) alert.current?.scrollIntoView({ block: 'nearest' });
  }, [error]);

  const name = instanceId === '__default__' ? t('instances.defaultName') : status?.name || instanceId;
  const apply = async (action: 'delete' | 'undo' | { provider: string; enabled: boolean }) => {
    if (submitting.current || disabled) return;
    submitting.current = true;
    setBusy(true);
    setError('');
    let attempted = false;
    try {
      if (typeof action === 'string') {
        if (action === 'undo') {
          const accepted = await confirm([t('codexRepair.target', { name }), t('codexRepair.undoConfirm')].join('\n\n'), {
            title: t('codexRepair.undo'),
            kind: 'warning',
            okLabel: t('codexRepair.undo'),
            cancelLabel: t('common.cancel'),
          });
          if (!accepted) return;
        }
        attempted = true;
        await invoke('codex_apply_config_maintenance', { instanceId, action });
      } else {
        attempted = true;
        await invoke('codex_save_websocket_transport', { instanceId, ...action });
        setStatus(current => current && { ...current, websocket: action.enabled });
      }
      onChanged?.();
      const notice = action === 'delete' ? 'codexRepair.deletedNotice' : action === 'undo' ? 'codexRepair.configNotice' : 'codexRepair.restartNotice';
      await message(t(notice, { action: t('codex.launchPreview.switchAndStart') }), {
        title: t(typeof action === 'string' ? 'common.success' : 'common.saved'),
        buttons: { ok: t('common.gotIt') },
      });
    } catch (err) {
      const reason = String(err).replace(/^Error:\s*/, '');
      setError(reason === 'CODEX_HTTP_CONFLICT' ? t('codexRepair.conflict') :
        reason === 'CODEX_CONFIG_CHANGED' ? t('codexRepair.changed') :
        reason === 'CODEX_CONFIG_INVALID' ? t('codexRepair.invalid') : reason);
    } finally {
      submitting.current = false;
      setBusy(false);
      if (attempted) window.dispatchEvent(new CustomEvent(changeEvent, { detail: instanceId }));
    }
  };

  const confirmDelete = () => {
    showModal({
      title: t('codexRepair.deleteTitle'),
      description: [t('codexRepair.target', { name }), t('codexRepair.deleteConfirm'), t('codexRepair.description')].join('\n\n'),
      actions: [
        { label: t('common.cancel'), variant: 'secondary' },
        {
          label: t('common.confirmDelete'),
          variant: 'danger',
          autoClose: false,
          onClick: () => {
            closeModal();
            void apply('delete');
          },
        },
      ],
    });
  };

  const openFolder = async () => {
    if (opening || disabled) return;
    setOpening(true);
    setError('');
    try {
      await invoke('codex_open_instance_config_dir', { instanceId });
    } catch (err) {
      setError(t('error.fileCorrupted.openFolderFailed', { error: String(err) }));
    } finally {
      setOpening(false);
    }
  };

  const locked = busy || disabled || !status;
  const row = preview ? 'codex-launch-preview-tool-row' : generalSettings ? 'settings-row codex-repair-settings' : 'codex-repair-row';
  const copy = preview ? 'codex-launch-preview-tool-copy' : 'codex-repair-copy';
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
            onChange={e => status?.provider && void apply({ provider: status.provider, enabled: e.target.checked })} />
          <span className={generalSettings ? 'slider' : 'qs-switch-slider'} />
        </label>
      </section>
      <section className={row}>
        {preview && <div className="codex-launch-preview-tool-icon"><Trash2 size={16} /></div>}
        <div className={copy}>
          <h3>{t('codexRepair.delete')}</h3>
          <p>{t('codexRepair.description')}</p>
          {status?.backupTime != null && <p>{t('codexRepair.backup', { time: new Date(status.backupTime * 1000).toLocaleString() })}</p>}
        </div>
        <div className="codex-repair-actions">
          {status?.backupTime != null && <button type="button" className="btn btn-sm btn-outline" disabled={locked} onClick={() => void apply('undo')}>{t('codexRepair.undo')}</button>}
          <button type="button" className="btn btn-sm btn-outline" disabled={opening || disabled} onClick={() => void openFolder()}>
            {opening ? t('common.loading') : t('instances.actions.openFolder')}
          </button>
          <button type="button" className="btn btn-sm btn-outline" disabled={locked || !status?.exists} onClick={confirmDelete}>{t('codexRepair.delete')}</button>
        </div>
      </section>
      {Boolean(error) && <div ref={alert} className={generalSettings ? 'settings-row codex-repair-feedback codex-repair-settings' : 'codex-repair-feedback'} role="alert">
        <span className="codex-repair-error">{error}</span>
        {!status && <button type="button" className="btn btn-sm btn-outline" onClick={() => { setError(''); void load(); }}>{t('common.retry')}</button>}
      </div>}
    </>
  );
}
