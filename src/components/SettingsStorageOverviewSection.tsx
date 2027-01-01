import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { ChevronRight, Folder, HardDrive } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { ModalErrorMessage, useModalErrorState } from './ModalErrorMessage';
import { SettingsAcpStorageSection } from './SettingsAcpStorageSection';
import { SettingsInstanceCleanupSection } from './SettingsInstanceCleanupSection';
import { SettingsStorageDialog } from './SettingsStorageDialog';
import { formatStorageSize } from '../utils/storageSize';

const overviewFreshMs = 5 * 60 * 1000;
const storageKinds = ['worktrees', 'sessions', 'runtimes', 'caches', 'other'] as const;
type StorageKind = (typeof storageKinds)[number];

interface StorageLocation {
  path: string;
  platform: string | null;
  sizes: Record<StorageKind, number>;
  incomplete: boolean;
}

interface StorageOverview {
  rootPath: string;
  scannedAtMs: number;
  availableBytes: number | null;
  estimatedBytes: number;
  incomplete: boolean;
  locations: StorageLocation[];
  runtimePackages?: { path: string; bytes: number; referenced: boolean }[];
}

export function SettingsStorageOverviewSection({ active }: { active: boolean }) {
  const { t, i18n } = useTranslation();
  const [overview, setOverview] = useState<StorageOverview | null>(null);
  const [busy, setBusy] = useState(false);
  const [dialog, setDialog] = useState<'overview' | 'cleanup' | 'acp' | null>(null);
  const { message, scrollKey, clear, report } = useModalErrorState();
  const requestPending = useRef(false);
  const refreshAfterCleanup = useRef(false);
  const refresh = useCallback(async (afterCleanup = false) => {
    if (requestPending.current) {
      if (afterCleanup) refreshAfterCleanup.current = true;
      return;
    }
    requestPending.current = true;
    setBusy(true);
    do {
      refreshAfterCleanup.current = false;
      clear();
      try {
        const scanned = await invoke<StorageOverview | null>('refresh_storage_overview');
        if (scanned) setOverview(scanned);
      } catch (cause) {
        report(String(cause));
      }
    } while (refreshAfterCleanup.current);
    requestPending.current = false;
    setBusy(false);
  }, [clear, report]);

  useEffect(() => {
    if (!active) return;
    let current = true;
    void invoke<StorageOverview | null>('read_cached_storage_overview')
      .then((cached) => {
        if (!current) return;
        if (cached) {
          setOverview((previous) => previous && previous.scannedAtMs > cached.scannedAtMs ? previous : cached);
          const age = Date.now() - cached.scannedAtMs;
          if (!cached.incomplete && age >= 0 && age < overviewFreshMs) return;
        }
        void refresh();
      })
      .catch(() => {
        // A missing or damaged snapshot does not prevent a new scan.
        if (current) void refresh();
      });
    return () => { current = false; };
  }, [active, refresh]);

  useEffect(() => {
    if (!active) setDialog(null);
  }, [active]);

  const language = i18n.resolvedLanguage || i18n.language;
  const formatSize = (bytes: number, incomplete = false) =>
    `${incomplete ? '≥ ' : ''}${formatStorageSize(bytes, language)}`;
  const estimate = overview ? formatSize(overview.estimatedBytes, overview.incomplete) : '—';
  // Host and instance locations are disjoint. Runtime packages are a detail
  // of those locations, so they must not be added to this total again.
  const distribution = useMemo(() => overview ? storageKinds.map(kind => ({
    kind,
    bytes: overview.locations.reduce((sum, location) => sum + location.sizes[kind], 0),
  })).filter(item => item.bytes > 0) : [], [overview]);
  const close = () => setDialog(null);
  const scanStatus = busy ? t('settings.instanceCleanup.scanning') : !overview && !message ? t('common.noData') : null;

  return (
    <section className="storage-overview-section">
      <h3 className="group-title" data-workspace-field="settings.storageOverview.title">
        <HardDrive size={17} aria-hidden />{t('settings.storageOverview.title')}
      </h3>
      <div className="settings-group">
        <div className="settings-row storage-management-entry settings-storage-usage">
          <div className="settings-storage-estimate">
            <strong role="status">{busy && !overview ? t('settings.instanceCleanup.scanning') : estimate}</strong>
            <span>{t('settings.storageOverview.estimated')}</span>
          </div>
          <div className="storage-management-entry-actions">
            <button type="button" className="btn btn-secondary" aria-haspopup="dialog" onClick={() => setDialog('overview')}>
              {t('common.detail')}
            </button>
          </div>
          {overview && distribution.length > 0 && (
            <div className="settings-storage-distribution">
              <div className="settings-storage-bar" aria-hidden="true">
                {distribution.map(({ kind, bytes }) =>
                  <span key={kind} data-kind={kind} style={{ flexGrow: bytes / overview.estimatedBytes }} />)}
              </div>
              <dl className="settings-storage-legend">
                {distribution.map(({ kind, bytes }) => (
                  <div key={kind} data-kind={kind}>
                    <dt>{t(`settings.storageOverview.${kind}`)}</dt>
                    <dd>{formatSize(bytes, overview.incomplete)}</dd>
                  </div>
                ))}
              </dl>
            </div>
          )}
          {overview?.incomplete && <p className="row-desc">{t('settings.storageOverview.partial')}</p>}
          {message && !dialog && <p className="settings-storage-error" role="alert">
            {message === 'STORAGE_SCAN_STALLED' ? t('settings.storageOverview.stalled') : message}
            <button type="button" className="btn btn-secondary" onClick={() => void refresh()}>{t('common.retry')}</button>
          </p>}
        </div>
        <div className="settings-row storage-management-entry">
          <span className="row-title" data-workspace-field="settings.instanceCleanup.title">{t('settings.instanceCleanup.title')}</span>
          <div className="storage-management-entry-actions">
            <button type="button" className="btn btn-secondary" aria-haspopup="dialog" onClick={() => setDialog('cleanup')}>
              {t('common.open')}
            </button>
          </div>
        </div>
        <div className="settings-row storage-management-entry">
          <span className="row-title">{t('settings.acpStorage.title')}</span>
          <div className="storage-management-entry-actions">
            <button type="button" className="btn btn-secondary" aria-haspopup="dialog" onClick={() => setDialog('acp')}>
              {t('common.open')}
            </button>
          </div>
        </div>
      </div>
      {active && dialog === 'overview' && (
        <SettingsStorageDialog title={t('settings.storageOverview.estimated')} onClose={close} actions={
          <>
            <button type="button" className="btn btn-secondary" onClick={close}>{t('common.close')}</button>
            {busy ? (
              <button type="button" className="btn btn-secondary" onClick={() => {
                clear();
                refreshAfterCleanup.current = false;
                void invoke('cancel_storage_overview_scan').catch((cause) => report(String(cause)));
              }}>
                {t('common.cancel')}
              </button>
            ) : (
              <button type="button" className="btn btn-primary" onClick={() => void refresh()}>{t('common.refresh')}</button>
            )}
          </>
        }>
          <ModalErrorMessage message={message === 'STORAGE_SCAN_STALLED' ? t('settings.storageOverview.stalled') : message} scrollKey={scrollKey} />
          {scanStatus && <p className="storage-management-status storage-overview-scan-status" role="status">{scanStatus}</p>}
          {overview && (
            <>
              <div className="storage-management-summary">
                <div className="storage-overview-total">
                  <strong className="storage-management-size">{estimate}</strong>
                  <code className="storage-management-path" title={overview.rootPath} dir="auto">{overview.rootPath}</code>
                </div>
                <div className="storage-overview-meta">
                  {overview.availableBytes !== null && (
                    <span>{t('settings.storageOverview.available', { size: formatSize(overview.availableBytes) })}</span>
                  )}
                  <time dateTime={new Date(overview.scannedAtMs).toISOString()}>
                    {t('settings.storageOverview.updated', {
                      date: new Intl.DateTimeFormat(language, { dateStyle: 'short', timeStyle: 'short' }).format(overview.scannedAtMs),
                    })}
                  </time>
                </div>
              </div>
              {overview.incomplete && <p className="storage-management-description">{t('settings.storageOverview.partial')}</p>}
              {!!overview.runtimePackages?.length && (
                <details className="storage-overview-location">
                  <summary className="storage-overview-location-summary">
                    <ChevronRight className="storage-overview-chevron" size={15} aria-hidden="true" />
                    <Folder className="storage-management-icon" size={17} aria-hidden="true" />
                    <span className="storage-management-name" title={t('settings.storageOverview.runtimeIncluded')}>
                      {t('settings.storageOverview.runtimeIncluded')}
                    </span>
                    <strong className="storage-management-size">{overview.runtimePackages.length}</strong>
                  </summary>
                  <div className="storage-overview-children">
                    {overview.runtimePackages.map((item) => (
                      <div key={item.path} className="storage-overview-package">
                        <code className="storage-management-path" title={item.path} dir="auto">{item.path}</code>
                        <span className="storage-management-meta" title={t(item.referenced
                          ? 'settings.storageOverview.referenced' : 'settings.storageOverview.unconfirmed')}>
                          {t(item.referenced ? 'settings.storageOverview.referenced' : 'settings.storageOverview.unconfirmed')}
                        </span>
                        <strong className="storage-management-size">{formatSize(item.bytes, overview.incomplete)}</strong>
                      </div>
                    ))}
                  </div>
                </details>
              )}
              <div className="storage-management-list">
                {overview.locations.map((location) => {
                  const name = location.platform
                    ? location.path.split(/[\\/]/).pop() || location.path
                    : t('settings.storageOverview.host');
                  const total = storageKinds.reduce((sum, kind) => sum + location.sizes[kind], 0);
                  const Icon = location.platform ? Folder : HardDrive;
                  return (
                    <details key={location.path} className="storage-overview-location">
                      <summary className="storage-overview-location-summary" tabIndex={0}>
                        <ChevronRight className="storage-overview-chevron" size={15} aria-hidden="true" />
                        <Icon className="storage-management-icon" size={17} aria-hidden="true" />
                        <span className="storage-management-identity">
                          <span className="storage-management-name" title={location.path}>{name}</span>
                          {location.platform && <span className="storage-management-meta" title={location.platform}>{location.platform}</span>}
                        </span>
                        <strong className="storage-management-size">{formatSize(total, location.incomplete)}</strong>
                      </summary>
                      <div className="storage-overview-children">
                        <code className="storage-management-path" title={location.path} dir="auto">{location.path}</code>
                        <dl className="storage-overview-breakdown">
                          {storageKinds.map((kind) => (
                            <div key={kind}>
                              <dt>{t(`settings.storageOverview.${kind}`)}</dt>
                              <dd className="storage-management-size">{formatSize(location.sizes[kind], location.incomplete)}</dd>
                            </div>
                          ))}
                        </dl>
                      </div>
                    </details>
                  );
                })}
              </div>
            </>
          )}
        </SettingsStorageDialog>
      )}
      <SettingsAcpStorageSection open={active && dialog === 'acp'} onClose={close} onCleanup={() => void refresh(true)} />
      <SettingsInstanceCleanupSection open={active && dialog === 'cleanup'} onClose={close} onCleanup={() => void refresh(true)} />
    </section>
  );
}
