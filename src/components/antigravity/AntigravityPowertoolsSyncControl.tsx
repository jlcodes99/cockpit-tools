import { useState } from 'react';
import { RefreshCw } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { syncAgyPowertoolsAccounts } from '../../services/accountService';

export function AntigravityPowertoolsSyncControl({
  autoSync,
  onToggleAutoSync,
}: {
  autoSync: boolean;
  onToggleAutoSync: (enabled: boolean) => void;
}) {
  const { t } = useTranslation();
  const [syncing, setSyncing] = useState(false);
  const [statusMessage, setStatusMessage] = useState<string | null>(null);
  const [statusError, setStatusError] = useState(false);

  const title = t('antigravity.powertoolsSync.title', '与 agy-powertools 自动双向同步账号');
  const syncNowLabel = t('antigravity.powertoolsSync.syncNow', '立即同步');

  const handleSyncNow = async () => {
    setSyncing(true);
    setStatusError(false);
    setStatusMessage(null);
    try {
      const report = await syncAgyPowertoolsAccounts();
      if (report.skippedPendingSwitch) {
        setStatusMessage(
          t(
            'antigravity.powertoolsSync.pendingSwitch',
            'Powertools 正在切换账号，已跳过本次同步。',
          ),
        );
        return;
      }
      const imported = report.importedToCockpit + report.updatedInCockpit;
      const exported = report.exportedToPowertools + report.updatedInPowertools;
      setStatusMessage(
        t(
          'antigravity.powertoolsSync.syncedSummary',
          '同步完成：导入/更新 {{imported}} 个到 Cockpit，同步 {{exported}} 个到 Powertools。',
          { imported, exported },
        ),
      );
    } catch (error) {
      setStatusError(true);
      setStatusMessage(
        t('antigravity.powertoolsSync.syncFailed', '同步失败：{{error}}', {
          error: String(error),
        }),
      );
    } finally {
      setSyncing(false);
    }
  };

  return (
    <div className="settings-row">
      <div className="row-label">
        <div className="row-title">
          <RefreshCw size={15} aria-hidden="true" />
          <span>{title}</span>
        </div>
        <div className="row-desc">
          {t(
            'antigravity.powertoolsSync.description',
            '启用后在 Antigravity 桌面切号及后台轮询时双向同步 Cockpit Tools 与 agy-powertools 的可用账号及当前登录状态。',
          )}
        </div>
        {statusMessage && (
          <div className="row-desc" role={statusError ? 'alert' : 'status'}>
            {statusMessage}
          </div>
        )}
      </div>
      <div
        className="row-control"
        style={{ display: 'flex', gap: 8, alignItems: 'center' }}
      >
        <button
          type="button"
          className="btn btn-secondary"
          disabled={syncing}
          onClick={() => void handleSyncNow()}
        >
          <RefreshCw size={14} aria-hidden="true" />
          <span>{syncNowLabel}</span>
        </button>
        <label className="switch">
          <input
            type="checkbox"
            role="switch"
            aria-label={title}
            checked={autoSync}
            onChange={(event) => onToggleAutoSync(event.currentTarget.checked)}
          />
          <span className="slider" />
        </label>
      </div>
    </div>
  );
}
