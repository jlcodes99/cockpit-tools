import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { invoke } from '@tauri-apps/api/core';
import { Folder, TriangleAlert } from 'lucide-react';
import { ModalErrorMessage, useModalErrorState } from './ModalErrorMessage';
import { SettingsStorageDialog } from './SettingsStorageDialog';
import { formatStorageSize } from '../utils/storageSize';

interface OrphanDirectory {
  path: string;
  platform: string;
  bytes: number | null;
  sizeError?: string | null;
}

interface CleanupPreview {
  directories: OrphanDirectory[];
  skippedClients: string[];
}

interface CleanupResult {
  deleted: string[];
  failed: { path: string; error: string }[];
  freeSpaceChangeBytes: number | null;
  skippedClients: string[];
}

interface SettingsInstanceCleanupSectionProps {
  open: boolean;
  onClose: () => void;
  onCleanup: () => void;
}

export function SettingsInstanceCleanupSection({
  open, onClose, onCleanup,
}: SettingsInstanceCleanupSectionProps) {
  const { t, i18n } = useTranslation();
  const [directories, setDirectories] = useState<OrphanDirectory[] | null>(null);
  const [skippedClients, setSkippedClients] = useState<string[]>([]);
  const [busy, setBusy] = useState<'scan' | 'delete' | null>(null);
  const [confirming, setConfirming] = useState(false);
  const { message, scrollKey, clear, report } = useModalErrorState();
  const [deletion, setDeletion] = useState<{
    count: number;
    estimatedBytes: number;
    incomplete: boolean;
    freeSpaceChangeBytes: number | null;
  } | null>(null);
  const operation = useRef(false);
  const cancelConfirmButton = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (!open) setConfirming(false);
    else if (confirming) cancelConfirmButton.current?.focus();
  }, [open, confirming]);

  async function scan() {
    if (operation.current) return;
    operation.current = true;
    setBusy('scan');
    clear();
    setConfirming(false);
    setDeletion(null);
    setDirectories(null);
    setSkippedClients([]);
    try {
      const preview = await invoke<CleanupPreview>('scan_orphan_instance_dirs');
      setDirectories(preview.directories);
      setSkippedClients(preview.skippedClients);
    } catch (cause) {
      report(String(cause));
    } finally {
      operation.current = false;
      setBusy(null);
    }
  }

  async function remove() {
    if (operation.current || !confirming || !directories?.length) return;
    operation.current = true;
    setBusy('delete');
    clear();
    setDeletion(null);
    try {
      const result = await invoke<CleanupResult>('delete_orphan_instance_dirs', {
        paths: directories.map(({ path }) => path),
      });
      const deleted = new Set(result.deleted);
      const removed = directories.filter(({ path }) => deleted.has(path));
      setSkippedClients((clients) => [...new Set([...clients, ...result.skippedClients])].sort());
      setDirectories((current) => current?.filter(({ path }) => !deleted.has(path)) ?? null);
      setDeletion({
        count: result.deleted.length,
        estimatedBytes: removed.reduce((sum, item) => sum + (item.bytes ?? 0), 0),
        incomplete: removed.some((item) => item.bytes === null),
        freeSpaceChangeBytes: result.freeSpaceChangeBytes,
      });
      if (result.deleted.length) onCleanup();
      setConfirming(false);
      if (result.failed.length) {
        // Failed deletions may have moved data into a recoverable cleanup directory.
        // Require a fresh scan before retrying so we never submit stale paths.
        setDirectories(null);
        report(result.failed.map(({ path, error: detail }) => `${path}: ${detail}`).join('\n'));
      }
    } catch (cause) {
      report(String(cause));
    } finally {
      operation.current = false;
      setBusy(null);
    }
  }

  if (!open) return null;

  const knownSize = formatStorageSize(directories?.reduce((sum, item) => sum + (item.bytes ?? 0), 0) ?? 0, i18n.language);
  const size = directories?.some((item) => item.bytes === null) ? `≥ ${knownSize}` : knownSize;
  const groups = new Map<string, OrphanDirectory[]>();
  for (const directory of directories ?? []) {
    const group = groups.get(directory.platform);
    if (group) group.push(directory);
    else groups.set(directory.platform, [directory]);
  }

  return (
    <SettingsStorageDialog title={t('settings.instanceCleanup.title')} onClose={onClose}
      notice={confirming && (
        <p className="storage-management-warning" role="status">
          <TriangleAlert size={17} aria-hidden="true" />
          {t('settings.instanceCleanup.confirm')}
        </p>
      )}
      actions={
        <>
          <button type="button" className="btn btn-secondary" onClick={onClose}>{t('common.close')}</button>
          {confirming || busy === 'delete' ? (
            <>
              <button ref={cancelConfirmButton} type="button" className="btn btn-secondary" disabled={busy !== null}
                onClick={() => { setConfirming(false); clear(); }}>
                {t('settings.instanceCleanup.cancel')}
              </button>
              <button key="confirm-remove" type="button" className="btn btn-danger" disabled={busy !== null} onClick={() => void remove()}>
                {t(busy === 'delete' ? 'settings.instanceCleanup.removing' : 'settings.instanceCleanup.confirmRemove')}
              </button>
            </>
          ) : (
            <>
              <button type="button" className={directories?.length ? 'btn btn-secondary' : 'btn btn-primary'}
                disabled={busy !== null} onClick={() => void scan()}>
                {t(busy === 'scan' ? 'settings.instanceCleanup.scanning' : 'settings.instanceCleanup.scan')}
              </button>
              {!!directories?.length && (
                <button key="remove" type="button" className="btn btn-danger" onClick={() => { setConfirming(true); clear(); }}>
                  {t('settings.instanceCleanup.remove')}
                </button>
              )}
            </>
          )}
        </>
      }>
      <ModalErrorMessage message={message && `${t('settings.instanceCleanup.failed')}\n${message}`} scrollKey={scrollKey} />
      <p className="storage-management-description">{t('settings.instanceCleanup.description')}</p>
      <div className="storage-cleanup-status" role="status">
        {deletion && deletion.count > 0 && (
          <div className="storage-management-summary storage-cleanup-result">
            <strong>{t('settings.instanceCleanup.done', { count: deletion.count })}</strong>
            <span>{t('settings.storageOverview.deletedEstimate', {
              size: `${deletion.incomplete ? '≥ ' : ''}${formatStorageSize(deletion.estimatedBytes, i18n.language)}`,
            })}</span>
            {deletion.freeSpaceChangeBytes !== null && (
              <span>{t('settings.storageOverview.freeSpaceChange', {
                size: formatStorageSize(deletion.freeSpaceChangeBytes, i18n.language, true),
              })}</span>
            )}
          </div>
        )}
        {busy === 'scan' && <p className="storage-management-status">{t('settings.instanceCleanup.scanning')}</p>}
        {skippedClients.length > 0 && (
          <p className="storage-management-status storage-overview-scan-status">
            {t('settings.instanceCleanup.skippedClients', { clients: skippedClients.join(', ') })}
          </p>
        )}
        {directories !== null && (directories.length > 0 || skippedClients.length === 0) && (
          <p className={directories.length ? 'storage-cleanup-summary' : 'storage-management-status'}>
            {directories.length
              ? t('settings.instanceCleanup.summary', { count: directories.length, size })
              : t('settings.instanceCleanup.empty')}
          </p>
        )}
      </div>
      {groups.size > 0 && (
        <div className="storage-management-list">
          {Array.from(groups, ([platform, items]) => (
            <div className="storage-cleanup-group" key={platform}>
              <h3 title={platform}>{platform}</h3>
              <ul>
                {items.map((item) => (
                  <li key={item.path} className="storage-cleanup-directory">
                    <Folder className="storage-management-icon" size={17} aria-hidden="true" />
                    <span className="storage-management-identity">
                      <span className="storage-management-name" title={item.path} dir="auto">
                        {item.path.split(/[\\/]/).pop() || item.path}
                      </span>
                      <code className="storage-management-path" title={item.path} dir="auto">{item.path}</code>
                    </span>
                    <strong className="storage-management-size" title={item.sizeError ?? undefined}>
                      {item.bytes === null ? '—' : formatStorageSize(item.bytes, i18n.language)}
                    </strong>
                    {item.sizeError && <small className="storage-cleanup-size-error">{item.sizeError}</small>}
                  </li>
                ))}
              </ul>
            </div>
          ))}
        </div>
      )}
    </SettingsStorageDialog>
  );
}
