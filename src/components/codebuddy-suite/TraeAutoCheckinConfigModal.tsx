import { AutoCheckinLogHeader } from './AutoCheckinLogHeader';
import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { LOCAL_HISTORY_TIMEOUT, useLocalHistory } from '../../hooks/useLocalHistory';
import {
  X,
  Clock,
  AlertCircle,
  Settings,
  History,
  Trash2,
  Play,
  Loader2,
} from 'lucide-react';
import { useEscCloseTopmost } from '../../hooks/useEscClose';
import { useModalFocusTrap } from '../../hooks/useModalFocusTrap';
import {
  TraeAutoCheckinConfig,
  parseTimeToMinutes,
  getTraeAutoCheckinLogsAsync,
  clearTraeAutoCheckinLogsAsync,
  runTraeAutoCheckinCycleIfNeeded,
  TRAE_AUTO_CHECKIN_LOGS_CHANGED_EVENT,
} from '../../services/traeAutoCheckinService';
import { Switch } from '../ui/Switch';
import {
  isPrivacyModeEnabledByDefault,
  maskSensitiveValue,
  PRIVACY_MODE_CHANGED_EVENT,
} from '../../utils/privacy';

interface TraeAutoCheckinConfigModalProps {
  config: TraeAutoCheckinConfig;
  onSave: (newConfig: TraeAutoCheckinConfig) => void | Promise<void>;
  onClose: () => void;
}

export function TraeAutoCheckinConfigModal({
  config,
  onSave,
  onClose,
}: TraeAutoCheckinConfigModalProps) {
  const { t } = useTranslation();
  const dialogRef = useRef<HTMLDivElement>(null);
  useEscCloseTopmost(true, onClose, dialogRef);
  useModalFocusTrap(dialogRef, true);

  const [activeTab, setActiveTab] = useState<'settings' | 'history'>('settings');
  const [enabled, setEnabled] = useState(config.enabled);
  const [startTime, setStartTime] = useState(config.startTime || '06:00');
  const [endTime, setEndTime] = useState(config.endTime || '12:00');
  const [error, setError] = useState<string | null>(null);

  const {
    records: logs, loading: logsLoading, error: logsError, migrationPending, refresh: refreshLogs, cleared: clearVisibleLogs,
  } = useLocalHistory(getTraeAutoCheckinLogsAsync, TRAE_AUTO_CHECKIN_LOGS_CHANGED_EVENT);
  const [saving, setSaving] = useState(false);
  const [privacyMode, setPrivacyMode] = useState(isPrivacyModeEnabledByDefault);

  useEffect(() => {
    const syncPrivacy = () => setPrivacyMode(isPrivacyModeEnabledByDefault());
    window.addEventListener(PRIVACY_MODE_CHANGED_EVENT, syncPrivacy);
    return () => window.removeEventListener(PRIVACY_MODE_CHANGED_EVENT, syncPrivacy);
  }, []);
  const [manualTesting, setManualTesting] = useState(false);
  const [expandedLogIds, setExpandedLogIds] = useState<Record<string, boolean>>({});

  const handleSave = async () => {
    const startMin = parseTimeToMinutes(startTime);
    const endMin = parseTimeToMinutes(endTime);

    if (startMin > endMin) {
      setError(t('workbuddy.checkin.timeRangeError', '开始时间不能晚于结束时间'));
      return;
    }

    setSaving(true);
    setError(null);
    try {
      await onSave({
        ...config,
        enabled,
        startTime,
        endTime,
        accountSchedules: undefined,
      });
      onClose();
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      setError(
        t('common.shared.checkin.saveFailed', '自动签到设置保存失败：{{message}}', { message }),
      );
    } finally {
      setSaving(false);
    }
  };

  const handleManualTest = async () => {
    setManualTesting(true);
    setError(null);
    try {
      const result = await runTraeAutoCheckinCycleIfNeeded(true);
      refreshLogs();
      if (result === 'retry') {
        setError(
          t(
            'common.shared.checkin.manualTestPartialFailure',
            '部分账号签到失败，请查看记录；后台稍后会自动重试。',
          ),
        );
      } else if (result === 'waiting') {
        setError(
          t('common.shared.checkin.manualTestAlreadyRunning', '自动签到任务正在执行，请稍后查看记录。'),
        );
      }
    } catch (err) {
      console.warn('[TraeAutoCheckin] 手动测试自动签到异常:', err);
      const message = err instanceof Error ? err.message : String(err);
      setError(
        t('common.shared.checkin.manualTestFailed', '测试执行失败：{{message}}', { message }),
      );
    } finally {
      setManualTesting(false);
    }
  };

  const handleClearLogs = async () => {
    setError(null);
    try {
      await clearTraeAutoCheckinLogsAsync();
      clearVisibleLogs();
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      setError(t('common.shared.checkin.clearLogsFailed', '清空签到记录失败：{{message}}', { message }));
    }
  };

  const toggleExpand = (logId: string) => {
    setExpandedLogIds((prev) => ({
      ...prev,
      [logId]: !prev[logId],
    }));
  };

  return (
    <div className="modal-overlay auto-checkin-config-overlay">
      <div
        ref={dialogRef}
        role="dialog"
        aria-modal="true"
        aria-label={t('common.shared.checkin.tabSettings')}
        tabIndex={-1}
        className="modal-content auto-checkin-config-modal"
      >
        <div className="modal-header auto-checkin-modal-header">
          <div className="auto-checkin-tabs-nav">
            <button
              className={`auto-checkin-tab-item ${activeTab === 'settings' ? 'active' : ''}`}
              aria-current={activeTab === 'settings' ? 'page' : undefined}
              onClick={() => setActiveTab('settings')}
            >
              <Settings size={14} />
              {t('common.shared.checkin.tabSettings', '自动签到设置')}
            </button>
            <button
              className={`auto-checkin-tab-item ${activeTab === 'history' ? 'active' : ''}`}
              aria-current={activeTab === 'history' ? 'page' : undefined}
              onClick={() => setActiveTab('history')}
            >
              <History size={14} />
              {t('common.shared.checkin.tabHistory', '自动签到记录')}
              {logs.length > 0 && <span className="tab-count-badge">{logs.length}</span>}
            </button>
          </div>

          <button aria-label={t('common.close')} className="modal-close" onClick={onClose}>
            <X size={18} />
          </button>
        </div>

        <div className="modal-body auto-checkin-config-body">
          {activeTab === 'settings' ? (
            <>
              <div className="config-form-item toggle-item">
                <div className="toggle-label">
                  <span className="label-title">
                    {t('workbuddy.checkin.enableAutoCheckin', '开启自动签到')}
                  </span>
                  <span className="label-desc">
                    {t(
                      'workbuddy.checkin.enableAutoCheckinDesc',
                      '每天在指定时间段内完成自动签到',
                    )}
                  </span>
                </div>
                <Switch checked={enabled} onChange={(e) => setEnabled(e.target.checked)} />
              </div>

              <div className={`config-form-section ${!enabled ? 'disabled' : ''}`}>
                <h3 className="section-title">
                  {t('workbuddy.checkin.randomTimeRange', '签到时间段')}
                </h3>

                <div className="time-range-inputs">
                  <div className="time-input-group">
                    <label>{t('workbuddy.checkin.startTime', '开始时间')}</label>
                    <input
                      type="time"
                      value={startTime}
                      onChange={(e) => {
                        setStartTime(e.target.value);
                        setError(null);
                      }}
                      disabled={!enabled}
                    />
                  </div>

                  <span className="time-separator">{t('common.to', '至')}</span>

                  <div className="time-input-group">
                    <label>{t('workbuddy.checkin.endTime', '结束时间')}</label>
                    <input
                      type="time"
                      value={endTime}
                      onChange={(e) => {
                        setEndTime(e.target.value);
                        setError(null);
                      }}
                      disabled={!enabled}
                    />
                  </div>
                </div>

                <p className="section-hint">
                  {t(
                    'workbuddy.checkin.timeRangeHint',
                    '应用运行期间将在该时间段内自动完成签到并记录结果。',
                  )}
                </p>
              </div>
            </>
          ) : (
            <div className="auto-checkin-history-container">
              <div className="history-toolbar">
                <span className="history-hint">
                  {!logsLoading && !migrationPending && !logsError && t(
                    'common.shared.checkin.historyRangeHint',
                    '仅保留近 30 天的自动签到记录（共 {{count}} 条）',
                    { count: logs.length },
                  )}
                </span>
                <div className="history-toolbar-actions">
                  <button
                    className="btn btn-secondary btn-xs"
                    onClick={() => void handleManualTest()}
                    disabled={manualTesting}
                    title={t('common.shared.checkin.manualTest', '测试触发一次自动签到')}
                  >
                    {manualTesting ? (
                      <Loader2 size={12} className="animate-spin" />
                    ) : (
                      <Play size={12} />
                    )}
                    {t('common.shared.checkin.manualTest', '测试执行')}
                  </button>
                  {logs.length > 0 && (
                    <button
                      className="btn btn-secondary btn-xs"
                      onClick={handleClearLogs}
                      title={t('common.shared.checkin.clearLogs', '清空记录')}
                    >
                      <Trash2 size={12} />
                      {t('common.shared.checkin.clearLogs', '清空')}
                    </button>
                  )}
                </div>
              </div>

              {migrationPending && <p className="section-hint" role="status">{t('common.historyRestoring')}</p>}
              {logsError && (
                <div className="history-toolbar" role="alert">
                  <span>{t('common.shared.checkin.historyLoadFailed', '读取自动签到记录失败：{{message}}', {
                    message: logsError === LOCAL_HISTORY_TIMEOUT ? t('common.dataQueryBusy') : logsError,
                  })}</span>
                  <button type="button" className="btn btn-secondary btn-xs" onClick={() => refreshLogs(true)}>
                    {t('common.retry')}
                  </button>
                </div>
              )}
              {logsLoading && logs.length === 0 && !migrationPending ? (
                <div className="auto-checkin-empty-history">
                  <Loader2 size={32} className="animate-spin" />
                  <span>{t('common.shared.checkin.historyLoading', '正在读取自动签到记录...')}</span>
                </div>
              ) : logs.length === 0 ? (
                !migrationPending && !logsError && (
                  <div className="auto-checkin-empty-history">
                    <Clock size={32} />
                    <span>{t('common.shared.checkin.noHistory', '暂无近 30 天的自动签到记录')}</span>
                  </div>
                )
              ) : (
                <div className="auto-checkin-history-list">
                  {logs.map((log) => {
                    const isExpanded = !!expandedLogIds[log.id];

                    return (
                      <div key={log.id} className="history-log-item">
                        <AutoCheckinLogHeader
                          log={log}
                          expanded={isExpanded}
                          onToggle={() => toggleExpand(log.id)}
                        />

                        {isExpanded && log.details && log.details.length > 0 && (
                          <div className="history-log-details">
                            {log.details.map((item, idx) => {
                              const maskedEmail = maskSensitiveValue(item.email, privacyMode);
                              return (
                              <div key={idx} className="log-detail-row">
                                <div className="detail-account-info">
                                  <span className="detail-account" title={maskedEmail}>
                                    {maskedEmail}
                                  </span>
                                  {item.time && <span className="detail-time">{item.time}</span>}
                                </div>
                                <span
                                  className={`detail-status ${
                                    item.status === 'success' || item.status === 'already_checked'
                                      ? 'success'
                                      : 'failed'
                                  }`}
                                >
                                  {item.status === 'success'
                                    ? item.message || t('common.shared.checkin.detailSuccess', '签到成功')
                                    : item.status === 'already_checked'
                                      ? t('common.shared.checkin.detailAlreadyClaimed', '今日已领')
                                      : item.message || t('common.shared.checkin.detailError', '签到异常')}
                                </span>
                              </div>
                              );
                            })}
                          </div>
                        )}
                      </div>
                    );
                  })}
                </div>
              )}
            </div>
          )}
          {error && (
            <div className="config-error-message">
              <AlertCircle size={14} /> {error}
            </div>
          )}
        </div>

        <div className="modal-footer">
          {activeTab === 'settings' ? (
            <>
              <button className="btn btn-secondary" onClick={onClose}>
                {t('common.cancel', '取消')}
              </button>
              <button
                className="btn btn-primary"
                onClick={() => void handleSave()}
                disabled={saving}
              >
                {saving && <Loader2 size={14} className="animate-spin" />}
                {t('common.save', '保存')}
              </button>
            </>
          ) : (
            <button className="btn btn-secondary" onClick={onClose}>
              {t('common.close', '关闭')}
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
