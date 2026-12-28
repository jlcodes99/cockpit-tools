import type { LocalHistoryRead } from '../hooks/useLocalHistory';
/**
 * WorkBuddy AI 自动签到服务
 *
 * 由 Rust 持久化配置并负责实际签到，前端仅缓存当前配置。
 */
import { invoke } from '@tauri-apps/api/core';
import { createCheckinConfigMigration } from './checkinConfigMigration';

export interface WorkbuddyAiAccountScheduleState {
  scheduledDate: string; // "YYYY-MM-DD"
  scheduledMinute: number; // Minutes from midnight (0..1439)
  lastCheckedDate?: string; // "YYYY-MM-DD" when checked in
}

export interface WorkbuddyAiAutoCheckinConfig {
  enabled: boolean;
  startTime: string; // HH:mm, e.g. "06:00"
  endTime: string; // HH:mm, e.g. "12:00"
  lastCheckedDate?: string; // "YYYY-MM-DD"
  accountSchedules?: Record<string, WorkbuddyAiAccountScheduleState>;
}

export const DEFAULT_WORKBUDDY_AI_AUTO_CHECKIN_CONFIG: WorkbuddyAiAutoCheckinConfig = {
  enabled: false,
  startTime: '06:00',
  endTime: '12:00',
};

const CONFIG_KEY = 'agtools.workbuddy_ai.auto_checkin_config';
export const WORKBUDDY_AI_AUTO_CHECKIN_CONFIG_CHANGED_EVENT =
  'workbuddy-ai-auto-checkin-config-changed';
export const WORKBUDDY_AI_AUTO_CHECKIN_LOGS_CHANGED_EVENT =
  'workbuddy-ai-auto-checkin-logs-changed';
export const WORKBUDDY_AI_AUTO_CHECKIN_STATUS_CHANGED_EVENT =
  'workbuddy-ai-auto-checkin-status-changed';

export type WorkbuddyAiAutoCheckinCycleResult =
  | 'disabled'
  | 'waiting'
  | 'completed'
  | 'retry'
  | 'no_accounts'
  | 'platform_disabled';

let cachedConfig: WorkbuddyAiAutoCheckinConfig | null = null;

function isValidTime(time: unknown): time is string {
  return typeof time === 'string' && /^([01]\d|2[0-3]):[0-5]\d$/.test(time);
}

function cacheConfigLocally(
  config: WorkbuddyAiAutoCheckinConfig,
  emitChange = false,
): void {
  cachedConfig = config;
  if (emitChange && typeof window !== 'undefined') {
    window.dispatchEvent(
      new Event(WORKBUDDY_AI_AUTO_CHECKIN_CONFIG_CHANGED_EVENT),
    );
  }
}

const migrateLegacyConfig = createCheckinConfigMigration(
  'migrate_workbuddy_ai_auto_checkin_config',
  readLegacyConfig,
);

export async function getWorkbuddyAiAutoCheckinConfigAsync(): Promise<WorkbuddyAiAutoCheckinConfig> {
  try {
    const config =
      (await migrateLegacyConfig()) ??
      (await invoke<WorkbuddyAiAutoCheckinConfig>(
        'get_workbuddy_ai_auto_checkin_config',
      ));
    cacheConfigLocally(config);
    return config;
  } catch (err) {
    console.warn(
      '[WorkBuddy AI Checkin] 从 Rust 端获取配置失败，使用本地缓存或默认值:',
      err,
    );
    return getWorkbuddyAiAutoCheckinConfig();
  }
}

export function getWorkbuddyAiAutoCheckinConfig(): WorkbuddyAiAutoCheckinConfig {
  return (
    cachedConfig ??
    readLegacyConfig() ??
    DEFAULT_WORKBUDDY_AI_AUTO_CHECKIN_CONFIG
  );
}

function readLegacyConfig(): WorkbuddyAiAutoCheckinConfig | undefined {
  if (typeof window === 'undefined') {
    return undefined;
  }
  try {
    const raw = localStorage.getItem(CONFIG_KEY);
    if (!raw) {
      return undefined;
    }
    const parsed = JSON.parse(raw);
    const config: WorkbuddyAiAutoCheckinConfig = {
      enabled: typeof parsed.enabled === 'boolean' ? parsed.enabled : false,
      startTime: isValidTime(parsed.startTime) ? parsed.startTime : '06:00',
      endTime: isValidTime(parsed.endTime) ? parsed.endTime : '12:00',
      lastCheckedDate:
        typeof parsed.lastCheckedDate === 'string'
          ? parsed.lastCheckedDate
          : undefined,
      accountSchedules:
        typeof parsed.accountSchedules === 'object' &&
        parsed.accountSchedules !== null
          ? parsed.accountSchedules
          : undefined,
    };
    return config;
  } catch {
    return undefined;
  }
}

export async function saveWorkbuddyAiAutoCheckinConfigAsync(
  config: WorkbuddyAiAutoCheckinConfig,
): Promise<void> {
  if (typeof window === 'undefined') {
    cacheConfigLocally(config);
    return;
  }
  await invoke('save_workbuddy_ai_auto_checkin_config', { config });
  cacheConfigLocally(config, true);
}

export interface WorkbuddyAiAutoCheckinAccountDetail {
  accountId: string;
  email: string;
  status: 'success' | 'already_checked' | 'failed' | 'inactive';
  time?: string;
  message?: string;
  credit?: number;
}

export interface WorkbuddyAiAutoCheckinLogRecord {
  id: string;
  timestamp: string;
  date: string;
  durationMs: number;
  totalAccounts: number;
  successCount: number;
  alreadyCheckedCount: number;
  failedCount: number;
  status: 'success' | 'partial' | 'failed' | 'no_accounts';
  details: WorkbuddyAiAutoCheckinAccountDetail[];
}

export function getWorkbuddyAiAutoCheckinLogsAsync(
  retry = false,
): Promise<LocalHistoryRead<WorkbuddyAiAutoCheckinLogRecord>> {
  return invoke<LocalHistoryRead<WorkbuddyAiAutoCheckinLogRecord>>(
    'get_workbuddy_ai_auto_checkin_logs',
    { retry },
  );
}

export async function clearWorkbuddyAiAutoCheckinLogs(): Promise<void> {
  await invoke('clear_workbuddy_ai_auto_checkin_logs');
}

export async function runWorkbuddyAiAutoCheckinCycleIfNeeded(
  force = false,
): Promise<WorkbuddyAiAutoCheckinCycleResult> {
  const res = await invoke<string>('run_workbuddy_ai_auto_checkin_now', {
    force,
  });
  if (res === 'already_running') {
    return 'waiting';
  }
  if (
    res === 'disabled' ||
    res === 'waiting' ||
    res === 'completed' ||
    res === 'retry' ||
    res === 'no_accounts' ||
    res === 'platform_disabled'
  ) {
    return res as WorkbuddyAiAutoCheckinCycleResult;
  }
  return 'completed';
}
