import { useCallback, useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { TriangleAlert } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { formatStorageSize } from '../utils/storageSize';
import { ModalErrorMessage, useModalErrorState } from './ModalErrorMessage';
import { SettingsStorageDialog } from './SettingsStorageDialog';

interface Preview {
  id: string;
  totalBytes: number;
  activeBytes: number;
  runtimeBytes: number;
  recoveryBytes: number;
  more: boolean;
}

interface Result {
  bytes: number;
  skipped: boolean;
}

interface Props {
  open: boolean;
  onClose: () => void;
  onCleanup: () => void;
}

export function SettingsAcpStorageSection({ open, onClose, onCleanup }: Props) {
  const { t, i18n } = useTranslation();
  const [preview, setPreview] = useState<Preview | null>(null);
  const [result, setResult] = useState<Result | null>(null);
  const [confirm, setConfirm] = useState<'runtime' | 'all' | null>(null);
  const [busy, setBusy] = useState<'scan' | 'delete' | null>(null);
  const operation = useRef(false);
  const cancel = useRef<HTMLButtonElement>(null);
  const { message, scrollKey, report, clear } = useModalErrorState();
  const format = (bytes: number) => formatStorageSize(bytes, i18n.resolvedLanguage || i18n.language);

  const scan = useCallback(async () => {
    if (operation.current) return;
    operation.current = true;
    setBusy('scan');
    setConfirm(null);
    setPreview(null);
    setResult(null);
    clear();
    try {
      setPreview(await invoke<Preview>('scan_acp_storage'));
    } catch (cause) {
      if (String(cause) !== 'ACP_SCAN_CANCELLED') report(String(cause));
    } finally {
      operation.current = false;
      setBusy(null);
    }
  }, [clear, report]);

  useEffect(() => {
    if (open) void scan();
    else setConfirm(null);
  }, [open, scan]);

  useEffect(() => {
    if (confirm) cancel.current?.focus();
  }, [confirm]);

  async function remove() {
    if (!preview || !confirm || operation.current) return;
    operation.current = true;
    setBusy('delete');
    clear();
    try {
      setResult(await invoke<Result>('clear_acp_storage', {
        previewId: preview.id,
        includeRecovery: confirm === 'all',
      }));
    } catch (cause) {
      report(String(cause));
    } finally {
      // A partially retired profile or a new lease invalidates this preview.
      setPreview(null);
      setConfirm(null);
      operation.current = false;
      setBusy(null);
      onCleanup();
    }
  }

  if (!open) return null;
  const error = message === 'STORAGE_SCAN_STALLED' ? t('settings.storageOverview.stalled')
    : message === 'ACP_STORAGE_BUSY' ? t('common.dataQueryBusy')
    : message === 'ACP_PREVIEW_EXPIRED' ? t('settings.acpStorage.skipped')
    : message && `${t('settings.instanceCleanup.failed')}\n${message}`;

  return (
    <SettingsStorageDialog title={t('settings.acpStorage.title')} onClose={onClose}
      notice={confirm && preview && (
        <p className="storage-management-warning" role="status">
          <TriangleAlert size={17} aria-hidden="true" />
          {confirm === 'all'
            ? t('settings.acpStorage.confirmAll', { size: format(preview.runtimeBytes + preview.recoveryBytes) })
            : t('settings.acpStorage.confirmRuntime', { size: format(preview.runtimeBytes) })}
        </p>
      )}
      actions={
        <>
          <button type="button" className="btn btn-secondary" onClick={onClose}>{t('common.close')}</button>
          {busy === 'scan' ? (
            <button type="button" className="btn btn-secondary" onClick={() => {
              void invoke('cancel_acp_storage_scan').catch((cause) => report(String(cause)));
            }}>{t('common.cancel')}</button>
          ) : confirm || busy === 'delete' ? (
            <>
              <button type="button" ref={cancel} className="btn btn-secondary" disabled={!!busy}
                onClick={() => { clear(); setConfirm(null); }}>{t('common.cancel')}</button>
              <button type="button" className="btn btn-danger" disabled={!!busy} onClick={() => void remove()}>
                {t(busy ? 'settings.instanceCleanup.removing' : 'settings.instanceCleanup.confirmRemove')}
              </button>
            </>
          ) : (
            <button type="button" className="btn btn-secondary" onClick={() => void scan()}>{t('common.refresh')}</button>
          )}
        </>
      }>
      <ModalErrorMessage message={error} scrollKey={scrollKey} />
      {busy === 'scan' && (
        <p className="storage-management-status storage-overview-scan-status" role="status">{t('settings.instanceCleanup.scanning')}</p>
      )}
      {result && (
        <div className="storage-management-summary storage-cleanup-result" role="status">
          <strong>{t('settings.storageOverview.deletedEstimate', { size: format(result.bytes) })}</strong>
          {result.skipped && <span>{t('settings.acpStorage.skipped')}</span>}
        </div>
      )}
      {preview && (
        <div className="storage-management-summary">
          <dl className="storage-overview-breakdown">
            <div><dt>{t('settings.storageOverview.estimated')}</dt><dd className="storage-management-size">{format(preview.totalBytes)}</dd></div>
            <div><dt>{t('settings.acpStorage.active')}</dt><dd className="storage-management-size">{format(preview.activeBytes)}</dd></div>
            <div><dt>{t('settings.acpStorage.runtime')}</dt><dd className="storage-management-size">{format(preview.runtimeBytes)}</dd></div>
            <div><dt>{t('settings.acpStorage.recovery')}</dt><dd className="storage-management-size">{format(preview.recoveryBytes)}</dd></div>
          </dl>
          {preview.more && <span className="storage-management-description">{t('settings.acpStorage.more')}</span>}
        </div>
      )}
      <p className="storage-management-description">{t('settings.acpStorage.description')}</p>
      {preview && !confirm && !busy && (preview.runtimeBytes > 0 || preview.recoveryBytes > 0) && (
        <div className="storage-management-actions">
          {preview.runtimeBytes > 0 && (
            <button type="button" className="btn btn-secondary" onClick={() => setConfirm('runtime')}>
              {t('settings.acpStorage.clearRuntime')}
            </button>
          )}
          {preview.recoveryBytes > 0 && (
            <button type="button" className="btn btn-secondary" onClick={() => setConfirm('all')}>
              {t('settings.acpStorage.clearAll')}
            </button>
          )}
        </div>
      )}
    </SettingsStorageDialog>
  );
}
