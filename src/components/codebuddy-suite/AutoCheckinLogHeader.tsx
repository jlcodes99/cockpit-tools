import { CheckCircle, ChevronDown, ChevronUp, Clock, XCircle } from 'lucide-react';
import { useTranslation } from 'react-i18next';

interface Props {
  log: {
    timestamp: string;
    durationMs: number;
    status: string;
    successCount: number;
    alreadyCheckedCount: number;
    totalAccounts: number;
    details?: readonly unknown[];
  };
  expanded: boolean;
  onToggle: () => void;
}

export function AutoCheckinLogHeader({ log, expanded, onToggle }: Props) {
  const { t } = useTranslation();
  const success = log.status === 'success';
  const partial = log.status === 'partial';
  const count = { done: log.successCount + log.alreadyCheckedCount, total: log.totalAccounts };
  const expandable = Boolean(log.details?.length);
  return (
    <button
      type="button"
      className="history-log-header"
      disabled={!expandable}
      aria-expanded={expandable ? expanded : undefined}
      onClick={onToggle}
    >
      <span className="history-log-main-info">
        <span className="log-timestamp">{log.timestamp}</span>
        <span className="log-duration-badge" title={t('common.shared.checkin.durationTitle')}>
          <Clock size={11} />
          {log.durationMs < 1000
            ? t('common.shared.checkin.durationMs', { ms: log.durationMs })
            : t('common.shared.checkin.durationSeconds', { seconds: (log.durationMs / 1000).toFixed(2) })}
        </span>
      </span>
      <span className="history-log-meta">
        <span className={`log-status-badge ${success ? 'success' : partial ? 'partial' : 'failed'}`}>
          {success ? <CheckCircle size={12} /> : <XCircle size={12} />}
          {success ? t('common.shared.checkin.logSuccess', count)
            : partial ? t('common.shared.checkin.logPartial', count)
            : t('common.shared.checkin.logIncomplete')}
        </span>
        {expandable && (expanded ? <ChevronUp size={14} /> : <ChevronDown size={14} />)}
      </span>
    </button>
  );
}
