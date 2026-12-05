import { useCallback, useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { ChevronRight } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { SettingsInstanceCleanupSection } from './SettingsInstanceCleanupSection';
import { formatStorageSize } from '../utils/storageSize';
import './SettingsStorageOverviewSection.css';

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
}

export function SettingsStorageOverviewSection() {
  const { t, i18n } = useTranslation();
  const [overview, setOverview] = useState<StorageOverview | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const requestPending = useRef(false);
  const refresh = useCallback(async () => {
    if (requestPending.current) return;
    requestPending.current = true;
    setBusy(true);
    setError('');
    try {
      const scanned = await invoke<StorageOverview | null>('refresh_storage_overview');
      if (scanned) setOverview(scanned);
    } catch (cause) {
      setError(String(cause));
    } finally {
      requestPending.current = false;
      setBusy(false);
    }
  }, []);

  useEffect(() => {
    let current = true;
    void invoke<StorageOverview | null>('read_cached_storage_overview')
      .then((cached) => {
        if (current && cached) setOverview((previous) => previous ?? cached);
      })
      .catch(() => {
        // A missing or damaged snapshot does not prevent a new scan.
      })
      .finally(() => {
        if (current) void refresh();
      });
    return () => { current = false; };
  }, [refresh]);

  const language = i18n.resolvedLanguage || i18n.language;
  const formatSize = (bytes: number, incomplete = false) =>
    `${incomplete ? '≥ ' : ''}${formatStorageSize(bytes, language)}`;
  const labels: Record<StorageKind, string> = {
    worktrees: t('settings.storageOverview.worktrees'),
    sessions: t('settings.storageOverview.sessions'),
    runtimes: t('settings.storageOverview.runtimes'),
    caches: t('settings.storageOverview.caches'),
    other: t('settings.storageOverview.other'),
  };

  return (
    <>
      <section className="storage-overview-section" aria-busy={busy}>
        <h2 className="group-title">{t('settings.storageOverview.title')}</h2>
        <div className="settings-group">
          <div className="settings-row storage-overview-header">
            <div className="row-label">
              <div className="row-title">{t('settings.storageOverview.estimated')}</div>
              {overview && (
                <div className="row-desc storage-overview-path" title={overview.rootPath}>{overview.rootPath}</div>
              )}
            </div>
            <div className="storage-overview-action">
              {overview && <strong>{formatSize(overview.estimatedBytes, overview.incomplete)}</strong>}
              <button type="button" className="btn btn-secondary" disabled={busy} onClick={() => void refresh()}>
                {t(busy ? 'settings.instanceCleanup.scanning' : 'common.refresh')}
              </button>
              {busy && (
                <button type="button" className="btn btn-secondary" onClick={() => {
                  void invoke('cancel_storage_overview_scan').catch((cause) => setError(String(cause)));
                }}>
                  {t('common.cancel')}
                </button>
              )}
            </div>
          </div>
          {overview && (
            <div className="storage-overview-content">
              <div className="storage-overview-meta" role="status">
                {overview.availableBytes !== null && (
                  <span>{t('settings.storageOverview.available', { size: formatSize(overview.availableBytes) })}</span>
                )}
                <time dateTime={new Date(overview.scannedAtMs).toISOString()}>
                  {t('settings.storageOverview.updated', {
                    date: new Intl.DateTimeFormat(language, { dateStyle: 'short', timeStyle: 'short' }).format(overview.scannedAtMs),
                  })}
                </time>
              </div>
              {overview.incomplete && <p className="storage-overview-feedback">{t('settings.storageOverview.partial')}</p>}
              <div className="storage-overview-locations">
                {overview.locations.map((location) => {
                  const name = location.platform
                    ? location.path.split(/[\\/]/).pop() || location.path
                    : t('settings.storageOverview.host');
                  const total = storageKinds.reduce((sum, kind) => sum + location.sizes[kind], 0);
                  return (
                    <details key={location.path} className="storage-overview-location">
                      <summary className="storage-overview-location-summary" title={location.path}>
                        <ChevronRight className="storage-overview-chevron" size={16} aria-hidden="true" />
                        <span className="storage-overview-identity">
                          {location.platform && <span className="storage-overview-platform">{location.platform}</span>}
                          <span className="storage-overview-name">{name}</span>
                        </span>
                        <strong>{formatSize(total, location.incomplete)}</strong>
                      </summary>
                      <dl className="storage-overview-breakdown">
                        {storageKinds.map((kind) => (
                          <div key={kind}>
                            <dt>{labels[kind]}</dt>
                            <dd>{formatSize(location.sizes[kind], location.incomplete)}</dd>
                          </div>
                        ))}
                      </dl>
                    </details>
                  );
                })}
              </div>
            </div>
          )}
          {error && (
            <div className="storage-overview-error" role="alert">
              <strong>{t('settings.instanceCleanup.failed')}</strong>
              <div>{error}</div>
            </div>
          )}
        </div>
      </section>
      <SettingsInstanceCleanupSection onCleanup={() => void refresh()} />
    </>
  );
}
