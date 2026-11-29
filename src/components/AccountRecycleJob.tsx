import { Pause, Play, RotateCw, X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import type { CodexBatchDeleteJobStatus } from '../types/codex';
import './AccountRecycleJob.css';

interface Props {
  batchDeleteJob: CodexBatchDeleteJobStatus;
  batchDeleteBusy: boolean;
  handlePauseBatchDelete: () => void;
  handleResumeBatchDelete: () => void;
  handleRetryFailedBatchDelete: () => void;
  handleClearBatchDelete: () => void;
}

export function AccountRecycleJob({
  batchDeleteJob, batchDeleteBusy, handlePauseBatchDelete, handleResumeBatchDelete,
  handleRetryFailedBatchDelete, handleClearBatchDelete,
}: Props) {
  const { t } = useTranslation();
  return (
    <div className="account-recycle-job">
      <div className="account-recycle-job__head">
        <div>
          <strong>{t("common.recycleBin.move")}</strong>
          <span>
            {t("common.recycleJob.summary", {
              completed: batchDeleteJob.completed,
              total: batchDeleteJob.total,
              failed: batchDeleteJob.failed,
            })}
          </span>
        </div>
        <span
          className={`account-recycle-job__status ${batchDeleteJob.status}`}
        >
          {t(`common.recycleJob.${batchDeleteJob.status}`)}
        </span>
      </div>
      <div className="account-recycle-job__progress">
        <span
          style={{
            width: `${Math.min(
              100,
              Math.round(
                (batchDeleteJob.completed /
                  Math.max(1, batchDeleteJob.total)) *
                  100,
              ),
            )}%`,
          }}
        />
      </div>
      {batchDeleteJob.errors.length > 0 && (
        <div className="account-recycle-job__errors">
          {batchDeleteJob.errors.slice(0, 5).map((item) => (
            <span key={`${item.accountId}-${item.error}`}>
              {item.accountId}: {item.error}
            </span>
          ))}
        </div>
      )}
      <div className="account-recycle-job__actions">
        {batchDeleteJob.status === "running" && (
          <button
            className="btn btn-secondary"
            onClick={handlePauseBatchDelete}
            disabled={batchDeleteBusy}
          >
            <Pause size={14} />
            <span>{t("common.recycleJob.pause")}</span>
          </button>
        )}
        {batchDeleteJob.status === "paused" && (
          <button
            className="btn btn-primary"
            onClick={handleResumeBatchDelete}
            disabled={batchDeleteBusy}
          >
            <Play size={14} />
            <span>{t("common.recycleJob.resume")}</span>
          </button>
        )}
        {batchDeleteJob.status === "failed" &&
          batchDeleteJob.failed > 0 && (
            <button
              className="btn btn-secondary"
              onClick={handleRetryFailedBatchDelete}
              disabled={batchDeleteBusy}
            >
              <RotateCw size={14} />
              <span>{t("common.recycleJob.retryFailed")}</span>
            </button>
          )}
        {batchDeleteJob.status !== "running" && (
          <button
            className="btn btn-secondary"
            onClick={handleClearBatchDelete}
            disabled={batchDeleteBusy}
          >
            <X size={14} />
            <span>{t("common.recycleJob.clear")}</span>
          </button>
        )}
      </div>
    </div>
  );
}
