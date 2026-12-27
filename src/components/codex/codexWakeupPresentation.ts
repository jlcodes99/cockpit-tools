import { getCodexAuthMetadata, isCodexTeamLikePlan, type CodexAccount } from '../../types/codex';
import type { useTranslation } from 'react-i18next';
import type { CodexWakeupHistoryItem, CodexWakeupQuotaResetWindow, CodexWakeupReasoningEffort, CodexWakeupTask } from '../../types/codexWakeup';

export const MAX_STARTUP_DELAY_MINUTES = 1440;
export type ExecutionRecordStatus = 'pending' | 'running' | 'success' | 'error' | 'skipped';

export function formatWakeupModelLabel(model?: string, modelDisplayName?: string) {
  if (modelDisplayName?.trim()) return modelDisplayName.trim();
  if (model?.trim()) return model.trim();
  return '';
}

export function formatDateTime(value?: number) {
  if (!value) return '—';
  return new Date(value * 1000).toLocaleString();
}

export function formatHistoryTimestamp(value?: number) {
  if (!value) return '—';
  return new Date(value).toLocaleString();
}

export function formatDuration(value?: number) {
  if (!value && value !== 0) return '—';
  if (value < 1000) return `${value}ms`;
  return `${(value / 1000).toFixed(1)}s`;
}

export function reasoningEffortLabel(
  value: CodexWakeupReasoningEffort | '',
  t: ReturnType<typeof useTranslation>['t'],
) {
  if (!value) return '—';
  return t(`codex.wakeup.reasoningEfforts.${value}`);
}

export function executionStatusFromRecord(record: CodexWakeupHistoryItem): ExecutionRecordStatus {
  if (record.status === 'skipped_quota') return 'skipped';
  return record.success ? 'success' : 'error';
}

function quotaResetWindowLabel(
  value: CodexWakeupQuotaResetWindow | undefined,
  t: ReturnType<typeof useTranslation>['t'],
) {
  const normalized = value ?? 'either';
  return t(`codex.wakeup.quotaResetWindowOptions.${normalized}`);
}

export function scheduleSummary(task: CodexWakeupTask, t: ReturnType<typeof useTranslation>['t']) {
  const schedule = task.schedule;
  if (schedule.kind === 'startup') {
    const delayMinutes = normalizeStartupDelayMinutes(schedule.startup_delay_minutes);
    if (delayMinutes <= 0) {
      return t('settings.general.startupWakeupImmediate');
    }
    return `${t('wakeup.triggerSource.startup')} +${delayMinutes}${t('settings.general.minutes')}`;
  }
  if (schedule.kind === 'daily') {
    return t('codex.wakeup.scheduleDailySummary', { time: schedule.daily_time || '09:00' });
  }
  if (schedule.kind === 'weekly') {
    const days = (schedule.weekly_days || [])
      .map((day) => t(`codex.wakeup.weekdays.${day}`))
      .join(' / ');
    return t('codex.wakeup.scheduleWeeklySummary', {
      days: days || t('codex.wakeup.weekdaysFallback'),
      time: schedule.weekly_time || '10:00',
    });
  }
  if (schedule.kind === 'quota_reset') {
    const parts = [
      t('codex.wakeup.scheduleQuotaResetSummary', {
        window: quotaResetWindowLabel(schedule.quota_reset_window, t),
      }),
    ];
    if (schedule.quota_reset_delay_minutes) {
      parts.push(`+${schedule.quota_reset_delay_minutes} ${t('settings.general.minutes')}`);
    }
    if (!task.use_api_service_pool && schedule.account_stagger_minutes && schedule.account_stagger_minutes > 0) {
      parts.push(t('codex.wakeup.scheduleStaggerBadge', { minutes: schedule.account_stagger_minutes }));
    }
    return parts.join(' · ');
  }
  return t('codex.wakeup.scheduleIntervalSummary', {
    hours: schedule.interval_hours ?? 6,
  });
}

export function triggerLabel(triggerType: string, t: ReturnType<typeof useTranslation>['t']) {
  if (triggerType === 'scheduled') return t('codex.wakeup.triggerScheduled');
  if (triggerType === 'quota_reset') return t('codex.wakeup.triggerQuotaReset');
  if (triggerType === 'startup') return t('wakeup.triggerSource.startup');
  if (triggerType === 'manual_task') return t('codex.wakeup.triggerManualTask');
  return t('codex.wakeup.triggerTest');
}

export function executionStatusLabel(
  status: ExecutionRecordStatus,
  t: ReturnType<typeof useTranslation>['t'],
) {
  if (status === 'skipped') return t('codex.wakeup.quotaSkipped');
  if (status === 'running') return t('codex.wakeup.executionStatusRunning');
  if (status === 'pending') return t('codex.wakeup.executionStatusPending');
  if (status === 'success') return t('codex.wakeup.historySuccess');
  return t('codex.wakeup.historyFailed');
}

export function filterAllLabel(t: ReturnType<typeof useTranslation>['t']) {
  return t('common.shared.filter.all', { count: 0 }).replace(/\s*[（(]\s*\d+\s*[)）]\s*$/u, '');
}

export function formatSelectionPreview(values: string[], limit: number = 2) {
  if (values.length === 0) return '—';
  if (values.length <= limit) return values.join(' / ');
  return `${values.slice(0, limit).join(' / ')} +${values.length - limit}`;
}

export function normalizeStartupDelayMinutes(value?: number): number {
  if (typeof value !== 'number' || Number.isNaN(value)) {
    return 0;
  }
  return Math.min(MAX_STARTUP_DELAY_MINUTES, Math.max(0, Math.floor(value)));
}

export function resolveAccountContextText(
  account: CodexAccount,
  t: ReturnType<typeof useTranslation>['t'],
) {
  const metadata = getCodexAuthMetadata(account);
  const organizationId = (account.organization_id || '').trim();
  const matchedWorkspace = organizationId
    ? metadata.workspaces.find((workspace) => (workspace.id || '').trim() === organizationId)
    : null;
  const defaultWorkspace = metadata.workspaces.find((workspace) => workspace.is_default);
  const fallbackWorkspace = matchedWorkspace || defaultWorkspace || metadata.workspaces[0] || null;
  const workspaceTitle = fallbackWorkspace?.title?.trim() || '';
  const accountName = (account.account_name || '').trim();
  const structure = (account.account_structure || '').trim().toLowerCase();
  const isTeamLikePlan = isCodexTeamLikePlan(account.plan_type);
  const isPersonalStructure = structure.includes('personal');

  if (isPersonalStructure || (!structure && !isTeamLikePlan)) {
    return t('codex.account.personal', '个人账户');
  }

  return accountName || workspaceTitle || '';
}

export interface ExecutionRecordState {
  id: string;
  accountId: string;
  accountEmail: string;
  accountContextText?: string;
  triggerType: string;
  status: ExecutionRecordStatus;
  prompt?: string;
  model?: string;
  modelDisplayName?: string;
  modelReasoningEffort?: CodexWakeupReasoningEffort;
  reply?: string;
  error?: string;
  timestamp?: number;
  durationMs?: number;
}

export function mergeWakeupRecord(record: ExecutionRecordState, item: CodexWakeupHistoryItem): ExecutionRecordState {
  return {
    ...record,
    accountEmail: item.account_email || record.accountEmail,
    accountContextText: item.account_context_text || record.accountContextText,
    status: executionStatusFromRecord(item),
    prompt: item.prompt || record.prompt,
    model: item.model || record.model,
    modelDisplayName: item.model_display_name || record.modelDisplayName,
    modelReasoningEffort: item.model_reasoning_effort || record.modelReasoningEffort,
    reply: item.reply, error: item.error, timestamp: item.timestamp,
    durationMs: item.duration_ms, triggerType: item.trigger_type || record.triggerType,
  };
}

export function completeWakeupRecords(current: ExecutionRecordState[], items: CodexWakeupHistoryItem[]) {
  // The batch reports in dispatch order. Multiple threads of one account must keep distinct results.
  const byAccount = new Map(current.map(record => [record.accountId, record]));
  return items.map((item, index) => {
    const previous = current[index]?.accountId === item.account_id ? current[index] : byAccount.get(item.account_id);
    return mergeWakeupRecord(previous ?? {
      id: item.id, accountId: item.account_id, accountEmail: item.account_email, triggerType: item.trigger_type, status: 'pending',
    }, item);
  });
}
