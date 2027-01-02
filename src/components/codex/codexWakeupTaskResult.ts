import type { TFunction } from 'i18next';
import type { CodexWakeupBatchResult, CodexWakeupTask } from '../../types/codexWakeup';
import { codexBackgroundError } from '../../utils/codexBackgroundError';

function formatFailureReason(message: string, t: TFunction): string {
  switch (message) {
    case 'CODEX_CONFIRMATION_EXPIRED':
      return t('codex.wakeup.confirmationTimedOut');
    case 'CODEX_CONFIRMATION_DECLINED':
      return t('codex.wakeup.confirmationDeclined');
    case 'CODEX_CONFIRMATION_DECLINED_OR_EXPIRED':
      return t('codex.wakeup.confirmationDeclinedOrExpired');
    case 'CODEX_CONFIRMATION_CANCELLED':
    case 'Codex 唤醒测试已取消':
      return t('codex.wakeup.taskRunCancelled');
    case 'CODEX_CONFIRMATION_UI_UNAVAILABLE':
    case 'CODEX_CONFIRMATION_MODE_INVALID':
    case 'CODEX_CONFIRMATION_LOCK':
      return t('codex.wakeup.confirmationUnavailable');
    case 'CODEX_WAKEUP_RUN_INTERRUPTED':
      return t('codex.wakeup.taskRunInterrupted');
    case 'CODEX_STALE_ACCOUNT':
      return t('instances.quota.accountMissing');
    case 'CODEX_WAKEUP_POOL_EMPTY':
      return t('codex.wakeup.taskAccountsApiPoolEmpty');
    default:
      return codexBackgroundError(message, t);
  }
}

export function getCodexWakeupTaskResult(
  task: CodexWakeupTask,
  t: TFunction,
): { summary: string; accountError?: string } {
  if (task.last_status === 'skipped_auth_required') return { summary: t('codex.wakeup.skippedAuth') };
  if (task.last_status === 'skipped_quota') return { summary: t('codex.wakeup.quotaExhausted') };
  const message = task.last_message?.trim();
  const reason = message ? formatFailureReason(message, t) : undefined;
  // Older versions wrote a failed-account count of one for task-level errors.
  // A completed account batch always records a duration, including zero.
  if (task.last_status === 'error' && task.last_duration_ms == null) {
    return { summary: reason ?? t('codex.wakeup.historyFailed') };
  }

  const count = task.last_success_count ?? 0;
  const failed = task.last_failure_count ?? 0;
  if (task.session_ids && (count || failed)) {
    return { summary: t('sessionWakeup.result', { success: count, failed }), accountError: reason };
  }
  if (failed > 0) {
    const summary = count > 0
      ? t('codex.wakeup.lastStatusMixedSummary', { success: count, failed })
      : t('codex.wakeup.lastStatusFailedSummary', { count: failed });
    return { summary, accountError: reason };
  }
  if (count > 0) return { summary: t('codex.wakeup.lastStatusSuccessSummary', { count }) };
  if (task.last_status === 'success') return { summary: t('common.success') };
  if (task.last_status === 'error') return { summary: reason ?? t('codex.wakeup.historyFailed') };
  return { summary: t('codex.wakeup.lastStatusIdle') };
}

export function getCodexWakeupNotice(
  result: Pick<CodexWakeupBatchResult, 'records' | 'success_count' | 'failure_count'>,
  kind: 'Task' | 'Test',
  t: TFunction,
) {
  const skipped = result.records.filter(item => item.status === 'skipped_quota').length;
  if (skipped > 0 && skipped === result.records.length) {
    return t('codex.wakeup.quotaExhausted');
  }
  const summary = result.failure_count > 0
    ? t(kind === 'Task' ? 'codex.wakeup.noticeTaskFinishedWithError' : 'codex.wakeup.noticeTestFinishedWithError', {
        success: result.success_count,
        failed: result.failure_count,
      })
    : t(kind === 'Task' ? 'codex.wakeup.noticeTaskFinished' : 'codex.wakeup.noticeTestFinished', {
        count: result.success_count,
      });
  return skipped ? `${summary} · ${t('codex.wakeup.quotaSkipped')} ${skipped}` : summary;
}
