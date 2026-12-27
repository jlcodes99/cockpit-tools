import { useId, useState, type KeyboardEvent } from 'react';
import { AlertCircle, Download, RefreshCw } from 'lucide-react';
import { DialogFrame } from '../../components/DialogFrame';
import { ReleaseMarkdown } from '../../components/ReleaseMarkdown';
import type { SettingsPageViewProps } from '../SettingsPageView';
import './SettingsReleaseHistoryDialog.css';

type HistoryProps = Pick<SettingsPageViewProps, 't' | 'releaseHistoryError' | 'releaseHistoryLoading' |
  'releaseHistoryItems' | 'handleOpenReleaseHistory' | 'handleCloseReleaseHistory' | 'handleDownloadReleaseVersion'>;

export function SettingsReleaseHistoryDialog({
  t, releaseHistoryError: error, releaseHistoryLoading: loading, releaseHistoryItems: items,
  handleOpenReleaseHistory: reload, handleCloseReleaseHistory: close, handleDownloadReleaseVersion: download,
}: HistoryProps) {
  const [index, setIndex] = useState(0);
  const selected = items[index];
  const panelId = useId();
  const label = t('settings.about.releaseHistoryTitle');

  function navigate(event: KeyboardEvent<HTMLDivElement>) {
    if (event.altKey || event.ctrlKey || event.metaKey || event.nativeEvent.isComposing) return;
    const last = items.length - 1;
    const next = event.key === 'ArrowDown' ? (index + 1) % items.length
      : event.key === 'ArrowUp' ? (index + last) % items.length
      : event.key === 'Home' ? 0 : event.key === 'End' ? last : null;
    if (next === null) return;
    event.preventDefault();
    setIndex(next);
    event.currentTarget.querySelectorAll<HTMLButtonElement>('[role="tab"]')[next]?.focus();
  }

  return (
    <div className="modal-overlay">
      <DialogFrame className="modal settings-release-history-modal" title={label} onClose={close}>
        <div className="modal-body settings-release-history-body">
          {loading ? (
            <p className="settings-release-history-state" role="status">
              <RefreshCw size={15} className="spin" />{t('settings.about.releaseHistoryLoading')}
            </p>
          ) : error ? (
            <div className="settings-release-history-state settings-release-history-error" role="alert">
              <AlertCircle size={16} aria-hidden />
              <span>{t('settings.about.releaseHistoryLoadFailed', { error })}</span>
              <button className="btn btn-secondary" type="button" onClick={reload}>{t('common.retry')}</button>
            </div>
          ) : selected ? (
            <div className="settings-release-history-layout">
              <div className="settings-release-history-tabs" role="tablist" aria-label={label}
                aria-orientation="vertical" onKeyDown={navigate}>
                {items.map((item, i) => (
                  <button key={item.version + '-' + item.date} id={panelId + '-' + i}
                    className="workspace-plain-btn settings-release-history-tab" type="button" role="tab"
                    aria-controls={panelId} aria-selected={i === index} tabIndex={i === index ? 0 : -1}
                    onClick={() => setIndex(i)}>
                    <span dir="ltr">v{item.version}</span>
                    {item.date && <time dir="ltr">{item.date}</time>}
                  </button>
                ))}
              </div>
              <article key={selected.version + '-' + selected.date} className="settings-release-history-item"
                id={panelId} aria-labelledby={panelId + '-' + index} role="tabpanel" tabIndex={0}>
                <h3 dir="ltr">v{selected.version}</h3>
                <ReleaseMarkdown markdown={selected.markdown} />
              </article>
            </div>
          ) : (
            <p className="settings-release-history-state" role="status">{t('settings.about.releaseHistoryEmpty')}</p>
          )}
        </div>
        <div className="modal-footer">
          {selected && !loading && !error && (
            <button className="workspace-plain-btn settings-release-history-download-btn" type="button"
              onClick={() => void download(selected.version)}>
              <Download size={15} />{t('settings.about.downloadThisVersion')}
            </button>
          )}
          <button className="btn btn-secondary" type="button" onClick={close}>{t('common.close')}</button>
        </div>
      </DialogFrame>
    </div>
  );
}
