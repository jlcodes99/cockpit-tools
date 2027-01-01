import { useWakeupTaskValidation } from '../components/codex/useWakeupTaskValidation';
import { WakeupTaskGrid, TaskAccounts } from '../components/workspace/features/WakeupTaskGrid';
import { AntigravityRecoveryCancelled, withAntigravityRecovery } from '../services/antigravityRecovery';
import '../styles/pages/wakeup-verification.css';
import {
  DEFAULT_QUOTA_RESET_COOLDOWN_MINUTES,
  MAX_QUOTA_RESET_COOLDOWN_MINUTES,
  isValidQuotaResetCooldownMinutes,
  normalizeQuotaResetCooldownMinutes,
} from '../utils/wakeupQuotaResetCooldown';
import { DialogSectionNav } from '../components/DialogSectionNav';
import { QuickActions } from '../components/quick-actions/QuickActions';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { LOCAL_HISTORY_TIMEOUT, useLocalHistory, type LocalHistoryRead } from '../hooks/useLocalHistory';
import { confirm as confirmDialog } from '@tauri-apps/plugin-dialog';
import { DiagnosticDialog } from '../components/DiagnosticDialog';
import { AntigravityErrorActions } from '../components/antigravity/AntigravityErrorDialog';
import { Plus, Pencil, Trash2, Power, X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { SingleSelectDropdown } from '../components/SingleSelectDropdown';
import { getAntigravityTierBadge } from '../utils/account';
import { useAccountStore } from '../stores/useAccountStore';
import { Page } from '../types/navigation';
import { MultiSelectFilterDropdown, type MultiSelectFilterOption } from '../components/MultiSelectFilterDropdown';
import {
  filterAntigravityModelOptions,
  getAntigravityModelDisplayName,
  getPreferredAntigravityWakeupModelId,
  DEFAULT_ANTIGRAVITY_WAKEUP_MODEL_ID,
  type AntigravityModelOption,
} from '../utils/antigravityModels';
import {
  accountMatchesTagFilters,
  accountMatchesTypeFilters,
  buildAccountTierCounts,
  buildAccountTierFilterOptions,
  collectAvailableAccountTags,
  normalizeAccountTag,
  type AccountFilterType,
} from '../utils/accountFilters';
import { getAccountGroups, type AccountGroup } from '../services/accountGroupService';
import { formatGoogleValidationUrl } from '../utils/googleValidationUrl';
import { calculateNextIntervalRuns } from '../utils/antigravityWakeupSchedule';
import {
  isPrivacyModeEnabledByDefault,
  maskSensitiveValue,
  PRIVACY_MODE_CHANGED_EVENT,
} from '../utils/privacy';
import {
  formatWakeupRuntimeError,
  getWakeupErrorDisplayText,
  parseWakeupStructuredError,
  type WakeupStructuredErrorPayload,
} from '../utils/wakeupRuntimeError';
import { ModalErrorMessage, useModalErrorState } from '../components/ModalErrorMessage';
import { useEscCloseTopmost } from '../hooks/useEscClose';
import { useModalFocusTrap } from '../hooks/useModalFocusTrap';
import { OverviewTabsHeader } from '../components/OverviewTabsHeader';
import { useAntigravityRuntimeTarget } from '../hooks/useAntigravityRuntimeTarget';
import {
  loadAntigravityWakeupState,
  saveAntigravityWakeupState,
  WAKEUP_TASKS_UPDATED,
  type AntigravityWakeupState,
  type RepeatMode,
  type ScheduleConfig,
  type WakeupTask,
} from '../services/antigravityWakeupStateService';

const MAX_HISTORY_ITEMS = 100;
const APP_PATH_NOT_FOUND_PREFIX = 'APP_PATH_NOT_FOUND:';
const UNGROUPED_ACCOUNT_GROUP_FILTER_KEY = '__ungrouped__';

const BASE_TIME_OPTIONS = [
  '06:00',
  '07:00',
  '08:00',
  '09:00',
  '10:00',
  '11:00',
  '12:00',
  '14:00',
  '16:00',
  '18:00',
  '20:00',
  '22:00',
];

const WEEKDAY_KEYS = ['sun', 'mon', 'tue', 'wed', 'thu', 'fri', 'sat'];
const DEFAULT_PROMPT = 'hi';
const buildWakeupTestScopeId = () =>
  typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function'
    ? `wakeup-test-${crypto.randomUUID()}`
    : `wakeup-test-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;

type Translator = (key: string, options?: Record<string, unknown>) => string;
const getReadableModelLabel = (id: string) => getAntigravityModelDisplayName(id);
// Match the native scheduler's ASCII case-insensitive lookup.
const wakeupAccountKey = (email: string) => email.replace(/[A-Z]/g, (letter) => letter.toLowerCase());

type TriggerMode = 'scheduled' | 'crontab' | 'quota_reset' | 'startup';

type TriggerSource = 'scheduled' | 'crontab' | 'quota_reset' | 'startup';
type HistoryTriggerSource = TriggerSource | 'manual';
type HistoryTriggerType = 'manual' | 'auto';

type NoticeTone = 'error' | 'warning' | 'success';

interface WakeupPageProps {
  onNavigate?: (page: Page) => void;
}

type AvailableModel = AntigravityModelOption;

interface WakeupGeneralConfig {
  language?: string;
  theme?: string;
  auto_refresh_minutes: number;
  codex_auto_refresh_minutes?: number;
  close_behavior?: string;
  opencode_app_path?: string;
  antigravity_app_path?: string;
  codex_app_path?: string;
  vscode_app_path?: string;
  opencode_sync_on_switch?: boolean;
  opencode_auth_overwrite_on_switch?: boolean;
  codex_launch_on_switch?: boolean;
}

interface WakeupHistoryRecord {
  id: string;
  timestamp: number;
  triggerType: HistoryTriggerType;
  triggerSource: HistoryTriggerSource;
  taskName?: string;
  accountEmail: string;
  modelId: string;
  prompt?: string;
  success: boolean;
  message?: string;
  duration?: number;
}

interface WakeupInvokeResult {
  reply: string;
  promptTokens?: number;
  completionTokens?: number;
  totalTokens?: number;
  traceId?: string;
  responseId?: string;
  durationMs?: number;
}

interface WakeupTaskResultPayload {
  taskId: string;
  lastRunAt: number;
  persisted?: boolean;
  records: WakeupHistoryRecord[];
}

const DEFAULT_SCHEDULE: ScheduleConfig = {
  repeatMode: 'daily',
  dailyTimes: ['08:00'],
  weeklyDays: [1, 2, 3, 4, 5],
  weeklyTimes: ['08:00'],
  intervalHours: 4,
  intervalStartTime: '07:00',
  intervalEndTime: '22:00',
  selectedModels: [DEFAULT_ANTIGRAVITY_WAKEUP_MODEL_ID],
  selectedAccounts: [],
  maxOutputTokens: 0,
};

const MAX_STARTUP_DELAY_MINUTES = 1440;

const normalizeStartupDelayMinutes = (value?: number): number | undefined => {
  if (typeof value !== 'number' || Number.isNaN(value)) {
    return undefined;
  }
  return Math.min(MAX_STARTUP_DELAY_MINUTES, Math.max(0, Math.floor(value)));
};

const normalizeSchedule = (schedule: ScheduleConfig): ScheduleConfig => {
  const dailyTimes = schedule.dailyTimes?.length ? schedule.dailyTimes : ['08:00'];
  const weeklyDays = schedule.weeklyDays?.length ? schedule.weeklyDays : [1, 2, 3, 4, 5];
  const weeklyTimes = schedule.weeklyTimes?.length ? schedule.weeklyTimes : ['08:00'];
  const intervalHours = schedule.intervalHours && schedule.intervalHours > 0 ? schedule.intervalHours : 4;
  const intervalStartTime = schedule.intervalStartTime || '07:00';
  const intervalEndTime = schedule.intervalEndTime || '22:00';
  const maxOutputTokens = typeof schedule.maxOutputTokens === 'number' ? schedule.maxOutputTokens : 0;
  const fallbackTimes = schedule.fallbackTimes?.length ? schedule.fallbackTimes : ['07:00'];

  return {
    ...schedule,
    dailyTimes,
    weeklyDays,
    weeklyTimes,
    intervalHours,
    intervalStartTime,
    intervalEndTime,
    maxOutputTokens,
    fallbackTimes,
    startupDelayMinutes: normalizeStartupDelayMinutes(schedule.startupDelayMinutes),
  };
};

const normalizeTask = (task: WakeupTask): WakeupTask => ({
  ...task,
  execution_mode: task.executionMode ?? task.execution_mode ?? task.schedule.executionMode,
  confirm_timeout_minutes:
    task.confirmTimeoutMinutes ?? task.confirm_timeout_minutes ?? task.schedule.confirmTimeoutMinutes,
  schedule: normalizeSchedule({ ...DEFAULT_SCHEDULE, ...task.schedule }),
});

const loadHistory = (retry: boolean): Promise<LocalHistoryRead<WakeupHistoryRecord>> =>
  invoke('wakeup_load_history', { retry });

const formatErrorMessage = (error: unknown) => {
  if (error instanceof Error) return error.message;
  if (typeof error === 'string') return error;
  try {
    return JSON.stringify(error);
  } catch {
    return String(error);
  }
};

const isAntigravityPathMissingError = (message: string) =>
  message.startsWith(`${APP_PATH_NOT_FOUND_PREFIX}antigravity`);

const formatWakeupMessage = (
  modelId: string,
  result: WakeupInvokeResult,
  durationMs: number | undefined,
  t: Translator
) => {
  const reply = result.reply && result.reply.trim() ? result.reply.trim() : t('wakeup.format.noReply');
  const details: string[] = [];
  if (typeof durationMs === 'number') {
    details.push(t('wakeup.format.durationMs', { ms: durationMs }));
  }
  if (result.promptTokens !== undefined || result.totalTokens !== undefined) {
    const promptTokens = result.promptTokens ?? '?';
    const completionTokens = result.completionTokens ?? '?';
    const totalTokens = result.totalTokens ?? '?';
    details.push(
      t('wakeup.format.tokens', { prompt: promptTokens, completion: completionTokens, total: totalTokens })
    );
  }
  if (result.traceId) {
    details.push(t('wakeup.format.traceId', { traceId: result.traceId }));
  }
  const joiner = t('wakeup.format.detailJoiner');
  const suffix = details.length ? ` (${details.join(joiner)})` : '';
  return t('wakeup.format.message', { model: modelId, reply, suffix });
};

const normalizeTimeInput = (value: string) => {
  const trimmed = String(value || '').trim();
  if (!trimmed) return null;
  const match = trimmed.match(/^(\d{1,2}):(\d{2})$/);
  if (!match) return null;
  const hour = Number.parseInt(match[1], 10);
  const minute = Number.parseInt(match[2], 10);
  if (Number.isNaN(hour) || Number.isNaN(minute)) return null;
  if (hour < 0 || hour > 23 || minute < 0 || minute > 59) return null;
  return `${String(hour).padStart(2, '0')}:${String(minute).padStart(2, '0')}`;
};

const parseTimeToMinutes = (value: string | undefined, fallbackMinutes: number) => {
  const normalized = normalizeTimeInput(value || '');
  if (!normalized) return fallbackMinutes;
  const [hour, minute] = normalized.split(':').map(Number);
  return hour * 60 + minute;
};

const calculateNextRuns = (config: ScheduleConfig, count: number, now = new Date()) => {
  const results: Date[] = [];

  if (config.repeatMode === 'daily' && config.dailyTimes?.length) {
    for (let dayOffset = 0; dayOffset < 7 && results.length < count; dayOffset += 1) {
      for (const time of [...config.dailyTimes].sort()) {
        const [h, m] = time.split(':').map(Number);
        const date = new Date(now);
        date.setDate(date.getDate() + dayOffset);
        date.setHours(h, m, 0, 0);
        if (date > now) {
          results.push(date);
          if (results.length >= count) break;
        }
      }
    }
  } else if (config.repeatMode === 'weekly' && config.weeklyDays?.length && config.weeklyTimes?.length) {
    for (let dayOffset = 0; dayOffset < 14 && results.length < count; dayOffset += 1) {
      const date = new Date(now);
      date.setDate(date.getDate() + dayOffset);
      const dayOfWeek = date.getDay();
      if (config.weeklyDays.includes(dayOfWeek)) {
        for (const time of [...config.weeklyTimes].sort()) {
          const [h, m] = time.split(':').map(Number);
          const candidate = new Date(date);
          candidate.setHours(h, m, 0, 0);
          if (candidate > now) {
            results.push(candidate);
            if (results.length >= count) break;
          }
        }
      }
    }
  } else if (config.repeatMode === 'interval') {
    const startMinutes = parseTimeToMinutes(config.intervalStartTime, 7 * 60);
    const endMinutes = parseTimeToMinutes(config.intervalEndTime, 22 * 60);
    return calculateNextIntervalRuns(startMinutes, endMinutes, config.intervalHours || 4, count, now);
  }

  return results.slice(0, count);
};

interface ParsedCronField {
  values: Set<number>;
  wildcard: boolean;
}

interface ParsedCrontab {
  minute: ParsedCronField;
  hour: ParsedCronField;
  dayOfMonth: ParsedCronField;
  month: ParsedCronField;
  dayOfWeek: ParsedCronField;
}

const normalizeCrontabDayOfWeek = (value: number) => (value === 7 ? 0 : value);

const parseCrontabNumber = (raw: string): number => {
  const parsed = Number.parseInt(raw.trim(), 10);
  if (Number.isNaN(parsed)) {
    throw new Error('invalid_crontab_number');
  }
  return parsed;
};

const validateCrontabValue = (
  value: number,
  min: number,
  max: number,
  normalizeDayOfWeek: boolean,
) => {
  if (normalizeDayOfWeek && value === 7) return;
  if (value < min || value > max) {
    throw new Error('crontab_value_out_of_range');
  }
};

const insertCrontabRange = (
  target: Set<number>,
  start: number,
  end: number,
  step: number,
  normalizeDayOfWeek: boolean,
) => {
  for (let value = start; value <= end; value += step) {
    target.add(normalizeDayOfWeek ? normalizeCrontabDayOfWeek(value) : value);
  }
};

const parseCrontabSegment = (
  segment: string,
  min: number,
  max: number,
  normalizeDayOfWeek: boolean,
  target: Set<number>,
) => {
  const [rawRange, rawStep] = segment.split('/');
  const rangePart = rawRange.trim();
  const step = rawStep ? parseCrontabNumber(rawStep) : 1;
  if (step <= 0) {
    throw new Error('crontab_step_must_be_positive');
  }

  if (rangePart === '*') {
    insertCrontabRange(target, min, max, step, normalizeDayOfWeek);
    return;
  }

  if (rangePart.includes('-')) {
    const [rawStart, rawEnd] = rangePart.split('-');
    const start = parseCrontabNumber(rawStart);
    const end = parseCrontabNumber(rawEnd);
    validateCrontabValue(start, min, max, normalizeDayOfWeek);
    validateCrontabValue(end, min, max, normalizeDayOfWeek);
    if (end < start) {
      throw new Error('crontab_range_invalid');
    }
    insertCrontabRange(target, start, end, step, normalizeDayOfWeek);
    return;
  }

  const single = parseCrontabNumber(rangePart);
  validateCrontabValue(single, min, max, normalizeDayOfWeek);
  if (step === 1) {
    target.add(normalizeDayOfWeek ? normalizeCrontabDayOfWeek(single) : single);
    return;
  }
  insertCrontabRange(target, single, max, step, normalizeDayOfWeek);
};

const parseCrontabField = (
  field: string,
  min: number,
  max: number,
  normalizeDayOfWeek: boolean,
): ParsedCronField => {
  const trimmed = field.trim();
  if (!trimmed) {
    throw new Error('crontab_field_empty');
  }

  if (trimmed === '*') {
    const values = new Set<number>();
    insertCrontabRange(values, min, max, 1, normalizeDayOfWeek);
    return { values, wildcard: true };
  }

  const values = new Set<number>();
  const segments = trimmed.split(',');
  if (segments.length === 0) {
    throw new Error('crontab_field_empty');
  }
  segments.forEach((segment) => {
    const normalizedSegment = segment.trim();
    if (!normalizedSegment) {
      throw new Error('crontab_segment_empty');
    }
    parseCrontabSegment(normalizedSegment, min, max, normalizeDayOfWeek, values);
  });

  if (values.size === 0) {
    throw new Error('crontab_no_values');
  }
  return { values, wildcard: false };
};

const parseCrontabExpression = (expr: string): ParsedCrontab => {
  const parts = expr.trim().split(/\s+/);
  if (parts.length !== 5) {
    throw new Error('crontab_parts_must_be_five');
  }

  return {
    minute: parseCrontabField(parts[0], 0, 59, false),
    hour: parseCrontabField(parts[1], 0, 23, false),
    dayOfMonth: parseCrontabField(parts[2], 1, 31, false),
    month: parseCrontabField(parts[3], 1, 12, false),
    dayOfWeek: parseCrontabField(parts[4], 0, 7, true),
  };
};

const isCrontabMatch = (parsed: ParsedCrontab, date: Date): boolean => {
  const minute = date.getMinutes();
  const hour = date.getHours();
  const dayOfMonth = date.getDate();
  const month = date.getMonth() + 1;
  const dayOfWeek = date.getDay();

  if (
    !parsed.minute.values.has(minute)
    || !parsed.hour.values.has(hour)
    || !parsed.month.values.has(month)
  ) {
    return false;
  }

  const dayOfMonthMatch = parsed.dayOfMonth.values.has(dayOfMonth);
  const dayOfWeekMatch = parsed.dayOfWeek.values.has(dayOfWeek);
  if (parsed.dayOfMonth.wildcard && parsed.dayOfWeek.wildcard) {
    return true;
  }
  if (parsed.dayOfMonth.wildcard) {
    return dayOfWeekMatch;
  }
  if (parsed.dayOfWeek.wildcard) {
    return dayOfMonthMatch;
  }
  return dayOfMonthMatch || dayOfWeekMatch;
};

const calculateCrontabNextRuns = (crontab: string, count: number, now = new Date()) => {
  try {
    const parsed = parseCrontabExpression(crontab);
    const results: Date[] = [];
    const candidate = new Date(now);
    candidate.setSeconds(0, 0);
    candidate.setMinutes(candidate.getMinutes() + 1);

    const maxLookaheadMinutes = 366 * 24 * 60;
    for (let i = 0; i < maxLookaheadMinutes && results.length < count; i += 1) {
      if (isCrontabMatch(parsed, candidate)) {
        results.push(new Date(candidate));
      }
      candidate.setMinutes(candidate.getMinutes() + 1);
    }

    return results;
  } catch {
    return [];
  }
};

const formatDateTime = (timestamp: number | undefined, locale: string, t: Translator) => {
  if (!timestamp) return t('wakeup.format.none');
  const date = new Date(timestamp);
  if (Number.isNaN(date.getTime())) return t('wakeup.format.none');
  return date.toLocaleString(locale, { hour12: false });
};

const formatRunTime = (date: Date, locale: string, t: Translator) => {
  const now = new Date();
  const tomorrow = new Date(now);
  tomorrow.setDate(tomorrow.getDate() + 1);
  const timeStr = date.toLocaleTimeString(locale, { hour: '2-digit', minute: '2-digit', hour12: false });

  if (date.toDateString() === now.toDateString()) {
    return t('wakeup.format.today', { time: timeStr });
  }
  if (date.toDateString() === tomorrow.toDateString()) {
    return t('wakeup.format.tomorrow', { time: timeStr });
  }
  const weekdayKey = WEEKDAY_KEYS[date.getDay()] || WEEKDAY_KEYS[0];
  return t('wakeup.format.weekdayWithTime', { day: t(`wakeup.weekdays.${weekdayKey}`), time: timeStr });
};

const formatSelectionPreview = (items: string[], maxItems: number, t: Translator) => {
  if (items.length === 0) return t('wakeup.format.notSelected');
  const joiner = t('wakeup.format.joiner');
  if (items.length <= maxItems) return items.join(joiner);
  return t('wakeup.format.moreItems', {
    items: items.slice(0, maxItems).join(joiner),
    total: items.length,
  });
};

const getTriggerMode = (task: WakeupTask): TriggerMode => {
  if (typeof task.schedule.startupDelayMinutes === 'number') return 'startup';
  if (task.schedule.wakeOnReset) return 'quota_reset';
  if (task.schedule.crontab) return 'crontab';
  return 'scheduled';
};

const buildWakeupTaskQueue = (tasks: WakeupTask[], now = new Date()) =>
  tasks.map((task) => {
    const mode = getTriggerMode(task);
    const nextRun = mode === 'scheduled'
      ? calculateNextRuns(task.schedule, 1, now)[0]
      : mode === 'crontab' && task.schedule.crontab
        ? calculateCrontabNextRuns(task.schedule.crontab, 1, now)[0]
        : undefined;
    return { task, mode, nextRun };
  }).sort((left, right) =>
    Number(right.task.enabled) - Number(left.task.enabled)
    || (left.nextRun?.getTime() ?? Number.MAX_SAFE_INTEGER) - (right.nextRun?.getTime() ?? Number.MAX_SAFE_INTEGER),
  );

export function WakeupTasksPage({ onNavigate }: WakeupPageProps) {
  const { t, i18n } = useTranslation();
  const antigravityRuntimeTarget = useAntigravityRuntimeTarget();
  const { accounts, currentAccountsByTarget, fetchAccounts, fetchCurrentAccount } = useAccountStore();
  const currentAccount = currentAccountsByTarget[antigravityRuntimeTarget] ?? null;
  const locale = i18n.language || 'zh-CN';
  const [tasks, setTasks] = useState<WakeupTask[]>([]);
  const [wakeupEnabled, setWakeupEnabled] = useState(false);
  const [rulesLoading, setRulesLoading] = useState(true);
  const [savingTask, setSavingTask] = useState(false);
  const rulesRef = useRef<AntigravityWakeupState | null>(null);
  const rulesQueue = useRef<Promise<void>>(Promise.resolve());
  const [availableModels, setAvailableModels] = useState<AvailableModel[]>([]);
  const [modelsLoading, setModelsLoading] = useState(false);
  const [notice, setNotice] = useState<{ text: string; tone?: NoticeTone } | null>(null);
  const {
    records: committedHistory, loading: historyLoading, error: historyReadError,
    migrationPending: historyMigrating, refresh: refreshHistory, cleared: clearVisibleHistory,
  } = useLocalHistory(loadHistory);
  const [unsavedHistory, setUnsavedHistory] = useState<WakeupHistoryRecord[]>([]);
  const [historyClearError, setHistoryClearError] = useState<string | null>(null);
  const historyRecords = useMemo(() => {
    if (unsavedHistory.length === 0) return committedHistory;
    const savedIds = new Set(committedHistory.map(record => record.id));
    return [...unsavedHistory.filter(record => !savedIds.has(record.id)), ...committedHistory]
      .sort((a, b) => b.timestamp - a.timestamp).slice(0, MAX_HISTORY_ITEMS);
  }, [committedHistory, unsavedHistory]);
  const [testing, setTesting] = useState(false);
  const [testFailureEmail, setTestFailureEmail] = useState<string>();
  const [showTestModal, setShowTestModal] = useState(false);
  const {
    message: testModalError,
    scrollKey: testModalErrorScrollKey,
    report: reportTestModalError,
    clear: clearTestModalError,
  } = useModalErrorState('');
  const testDetail = parseWakeupStructuredError(testModalError);
  const [showHistoryModal, setShowHistoryModal] = useState(false);
  const [privacyModeEnabled, setPrivacyModeEnabled] = useState<boolean>(() =>
    isPrivacyModeEnabledByDefault(),
  );

  const [showModal, setShowModal] = useState(false);
  const [editingTaskId, setEditingTaskId] = useState<string | null>(null);

  const [formName, setFormName] = useState('');
  const [formEnabled, setFormEnabled] = useState(true);
  const [formTriggerMode, setFormTriggerMode] = useState<TriggerMode>('scheduled');
  const [formRepeatMode, setFormRepeatMode] = useState<RepeatMode>('daily');
  const [formDailyTimes, setFormDailyTimes] = useState<string[]>(['08:00']);
  const [formWeeklyDays, setFormWeeklyDays] = useState<number[]>([1, 2, 3, 4, 5]);
  const [formWeeklyTimes, setFormWeeklyTimes] = useState<string[]>(['08:00']);
  const [formIntervalHours, setFormIntervalHours] = useState(4);
  const [formIntervalStart, setFormIntervalStart] = useState('07:00');
  const [formIntervalEnd, setFormIntervalEnd] = useState('22:00');
  const [formSelectedModels, setFormSelectedModels] = useState<string[]>([]);
  const [formSelectedAccounts, setFormSelectedAccounts] = useState<string[]>([]);
  const [formCustomPrompt, setFormCustomPrompt] = useState('');
  const [formCrontab, setFormCrontab] = useState('');
  const [formCrontabError, setFormCrontabError] = useState('');
  const [formStartupDelayMode, setFormStartupDelayMode] = useState<'immediate' | 'delayed'>(
    'immediate',
  );
  const [formStartupDelayMinutes, setFormStartupDelayMinutes] = useState('1');
  const [formExecutionMode, setFormExecutionMode] = useState<'auto' | 'confirm'>('auto');
  const [formConfirmTimeoutMinutes, setFormConfirmTimeoutMinutes] = useState(5);
  const {
    message: formError,
    scrollKey: formErrorScrollKey,
    report: reportFormError,
    clear: clearFormError,
  } = useModalErrorState('');
  const [formTimeWindowEnabled, setFormTimeWindowEnabled] = useState(false);
  const [formWeeklyResetOnly, setFormWeeklyResetOnly] = useState(false);
  const [formQuotaResetCooldownMinutes, setFormQuotaResetCooldownMinutes] = useState(String(DEFAULT_QUOTA_RESET_COOLDOWN_MINUTES));
  const [formTimeWindowStart, setFormTimeWindowStart] = useState('09:00');
  const [formTimeWindowEnd, setFormTimeWindowEnd] = useState('18:00');
  const [formFallbackTimes, setFormFallbackTimes] = useState<string[]>(['07:00']);
  const [customDailyTime, setCustomDailyTime] = useState('');
  const [customWeeklyTime, setCustomWeeklyTime] = useState('');
  const [customFallbackTime, setCustomFallbackTime] = useState('');
  const [testSelectedModels, setTestSelectedModels] = useState<string[]>([]);
  const [testSelectedAccounts, setTestSelectedAccounts] = useState<string[]>([]);
  const [testCustomPrompt, setTestCustomPrompt] = useState('');
  const [accountGroups, setAccountGroups] = useState<AccountGroup[]>([]);
  const [testAccountSearchQuery, setTestAccountSearchQuery] = useState('');
  const [testTypeFilter, setTestTypeFilter] = useState<AccountFilterType[]>([]);
  const [testTagFilter, setTestTagFilter] = useState<string[]>([]);
  const [testGroupFilter, setTestGroupFilter] = useState<string[]>([]);
  const [formAccountSearchQuery, setFormAccountSearchQuery] = useState('');
  const [formTypeFilter, setFormTypeFilter] = useState<AccountFilterType[]>([]);
  const [formTagFilter, setFormTagFilter] = useState<string[]>([]);
  const [formGroupFilter, setFormGroupFilter] = useState<string[]>([]);

  const [acpRuntimeStatus, setAcpRuntimeStatus] = useState<'checking' | 'ready' | 'unavailable'>('checking');
  const checkAcpRuntime = showTestModal || showModal;

  useEffect(() => {
    if (!checkAcpRuntime) return;
    let active = true;
    setAcpRuntimeStatus('checking');
    void invoke('wakeup_ensure_runtime_ready', { transportMode: 'acp' }).then(
      () => { if (active) setAcpRuntimeStatus('ready'); },
      () => { if (active) setAcpRuntimeStatus('unavailable'); },
    );
    return () => { active = false; };
  }, [checkAcpRuntime]);

  const tasksRef = useRef(tasks);

  const applyRules = useCallback((loaded: AntigravityWakeupState) => {
    const current = rulesRef.current;
    if (current && loaded.rulesRevision < current.rulesRevision) return;
    const currentRuns = current && loaded.rulesRevision === current.rulesRevision
      ? new Map(current.tasks.map((task) => [task.id, task.lastRunAt]))
      : new Map<string, number | undefined>();
    const tasks = loaded.tasks.map((task) => {
      const lastRunAt = currentRuns.get(task.id);
      return normalizeTask(lastRunAt && lastRunAt > (task.lastRunAt ?? 0) ? { ...task, lastRunAt } : task);
    });
    rulesRef.current = { ...loaded, tasks };
    tasksRef.current = tasks;
    setTasks(tasks);
    setWakeupEnabled(loaded.enabled);
  }, []);

  const updateRules = useCallback((
    change: (current: AntigravityWakeupState) => AntigravityWakeupState,
  ): Promise<void> => {
    const write = rulesQueue.current.then(async () => {
      const current = rulesRef.current ?? await loadAntigravityWakeupState();
      const next = change(current);
      if (next === current) return;
      // Emit only canonical camelCase fields. Older WebView data is accepted
      // by the native initializer through serde aliases.
      const tasks = next.tasks.map(({ execution_mode, confirm_timeout_minutes, ...task }) => ({
        ...task,
        executionMode: execution_mode ?? task.executionMode,
        confirmTimeoutMinutes: confirm_timeout_minutes ?? task.confirmTimeoutMinutes,
      }));
      applyRules(await saveAntigravityWakeupState(
        next.enabled, tasks, current.rulesRevision,
      ));
    });
    rulesQueue.current = write.catch(() => {});
    return write;
  }, [applyRules]);

  const reportRulesSaveError = useCallback((error: unknown) => {
    setNotice({ text: t('wakeup.notice.stateSaveFailed', { error: formatErrorMessage(error) }), tone: 'error' });
  }, [t]);
  const wakeupEnabledRef = useRef(wakeupEnabled);
  const activeTestRunTokenRef = useRef(0);
  const activeTestScopeIdRef = useRef<string | null>(null);
  const testAccountSelectAllRef = useRef<HTMLInputElement | null>(null);
  const formAccountSelectAllRef = useRef<HTMLInputElement | null>(null);
  const accountEmails = useMemo(() => accounts.map((account) => account.email), [accounts]);
  const accountByEmail = useMemo(() => {
    const map = new Map<string, (typeof accounts)[number]>();
    accounts.forEach((account) => {
      map.set(account.email.toLowerCase(), account);
    });
    return map;
  }, [accounts]);
  const accountById = useMemo(() => {
    const map = new Map<string, (typeof accounts)[number]>();
    accounts.forEach((account) => {
      map.set(account.id, account);
    });
    return map;
  }, [accounts]);
  const availableFilterTags = useMemo(() => collectAvailableAccountTags(accounts), [accounts]);
  const availableFilterTagOptions = useMemo<MultiSelectFilterOption[]>(
    () =>
      availableFilterTags.map((tag) => ({
        value: tag,
        label: tag,
      })),
    [availableFilterTags],
  );
  const tierCounts = useMemo(
    () => buildAccountTierCounts(accounts, {}),
    [accounts],
  );
  const typeFilterOptions = useMemo<MultiSelectFilterOption[]>(
    () => buildAccountTierFilterOptions(t, tierCounts),
    [t, tierCounts],
  );
  const groupIdsByAccountId = useMemo(() => {
    const map = new Map<string, string[]>();
    accountGroups.forEach((group) => {
      group.accountIds.forEach((accountId) => {
        const current = map.get(accountId);
        if (!current) {
          map.set(accountId, [group.id]);
          return;
        }
        current.push(group.id);
      });
    });
    return map;
  }, [accountGroups]);
  const accountIdsInAnyGroup = useMemo(() => {
    const ids = new Set<string>();
    accountGroups.forEach((group) => {
      group.accountIds.forEach((accountId) => ids.add(accountId));
    });
    return ids;
  }, [accountGroups]);
  const groupFilterOptions = useMemo<MultiSelectFilterOption[]>(() => {
    const groupOptions = accountGroups
      .map((group) => {
        const count = group.accountIds.filter((id) => accountById.has(id)).length;
        return {
          value: group.id,
          label: `${group.name} (${count})`,
        };
      })
      .sort((left, right) => left.label.localeCompare(right.label));
    const ungroupedCount = accounts.reduce(
      (count, account) => (accountIdsInAnyGroup.has(account.id) ? count : count + 1),
      0,
    );
    return [
      ...groupOptions,
      {
        value: UNGROUPED_ACCOUNT_GROUP_FILTER_KEY,
        label: `${t('accounts.groups.ungrouped')} (${ungroupedCount})`,
      },
    ];
  }, [accountById, accountGroups, accountIdsInAnyGroup, accounts, t]);

  const activeAccountEmail = currentAccount?.email || accountEmails[0] || '';
  const filteredTestAccounts = useMemo(() => {
    const query = testAccountSearchQuery.trim().toLowerCase();
    const selectedTypes = new Set<AccountFilterType>(testTypeFilter);
    const selectedTags = new Set(testTagFilter.map(normalizeAccountTag));
    const selectedGroups = new Set(testGroupFilter);

    return accounts
      .filter((account) => {
        const email = (account.email || '').toLowerCase();
        if (query && !email.includes(query)) {
          return false;
        }
        if (!accountMatchesTypeFilters(account, selectedTypes, {})) {
          return false;
        }
        if (!accountMatchesTagFilters(account, selectedTags)) {
          return false;
        }
        if (selectedGroups.size > 0) {
          const groupIds = groupIdsByAccountId.get(account.id) || [];
          const matchesGrouped = groupIds.some((groupId) => selectedGroups.has(groupId));
          const matchesUngrouped =
            groupIds.length === 0 && selectedGroups.has(UNGROUPED_ACCOUNT_GROUP_FILTER_KEY);
          if (!matchesGrouped && !matchesUngrouped) {
            return false;
          }
        }
        return true;
      })
      .sort((left, right) => left.email.localeCompare(right.email));
  }, [accounts, groupIdsByAccountId, testAccountSearchQuery, testGroupFilter, testTagFilter, testTypeFilter]);
  const filteredTestAccountEmails = useMemo(
    () => filteredTestAccounts.map((account) => account.email),
    [filteredTestAccounts],
  );
  const testSelectedAccountSet = useMemo(() => new Set(testSelectedAccounts), [testSelectedAccounts]);
  const testSelectedVisibleAccountsCount = useMemo(
    () =>
      filteredTestAccountEmails.reduce(
        (count, email) => (testSelectedAccountSet.has(email) ? count + 1 : count),
        0,
      ),
    [filteredTestAccountEmails, testSelectedAccountSet],
  );
  const allVisibleTestAccountsSelected = useMemo(
    () =>
      filteredTestAccountEmails.length > 0
      && testSelectedVisibleAccountsCount === filteredTestAccountEmails.length,
    [filteredTestAccountEmails.length, testSelectedVisibleAccountsCount],
  );
  const partiallyVisibleTestAccountsSelected = useMemo(
    () =>
      testSelectedVisibleAccountsCount > 0
      && testSelectedVisibleAccountsCount < filteredTestAccountEmails.length,
    [filteredTestAccountEmails.length, testSelectedVisibleAccountsCount],
  );

  const filteredFormAccounts = useMemo(() => {
    const query = formAccountSearchQuery.trim().toLowerCase();
    const selectedTypes = new Set<AccountFilterType>(formTypeFilter);
    const selectedTags = new Set(formTagFilter.map(normalizeAccountTag));
    const selectedGroups = new Set(formGroupFilter);

    return accounts
      .filter((account) => {
        const email = (account.email || '').toLowerCase();
        if (query && !email.includes(query)) {
          return false;
        }
        if (!accountMatchesTypeFilters(account, selectedTypes, {})) {
          return false;
        }
        if (!accountMatchesTagFilters(account, selectedTags)) {
          return false;
        }
        if (selectedGroups.size > 0) {
          const groupIds = groupIdsByAccountId.get(account.id) || [];
          const matchesGrouped = groupIds.some((groupId) => selectedGroups.has(groupId));
          const matchesUngrouped =
            groupIds.length === 0 && selectedGroups.has(UNGROUPED_ACCOUNT_GROUP_FILTER_KEY);
          if (!matchesGrouped && !matchesUngrouped) {
            return false;
          }
        }
        return true;
      })
      .sort((left, right) => left.email.localeCompare(right.email));
  }, [accounts, formAccountSearchQuery, formGroupFilter, formTagFilter, formTypeFilter, groupIdsByAccountId]);
  const filteredFormAccountEmails = useMemo(
    () => filteredFormAccounts.map((account) => account.email),
    [filteredFormAccounts],
  );
  const formSelectedAccountSet = useMemo(
    () => new Set(formSelectedAccounts.map(wakeupAccountKey)),
    [formSelectedAccounts],
  );
  const formAvailableAccountSet = useMemo(
    () => new Set(accountEmails.map(wakeupAccountKey)),
    [accountEmails],
  );
  const unlistedFormAccounts = formSelectedAccounts.filter(
    (email) => !formAvailableAccountSet.has(wakeupAccountKey(email)),
  );
  const formSelectedVisibleAccountsCount = useMemo(
    () =>
      filteredFormAccountEmails.reduce(
        (count, email) => (formSelectedAccountSet.has(wakeupAccountKey(email)) ? count + 1 : count),
        0,
      ),
    [filteredFormAccountEmails, formSelectedAccountSet],
  );
  const allVisibleFormAccountsSelected = useMemo(
    () =>
      filteredFormAccountEmails.length > 0
      && formSelectedVisibleAccountsCount === filteredFormAccountEmails.length,
    [filteredFormAccountEmails.length, formSelectedVisibleAccountsCount],
  );
  const partiallyVisibleFormAccountsSelected = useMemo(
    () =>
      formSelectedVisibleAccountsCount > 0
      && formSelectedVisibleAccountsCount < filteredFormAccountEmails.length,
    [filteredFormAccountEmails.length, formSelectedVisibleAccountsCount],
  );

  const filteredModels = availableModels;

  const cancelImmediateTest = useCallback(() => {
    const scopeId = activeTestScopeIdRef.current;
    activeTestRunTokenRef.current = 0;
    activeTestScopeIdRef.current = null;
    clearTestModalError();
    setTesting(false);
    setShowTestModal(false);
    setNotice({ text: t('wakeup.notice.testCancelled'), tone: 'warning' });
    if (scopeId) {
      invoke('wakeup_cancel_scope', { cancelScopeId: scopeId }).catch((error) => {
        console.error('取消唤醒测试失败:', error);
      });
    }
  }, [clearTestModalError, t]);

  const closeTestModal = useCallback(() => {
    if (testing) {
      cancelImmediateTest();
      return;
    }
    clearTestModalError();
    setShowTestModal(false);
  }, [cancelImmediateTest, clearTestModalError, testing]);

  const taskFields = useMemo(() => [
    formName, formTriggerMode, formCrontab, formSelectedModels, formSelectedAccounts,
    formWeeklyResetOnly, formQuotaResetCooldownMinutes,
  ], [formName, formTriggerMode, formCrontab, formSelectedModels, formSelectedAccounts,
    formWeeklyResetOnly, formQuotaResetCooldownMinutes]);
  const validation = useWakeupTaskValidation(taskFields, showModal);
  const testDialog = useRef<HTMLDivElement>(null);
  const historyDialog = useRef<HTMLDivElement>(null);
  useModalFocusTrap(testDialog, showTestModal);
  useModalFocusTrap(historyDialog, showHistoryModal);
  useModalFocusTrap(validation.dialog, showModal);
  useEscCloseTopmost(showTestModal, closeTestModal, testDialog);
  useEscCloseTopmost(showHistoryModal, () => setShowHistoryModal(false), historyDialog);
  useEscCloseTopmost(showModal, () => setShowModal(false), validation.dialog);
  const modelById = useMemo(() => {
    const map = new Map<string, AvailableModel>();
    filteredModels.forEach((model) => map.set(model.id, model));
    return map;
  }, [filteredModels]);
  const modelConstantById = useMemo(() => {
    const map = new Map<string, string>();
    filteredModels.forEach((model) => {
      map.set(model.id, model.modelConstant || model.id);
    });
    return map;
  }, [filteredModels]);
  const modelConstantRef = useRef(modelConstantById);
  const maskAccountText = useCallback(
    (value?: string | null) => maskSensitiveValue(value, privacyModeEnabled),
    [privacyModeEnabled],
  );

  useEffect(() => {
    tasksRef.current = tasks;
  }, [tasks]);

  useEffect(() => {
    modelConstantRef.current = modelConstantById;
  }, [modelConstantById]);

  useEffect(() => {
    wakeupEnabledRef.current = wakeupEnabled;
  }, [wakeupEnabled]);

  useEffect(() => {
    fetchAccounts();
    fetchCurrentAccount(antigravityRuntimeTarget);
  }, [antigravityRuntimeTarget, fetchAccounts, fetchCurrentAccount]);

  useEffect(() => {
    if (!showModal && !showTestModal) return;
    let active = true;
    const loadAccountGroups = async () => {
      try {
        const groups = await getAccountGroups();
        if (!active) return;
        setAccountGroups(groups || []);
      } catch (error) {
        console.error('加载账号分组失败:', error);
        if (!active) return;
        setAccountGroups([]);
      }
    };
    void loadAccountGroups();
    return () => {
      active = false;
    };
  }, [showModal, showTestModal]);

  useEffect(() => {
    let disposed = false;
    const reload = () => {
      void loadAntigravityWakeupState().then((loaded) => {
        if (!disposed) applyRules(loaded);
      }).catch((error) => {
        if (!disposed) {
          setNotice({ text: t('wakeup.notice.stateLoadFailed', { error: formatErrorMessage(error) }), tone: 'error' });
        }
      }).finally(() => {
        if (!disposed) setRulesLoading(false);
      });
    };
    reload();
    window.addEventListener(WAKEUP_TASKS_UPDATED, reload);
    return () => {
      disposed = true;
      window.removeEventListener(WAKEUP_TASKS_UPDATED, reload);
    };
  }, [applyRules, t]);

  useEffect(() => {
    const validGroupIds = new Set(accountGroups.map((group) => group.id));
    setTestGroupFilter((prev) =>
      prev.filter((value) => value === UNGROUPED_ACCOUNT_GROUP_FILTER_KEY || validGroupIds.has(value)),
    );
    setFormGroupFilter((prev) =>
      prev.filter((value) => value === UNGROUPED_ACCOUNT_GROUP_FILTER_KEY || validGroupIds.has(value)),
    );
  }, [accountGroups]);

  useEffect(() => {
    const syncPrivacyMode = () => {
      setPrivacyModeEnabled(isPrivacyModeEnabledByDefault());
    };

    const handlePrivacyModeChanged = (event: Event) => {
      const detail = (event as CustomEvent<boolean>).detail;
      if (typeof detail === 'boolean') {
        setPrivacyModeEnabled(detail);
      } else {
        syncPrivacyMode();
      }
    };

    window.addEventListener(PRIVACY_MODE_CHANGED_EVENT, handlePrivacyModeChanged as EventListener);
    window.addEventListener('focus', syncPrivacyMode);
    return () => {
      window.removeEventListener(PRIVACY_MODE_CHANGED_EVENT, handlePrivacyModeChanged as EventListener);
      window.removeEventListener('focus', syncPrivacyMode);
    };
  }, []);

  useEffect(() => {
    const handleTaskResult = (event: Event) => {
      const custom = event as CustomEvent<WakeupTaskResultPayload>;
      if (!custom.detail) return;
      const { taskId, lastRunAt, records, persisted } = custom.detail;
      if (persisted !== false && rulesRef.current) {
        applyRules({
          ...rulesRef.current,
          tasks: rulesRef.current.tasks.map((task) =>
            task.id === taskId ? { ...task, lastRunAt } : task
          ),
        });
      }
      if (records?.length) {
        refreshHistory();
      }
    };

    window.addEventListener('wakeup-task-result', handleTaskResult as EventListener);
    return () => {
      window.removeEventListener('wakeup-task-result', handleTaskResult as EventListener);
    };
  }, [applyRules, refreshHistory]);

  useEffect(() => {
    let active = true;
    const loadModels = async () => {
      if (accounts.length === 0) {
        setAvailableModels([]);
        setModelsLoading(false);
        return;
      }
      setModelsLoading(true);
      try {
        const models = await invoke<AvailableModel[]>('fetch_available_models');
        if (!active) return;
        const filtered = filterAntigravityModelOptions(models || []);
        if (filtered.length > 0) {
          setAvailableModels(filtered);
        } else {
          setNotice({ text: t('wakeup.notice.modelsFetchFailed'), tone: 'warning' });
          setAvailableModels([]);
        }
      } catch (error) {
        if (!active) return;
        console.error('获取模型列表失败:', error);
        setNotice({ text: t('wakeup.notice.modelsFetchFailed'), tone: 'warning' });
        setAvailableModels([]);
      } finally {
        if (active) setModelsLoading(false);
      }
    };
    void loadModels();
    return () => { active = false; };
  }, [accounts.length, currentAccount?.id, t]);

  useEffect(() => {
    if (filteredModels.length === 0) {
      setTestSelectedModels([]);
      return;
    }
    setTestSelectedModels((prev) => {
      const next = prev.filter((id) => filteredModels.some((model) => model.id === id));
      if (next.length === 0) {
        return [getPreferredAntigravityWakeupModelId(filteredModels)];
      }
      return next;
    });
  }, [filteredModels]);

  useEffect(() => {
    if (accountEmails.length === 0) {
      setTestSelectedAccounts([]);
      return;
    }
    setTestSelectedAccounts((prev) => {
      const next = prev.filter((email) => accountEmails.includes(email));
      if (next.length === 0) {
        return [activeAccountEmail || accountEmails[0]];
      }
      return next;
    });
  }, [accountEmails, activeAccountEmail]);

  useEffect(() => {
    if (!testAccountSelectAllRef.current) return;
    testAccountSelectAllRef.current.indeterminate = partiallyVisibleTestAccountsSelected;
  }, [partiallyVisibleTestAccountsSelected]);

  useEffect(() => {
    if (!formAccountSelectAllRef.current) return;
    formAccountSelectAllRef.current.indeterminate = partiallyVisibleFormAccountsSelected;
  }, [partiallyVisibleFormAccountsSelected]);

  function appendHistoryRecords(records: WakeupHistoryRecord[]) {
    if (records.length === 0) return;
    setUnsavedHistory((prev) => {
      const next = [...records, ...prev];
      next.sort((a, b) => b.timestamp - a.timestamp);
      return next.slice(0, MAX_HISTORY_ITEMS);
    });
  }

  const clearHistoryRecords = async () => {
    setHistoryClearError(null);
    try {
      await invoke('wakeup_clear_history');
      setUnsavedHistory([]);
      clearVisibleHistory();
    } catch (error) {
      setHistoryClearError(String(error));
    }
  };

  const getHistoryModelLabel = (modelId: string) =>
    modelById.get(modelId)?.displayName || getReadableModelLabel(modelId) || modelId;

  const resolveAccounts = (emails: string[]) =>
    emails
      .map((email) => accountByEmail.get(email.toLowerCase()))
      .filter((account): account is (typeof accounts)[number] => Boolean(account));

  const copyWakeupErrorText = async (text: string) => {
    try {
      await navigator.clipboard.writeText(text);
      setNotice({ text: t('wakeup.errorUi.copySuccess'), tone: 'success' });
    } catch (error) {
      console.error('复制唤醒错误信息失败:', error);
      setNotice({ text: t('wakeup.errorUi.copyFailed'), tone: 'error' });
    }
  };

  const buildWakeupDebugText = (payload: WakeupStructuredErrorPayload, record: WakeupHistoryRecord) => {
    const lines: string[] = [];
    if (payload.trajectoryId) lines.push(`Trajectory ID: ${payload.trajectoryId}`);
    if (typeof payload.errorCode === 'number') lines.push(`Error Code: ${payload.errorCode}`);
    if (payload.message) lines.push(`Message: ${payload.message}`);
    if (record.accountEmail) lines.push(`Account: ${maskAccountText(record.accountEmail)}`);
    if (record.modelId) lines.push(`Model: ${record.modelId}`);
    if (record.prompt) lines.push(`Prompt: ${record.prompt}`);
    if (payload.errorMessageJson) lines.push(`Error JSON: ${payload.errorMessageJson}`);
    if (payload.stepJson) lines.push(`Step JSON: ${payload.stepJson}`);
    return lines.join('\n');
  };

  const renderWakeupHistoryMessage = (record: WakeupHistoryRecord) => {
    const rawMessage = record.message || '';
    const payload = parseWakeupStructuredError(rawMessage);
    const plainText = getWakeupErrorDisplayText(rawMessage);
    if (!payload || record.success) {
      return record.success ? plainText : formatWakeupRuntimeError(plainText, t);
    }

    const kind = payload.kind || 'generic';
    const titleKey =
      kind === 'verification_required'
        ? 'wakeup.errorUi.verificationRequiredTitle'
        : kind === 'tos_violation' ? 'wakeup.errorUi.tosViolationTitle'
        : kind === 'quota'
          ? 'wakeup.errorUi.quotaTitle'
          : kind === 'temporary'
            ? 'wakeup.errorUi.temporaryTitle'
            : 'wakeup.errorUi.genericTitle';
    const shouldShowErrorCodeMeta = typeof payload.errorCode === 'number';
    const shouldShowTrajectoryMeta = Boolean(payload.trajectoryId);
    const validationUrl = formatGoogleValidationUrl(payload.validationUrl || '', record.accountEmail);

    return (
      <div className={`wakeup-error-panel is-${kind}`}>
        <div className="wakeup-error-title">{t(titleKey)}</div>
        <div className="wakeup-error-text">{plainText}</div>
        {shouldShowErrorCodeMeta || shouldShowTrajectoryMeta ? (
          <div className="wakeup-error-meta">
            {shouldShowErrorCodeMeta && (
              <span>{t('wakeup.errorUi.errorCode', { code: payload.errorCode })}</span>
            )}
            {shouldShowTrajectoryMeta && (
              <span>{t('wakeup.errorUi.trajectoryId', { id: payload.trajectoryId })}</span>
            )}
          </div>
        ) : null}
        <AntigravityErrorActions accountId={accountByEmail.get(record.accountEmail.toLowerCase())?.id}
          message={plainText} validationUrl={validationUrl} appealUrl={payload.appealUrl} />
        <div className="wakeup-error-actions">
          <button
            type="button"
            className="btn btn-secondary wakeup-error-btn"
            onClick={() => copyWakeupErrorText(buildWakeupDebugText(payload, record))}
          >
            {t('wakeup.errorUi.copyDebugInfo')}
          </button>
        </div>
      </div>
    );
  };

  const runImmediateTest = async () => {
    if (activeTestScopeIdRef.current) return;
    clearTestModalError();
    const models = testSelectedModels;
    if (models.length === 0) {
      reportTestModalError(t('wakeup.notice.testMissingModel'));
      return;
    }
    const selectedAccounts = resolveAccounts(testSelectedAccounts);
    if (selectedAccounts.length === 0) {
      reportTestModalError(t('wakeup.notice.testMissingAccount'));
      return;
    }

    const runToken = activeTestRunTokenRef.current + 1;
    const cancelScopeId = buildWakeupTestScopeId();
    activeTestRunTokenRef.current = runToken;
    activeTestScopeIdRef.current = cancelScopeId;
    setTesting(true);
    const trimmedPrompt = testCustomPrompt && testCustomPrompt.trim()
      ? testCustomPrompt.trim()
      : undefined;
    const promptText = trimmedPrompt || DEFAULT_PROMPT;
    const actions: {
      promise: Promise<WakeupInvokeResult>;
      accountEmail: string;
      modelId: string;
      startedAt: number;
    }[] = [];
    selectedAccounts.forEach((account) => {
      models.forEach((model) => {
        actions.push({
          accountEmail: account.email,
          modelId: model,
          startedAt: Date.now(),
          promise: withAntigravityRecovery(account.id, () => invoke<WakeupInvokeResult>('trigger_wakeup', {
            accountId: account.id,
            model,
            prompt: trimmedPrompt,
            maxOutputTokens: 0,
            cancelScopeId,
            transportMode: 'acp',
          }), () => activeTestScopeIdRef.current === cancelScopeId),
        });
      });
    });

    try {
      const results = await Promise.allSettled(actions.map((action) => action.promise));
      if (activeTestRunTokenRef.current !== runToken) {
        return;
      }

      const failed = results.filter((res): res is PromiseRejectedResult =>
        res.status === 'rejected' && !(res.reason instanceof AntigravityRecoveryCancelled));
      const timestamp = Date.now();
      const historyItems = results.map((result, index) => {
        const action = actions[index];
        let duration = Date.now() - action.startedAt;
        let message: string | undefined;
        if (result.status === 'fulfilled') {
          const value = result.value;
          if (typeof value.durationMs === 'number') {
            duration = value.durationMs;
          }
          message = formatWakeupMessage(action.modelId, value, duration, t);
        } else {
          message = formatErrorMessage(result.reason);
        }
        return {
          id: crypto.randomUUID ? crypto.randomUUID() : `${timestamp}-${index}`,
          timestamp,
          triggerType: 'manual' as HistoryTriggerType,
          triggerSource: 'manual' as HistoryTriggerSource,
          taskName: '',
          accountEmail: action.accountEmail,
          modelId: action.modelId,
          prompt: promptText,
          success: result.status === 'fulfilled',
          message,
          duration,
        };
      });
      if (historyItems.length > 0) {
        try {
          await invoke('wakeup_add_history', { items: historyItems });
          if (activeTestRunTokenRef.current !== runToken) {
            return;
          }
          refreshHistory();
        } catch (error) {
          console.error('写入唤醒历史失败:', error);
          if (activeTestRunTokenRef.current !== runToken) {
            return;
          }
          appendHistoryRecords(historyItems);
        }
      }
      if (activeTestRunTokenRef.current !== runToken) {
        return;
      }
      if (failed.length > 0) {
        const reason = formatErrorMessage(failed[0].reason);
        const runtimeError = isAntigravityPathMissingError(reason)
          ? t('appPath.modal.desc', { app: 'Antigravity IDE' })
          : formatWakeupRuntimeError(reason, t);
        setTestFailureEmail(actions[results.indexOf(failed[0])].accountEmail);
        reportTestModalError(
          parseWakeupStructuredError(reason) || runtimeError !== reason
            ? runtimeError
            : t('wakeup.notice.testFailed', { count: failed.length }),
        );
      } else if (results.every(result => result.status === 'fulfilled')) {
        clearTestModalError();
        setShowTestModal(false);
        setNotice({ text: t('wakeup.notice.testCompleted'), tone: 'success' });
      }
    } finally {
      if (activeTestRunTokenRef.current === runToken) {
        activeTestRunTokenRef.current = 0;
        activeTestScopeIdRef.current = null;
        setTesting(false);
      }
      invoke('wakeup_release_scope', { cancelScopeId }).catch((error) => {
        console.error('释放唤醒测试取消作用域失败:', error);
      });
    }
  };

  const describeTask = (task: WakeupTask) => {
    const schedule = task.schedule;
    if (typeof schedule.startupDelayMinutes === 'number') {
      if (schedule.startupDelayMinutes <= 0) {
        return t('settings.general.startupWakeupImmediate');
      }
      return `${t('wakeup.triggerSource.startup')} +${schedule.startupDelayMinutes}${t('settings.general.minutes')}`;
    }
    if (schedule.wakeOnReset) {
      return schedule.weeklyResetOnly
        ? t('wakeup.form.weeklyQuotaResetOnly')
        : t('wakeup.format.quotaResetCooldown', { minutes: normalizeQuotaResetCooldownMinutes(schedule.quotaResetCooldownMinutes) });
    }
    if (schedule.crontab) {
      return t('wakeup.format.crontab', { expr: schedule.crontab });
    }
    if (schedule.repeatMode === 'daily') {
      const times = schedule.dailyTimes.slice(0, 3).join(', ');
      const suffix = schedule.dailyTimes.length > 3 ? '...' : '';
      return t('wakeup.format.daily', { times, suffix });
    }
    if (schedule.repeatMode === 'weekly') {
      const dayLabels = schedule.weeklyDays.map((day) => {
        const key = WEEKDAY_KEYS[day] || WEEKDAY_KEYS[0];
        return t(`wakeup.weekdays.${key}`);
      });
      const days = dayLabels.join(', ');
      const times = schedule.weeklyTimes.slice(0, 3).join(', ');
      const suffix = schedule.weeklyTimes.length > 3 ? '...' : '';
      return t('wakeup.format.weekly', { days, times, suffix });
    }
    return t('wakeup.format.interval', {
      hours: schedule.intervalHours || 4,
      start: schedule.intervalStartTime,
      end: schedule.intervalEndTime,
    });
  };

  const getNextRunLabel = (task: WakeupTask, mode: TriggerMode, nextRun: Date | undefined) => {
    if (mode === 'startup') {
      const delayMinutes = normalizeStartupDelayMinutes(task.schedule.startupDelayMinutes) ?? 0;
      if (delayMinutes <= 0) {
        return t('settings.general.startupWakeupImmediate');
      }
      return `${t('wakeup.triggerSource.startup')} +${delayMinutes}${t('settings.general.minutes')}`;
    }
    if (nextRun) return formatRunTime(nextRun, locale, t);
    return t(mode === 'crontab' ? 'wakeup.format.invalidCrontab' : 'wakeup.format.none');
  };

  const openCreateModal = () => {
    setEditingTaskId(null);
    setFormName(t('wakeup.newTaskName'));
    setFormEnabled(true);
    setFormTriggerMode('scheduled');
    setFormRepeatMode('daily');
    setFormDailyTimes(['08:00']);
    setFormWeeklyDays([1, 2, 3, 4, 5]);
    setFormWeeklyTimes(['08:00']);
    setFormIntervalHours(4);
    setFormIntervalStart('07:00');
    setFormIntervalEnd('22:00');
    setFormSelectedModels(filteredModels.length ? [getPreferredAntigravityWakeupModelId(filteredModels)] : []);
    setFormSelectedAccounts(accountEmails.length ? [accountEmails[0]] : []);
    setFormAccountSearchQuery('');
    setFormTypeFilter([]);
    setFormTagFilter([]);
    setFormGroupFilter([]);
    setFormCustomPrompt('');
    setFormCrontab('');
    setFormCrontabError('');
    setFormStartupDelayMode('immediate');
    setFormStartupDelayMinutes('1');
    setFormExecutionMode('auto');
    setFormConfirmTimeoutMinutes(5);
    setFormTimeWindowEnabled(false);
    setFormWeeklyResetOnly(false);
    setFormQuotaResetCooldownMinutes(String(DEFAULT_QUOTA_RESET_COOLDOWN_MINUTES));
    setFormTimeWindowStart('09:00');
    setFormTimeWindowEnd('18:00');
    setFormFallbackTimes(['07:00']);
    setCustomDailyTime('');
    setCustomWeeklyTime('');
    setCustomFallbackTime('');
    clearFormError();
    setShowModal(true);
  };

  const openEditModal = (task: WakeupTask) => {
    const schedule = normalizeSchedule({ ...DEFAULT_SCHEDULE, ...task.schedule });
    const triggerMode = getTriggerMode(task);

    setEditingTaskId(task.id);
    setFormName(task.name);
    setFormEnabled(task.enabled);
    setFormTriggerMode(triggerMode);
    setFormRepeatMode(schedule.repeatMode);
    setFormDailyTimes([...schedule.dailyTimes]);
    setFormWeeklyDays([...schedule.weeklyDays]);
    setFormWeeklyTimes([...schedule.weeklyTimes]);
    setFormIntervalHours(schedule.intervalHours || 4);
    setFormIntervalStart(schedule.intervalStartTime || '07:00');
    setFormIntervalEnd(schedule.intervalEndTime || '22:00');
    setFormSelectedModels([...schedule.selectedModels]);
    setFormSelectedAccounts([...schedule.selectedAccounts]);
    setFormAccountSearchQuery('');
    setFormTypeFilter([]);
    setFormTagFilter([]);
    setFormGroupFilter([]);
    setFormCustomPrompt(schedule.customPrompt || '');
    setFormCrontab(schedule.crontab || '');
    setFormCrontabError('');
    const startupDelayMinutes = normalizeStartupDelayMinutes(schedule.startupDelayMinutes) ?? 0;
    setFormStartupDelayMode(startupDelayMinutes > 0 ? 'delayed' : 'immediate');
    setFormStartupDelayMinutes(String(startupDelayMinutes > 0 ? startupDelayMinutes : 1));
    setFormTimeWindowEnabled(Boolean(schedule.timeWindowEnabled));
    setFormWeeklyResetOnly(Boolean(schedule.weeklyResetOnly));
    setFormQuotaResetCooldownMinutes(String(normalizeQuotaResetCooldownMinutes(schedule.quotaResetCooldownMinutes)));
    setFormTimeWindowStart(schedule.timeWindowStart || '09:00');
    setFormTimeWindowEnd(schedule.timeWindowEnd || '18:00');
    setFormFallbackTimes(schedule.fallbackTimes?.length ? [...schedule.fallbackTimes] : ['07:00']);
    setFormExecutionMode(task.execution_mode || 'auto');
    setFormConfirmTimeoutMinutes(task.confirm_timeout_minutes || 5);
    setCustomDailyTime('');
    setCustomWeeklyTime('');
    setCustomFallbackTime('');
    clearFormError();
    setShowModal(true);
  };

  const toggleListValue = (
    list: string[],
    value: string,
    options?: { allowEmpty?: boolean }
  ) => {
    if (list.includes(value)) {
      const next = list.filter((item) => item !== value);
      if (next.length === 0 && !options?.allowEmpty) return list;
      return next;
    }
    return [...list, value];
  };

  const toggleTestTypeFilterValue = useCallback((value: string) => {
    setTestTypeFilter((prev) => {
      if (prev.includes(value as AccountFilterType)) {
        return prev.filter((item) => item !== value);
      }
      return [...prev, value as AccountFilterType];
    });
  }, []);

  const clearTestTypeFilter = useCallback(() => {
    setTestTypeFilter([]);
  }, []);

  const toggleTestTagFilterValue = useCallback((value: string) => {
    setTestTagFilter((prev) => {
      if (prev.includes(value)) {
        return prev.filter((item) => item !== value);
      }
      return [...prev, value];
    });
  }, []);

  const clearTestTagFilter = useCallback(() => {
    setTestTagFilter([]);
  }, []);

  const toggleTestGroupFilterValue = useCallback((value: string) => {
    setTestGroupFilter((prev) => {
      if (prev.includes(value)) {
        return prev.filter((item) => item !== value);
      }
      return [...prev, value];
    });
  }, []);

  const clearTestGroupFilter = useCallback(() => {
    setTestGroupFilter([]);
  }, []);

  const selectVisibleTestAccounts = useCallback(() => {
    setTestSelectedAccounts((prev) => {
      const next = new Set(prev);
      filteredTestAccountEmails.forEach((email) => next.add(email));
      return Array.from(next);
    });
  }, [filteredTestAccountEmails]);

  const clearVisibleTestAccounts = useCallback(() => {
    setTestSelectedAccounts((prev) => {
      if (prev.length === 0) return prev;
      const next = new Set(prev);
      filteredTestAccountEmails.forEach((email) => next.delete(email));
      return Array.from(next);
    });
  }, [filteredTestAccountEmails]);

  const toggleAllTestAccountsSelection = useCallback(() => {
    if (filteredTestAccountEmails.length === 0) return;
    if (allVisibleTestAccountsSelected) {
      clearVisibleTestAccounts();
      return;
    }
    selectVisibleTestAccounts();
  }, [
    allVisibleTestAccountsSelected,
    clearVisibleTestAccounts,
    filteredTestAccountEmails.length,
    selectVisibleTestAccounts,
  ]);

  const toggleFormTypeFilterValue = useCallback((value: string) => {
    setFormTypeFilter((prev) => {
      if (prev.includes(value as AccountFilterType)) {
        return prev.filter((item) => item !== value);
      }
      return [...prev, value as AccountFilterType];
    });
  }, []);

  const clearFormTypeFilter = useCallback(() => {
    setFormTypeFilter([]);
  }, []);

  const toggleFormTagFilterValue = useCallback((value: string) => {
    setFormTagFilter((prev) => {
      if (prev.includes(value)) {
        return prev.filter((item) => item !== value);
      }
      return [...prev, value];
    });
  }, []);

  const clearFormTagFilter = useCallback(() => {
    setFormTagFilter([]);
  }, []);

  const toggleFormGroupFilterValue = useCallback((value: string) => {
    setFormGroupFilter((prev) => {
      if (prev.includes(value)) {
        return prev.filter((item) => item !== value);
      }
      return [...prev, value];
    });
  }, []);

  const clearFormGroupFilter = useCallback(() => {
    setFormGroupFilter([]);
  }, []);

  const selectVisibleFormAccounts = useCallback(() => {
    setFormSelectedAccounts((prev) => {
      const selected = new Set(prev.map(wakeupAccountKey));
      const next = [...prev];
      for (const email of filteredFormAccountEmails) {
        const key = wakeupAccountKey(email);
        if (selected.has(key)) continue;
        selected.add(key);
        next.push(email);
      }
      return next;
    });
  }, [filteredFormAccountEmails]);

  const clearVisibleFormAccounts = useCallback(() => {
    const visible = new Set(filteredFormAccountEmails.map(wakeupAccountKey));
    setFormSelectedAccounts((prev) => prev.filter((email) => !visible.has(wakeupAccountKey(email))));
  }, [filteredFormAccountEmails]);

  const toggleAllFormAccountsSelection = useCallback(() => {
    if (filteredFormAccountEmails.length === 0) return;
    if (allVisibleFormAccountsSelected) {
      clearVisibleFormAccounts();
      return;
    }
    selectVisibleFormAccounts();
  }, [
    allVisibleFormAccountsSelected,
    clearVisibleFormAccounts,
    filteredFormAccountEmails.length,
    selectVisibleFormAccounts,
  ]);

  const getPendingCustomTime = (mode: 'daily' | 'weekly' | 'fallback') => {
    if (mode === 'daily') return normalizeTimeInput(customDailyTime);
    if (mode === 'weekly') return normalizeTimeInput(customWeeklyTime);
    return normalizeTimeInput(customFallbackTime);
  };

  const hasPendingCustomTime = (mode: 'daily' | 'weekly' | 'fallback') =>
    Boolean(getPendingCustomTime(mode));

  const toggleTimeSelection = (time: string, mode: 'daily' | 'weekly' | 'fallback') => {
    if (mode === 'daily') {
      const hasPending = hasPendingCustomTime('daily');
      setFormDailyTimes((prev) => {
        if (prev.includes(time)) {
          if (prev.length <= 1 && !hasPending) return prev;
          return prev.filter((item) => item !== time).sort();
        }
        return [...prev, time].sort();
      });
      return;
    }
    if (mode === 'weekly') {
      const hasPending = hasPendingCustomTime('weekly');
      setFormWeeklyTimes((prev) => {
        if (prev.includes(time)) {
          if (prev.length <= 1 && !hasPending) return prev;
          return prev.filter((item) => item !== time).sort();
        }
        return [...prev, time].sort();
      });
      return;
    }
    const hasPending = hasPendingCustomTime('fallback');
    setFormFallbackTimes((prev) => {
      if (prev.includes(time)) {
        if (prev.length <= 1 && !hasPending) return prev;
        return prev.filter((item) => item !== time).sort();
      }
      return [...prev, time].sort();
    });
  };

  const addCustomTime = (value: string, mode: 'daily' | 'weekly' | 'fallback') => {
    const normalized = normalizeTimeInput(value);
    if (!normalized) return;
    if (mode === 'daily') {
      setFormDailyTimes((prev) => Array.from(new Set([...prev, normalized])).sort());
    } else if (mode === 'weekly') {
      setFormWeeklyTimes((prev) => Array.from(new Set([...prev, normalized])).sort());
    } else {
      setFormFallbackTimes((prev) => Array.from(new Set([...prev, normalized])).sort());
    }
  };

  const toggleDaySelection = (day: number) => {
    setFormWeeklyDays((prev) => {
      if (prev.includes(day)) {
        if (prev.length <= 1) return prev;
        return prev.filter((item) => item !== day);
      }
      return [...prev, day];
    });
  };

  const applyQuickDays = (preset: 'workdays' | 'weekend' | 'all') => {
    if (preset === 'workdays') setFormWeeklyDays([1, 2, 3, 4, 5]);
    if (preset === 'weekend') setFormWeeklyDays([0, 6]);
    if (preset === 'all') setFormWeeklyDays([0, 1, 2, 3, 4, 5, 6]);
  };

  const getEffectiveTimesForPreview = (mode: 'daily' | 'weekly') => {
    const base = mode === 'daily' ? [...formDailyTimes] : [...formWeeklyTimes];
    const pending = getPendingCustomTime(mode);
    if (pending && !base.includes(pending)) {
      base.push(pending);
    }
    return base.sort();
  };

  /**
   * 确保配额刷新间隔满足最小要求
   * 用于配额重置模式，确保数据足够实时
   */
  const ensureMinRefreshInterval = async (minMinutes: number) => {
    try {
      const config = await invoke<WakeupGeneralConfig>('get_general_config');
      
      // 如果刷新间隔大于最小值（或禁用），自动调整
      if (config.auto_refresh_minutes < 0 || config.auto_refresh_minutes > minMinutes) {
        const oldValue = config.auto_refresh_minutes;
        
        // 更新配置
        await invoke('save_refresh_interval_config', {
          autoRefreshMinutes: minMinutes,
        });
        
        // 触发配置更新事件（让 useAutoRefresh 重新设置定时器）
        window.dispatchEvent(new Event('config-updated'));
        
        // 通知用户
        const oldText = oldValue < 0 ? t('wakeup.refreshInterval.disabled') : `${oldValue} ${t('wakeup.refreshInterval.minutes')}`;
        const newText = `${minMinutes} ${t('wakeup.refreshInterval.minutes')}`;
        
        setNotice({
          text: t('wakeup.notice.refreshIntervalAdjusted', { old: oldText, new: newText }),
          tone: 'success',
        });
      }
    } catch (error) {
      console.error('[WakeupTasks] 调整刷新间隔失败:', error);
    }
  };

  const validateCrontabInput = async (expr: string, options?: { showSuccess?: boolean }) => {
    const showSuccess = options?.showSuccess ?? false;
    validation.clear();
    const trimmed = expr.trim();
    if (!trimmed) {
      setFormCrontabError('');
      validation.report('crontab', t('wakeup.notice.crontabRequired'));
      return false;
    }
    try {
      await invoke('wakeup_validate_crontab', { expr: trimmed });
      setFormCrontabError(showSuccess ? t('wakeup.notice.crontabValid') : '');
      return true;
    } catch (error) {
      console.error('[WakeupTasks] 校验 crontab 失败:', error);
      setFormCrontabError('');
      validation.report('crontab', t('wakeup.notice.crontabInvalid'));
      return false;
    }
  };

  const handleSaveTask = async () => {
    if (savingTask) return;
    validation.clear();
    clearFormError();
    if (formTriggerMode === 'quota_reset' && !formWeeklyResetOnly &&
      !isValidQuotaResetCooldownMinutes(Number(formQuotaResetCooldownMinutes))) {
      validation.report('quotaResetDelay', t('wakeup.form.quotaResetCooldownInvalid', {
        min: DEFAULT_QUOTA_RESET_COOLDOWN_MINUTES, max: MAX_QUOTA_RESET_COOLDOWN_MINUTES,
      }));
      return;
    }
    const name = formName.trim();
    if (!name) {
      validation.report('name', t('wakeup.notice.nameRequired'));
      return;
    }
    if (formSelectedAccounts.length === 0) {
      validation.report('accounts', t('wakeup.notice.accountRequired'));
      return;
    }
    if (formSelectedModels.length === 0) {
      validation.report('model', t('wakeup.notice.modelRequired'));
      return;
    }
    if (formTriggerMode === 'crontab' && !formCrontab.trim()) {
      setFormCrontabError('');
      validation.report('crontab', t('wakeup.notice.crontabRequired'));
      return;
    }
    if (formTriggerMode === 'crontab') {
      const valid = await validateCrontabInput(formCrontab, { showSuccess: false });
      if (!valid) {
        return;
      }
    }

    const resolvedDailyTimes = [...formDailyTimes];
    const pendingDailyTime = getPendingCustomTime('daily');
    if (
      formTriggerMode === 'scheduled' &&
      formRepeatMode === 'daily' &&
      pendingDailyTime &&
      !resolvedDailyTimes.includes(pendingDailyTime)
    ) {
      resolvedDailyTimes.push(pendingDailyTime);
    }
    resolvedDailyTimes.sort();

    const resolvedWeeklyTimes = [...formWeeklyTimes];
    const pendingWeeklyTime = getPendingCustomTime('weekly');
    if (
      formTriggerMode === 'scheduled' &&
      formRepeatMode === 'weekly' &&
      pendingWeeklyTime &&
      !resolvedWeeklyTimes.includes(pendingWeeklyTime)
    ) {
      resolvedWeeklyTimes.push(pendingWeeklyTime);
    }
    resolvedWeeklyTimes.sort();

    const resolvedFallbackTimes = [...formFallbackTimes];
    const pendingFallbackTime = getPendingCustomTime('fallback');
    if (
      formTriggerMode === 'quota_reset' &&
      formTimeWindowEnabled &&
      pendingFallbackTime &&
      !resolvedFallbackTimes.includes(pendingFallbackTime)
    ) {
      resolvedFallbackTimes.push(pendingFallbackTime);
    }
    resolvedFallbackTimes.sort();

    const startupDelayMinutes =
      formTriggerMode === 'startup'
        ? formStartupDelayMode === 'delayed'
          ? Math.min(
              MAX_STARTUP_DELAY_MINUTES,
              Math.max(1, Number(formStartupDelayMinutes) || 1),
            )
          : 0
        : undefined;

    const schedule = normalizeSchedule({
      ...DEFAULT_SCHEDULE,
      repeatMode: formRepeatMode,
      dailyTimes: resolvedDailyTimes,
      weeklyDays: formWeeklyDays,
      weeklyTimes: resolvedWeeklyTimes,
      intervalHours: formIntervalHours,
      intervalStartTime: formIntervalStart,
      intervalEndTime: formIntervalEnd,
      selectedModels: formSelectedModels,
      transportMode: 'acp',
      selectedAccounts: formSelectedAccounts,
      crontab: formTriggerMode === 'crontab' ? formCrontab.trim() : undefined,
      wakeOnReset: formTriggerMode === 'quota_reset',
      weeklyResetOnly: formTriggerMode === 'quota_reset' && formWeeklyResetOnly ? true : undefined,
      quotaResetCooldownMinutes: formTriggerMode === 'quota_reset' && !formWeeklyResetOnly
        ? Number(formQuotaResetCooldownMinutes) : undefined,
      startupDelayMinutes,
      customPrompt: formCustomPrompt.trim() || undefined,
      maxOutputTokens: 0,
      timeWindowEnabled: formTriggerMode === 'quota_reset' ? formTimeWindowEnabled : false,
      timeWindowStart:
        formTriggerMode === 'quota_reset' && formTimeWindowEnabled
          ? formTimeWindowStart
          : undefined,
      timeWindowEnd:
        formTriggerMode === 'quota_reset' && formTimeWindowEnabled
          ? formTimeWindowEnd
          : undefined,
      fallbackTimes:
        formTriggerMode === 'quota_reset' && formTimeWindowEnabled
          ? resolvedFallbackTimes
          : undefined,
    });

    const now = Date.now();
    const baseTask: WakeupTask = {
      id: editingTaskId || (crypto.randomUUID ? crypto.randomUUID() : String(Date.now())),
      name,
      enabled: formEnabled,
      createdAt: editingTaskId
        ? tasksRef.current.find((task) => task.id === editingTaskId)?.createdAt || now
        : now,
      lastRunAt: editingTaskId
        ? tasksRef.current.find((task) => task.id === editingTaskId)?.lastRunAt
        : undefined,
      schedule,
      execution_mode: formExecutionMode,
      confirm_timeout_minutes: formExecutionMode === 'confirm' ? formConfirmTimeoutMinutes : 5,
    };

    setSavingTask(true);
    try {
      await updateRules((current) => ({
        ...current,
        tasks: current.tasks.some((task) => task.id === baseTask.id)
          ? current.tasks.map((task) => task.id === baseTask.id ? baseTask : task)
          : [baseTask, ...current.tasks],
      }));
    } catch (error) {
      reportFormError(t('wakeup.notice.stateSaveFailed', { error: formatErrorMessage(error) }));
      return;
    } finally {
      setSavingTask(false);
    }

    // 如果启用了配额重置模式，确保刷新间隔满足最小要求
    if (formEnabled && formTriggerMode === 'quota_reset') {
      await ensureMinRefreshInterval(2);
    }

    setShowModal(false);
    setNotice({ text: t('wakeup.notice.taskSaved', { name }), tone: 'success' });
  };

  const acpStatus = acpRuntimeStatus !== 'ready' && (
    <p className="wakeup-hint" role="status">
      {t(acpRuntimeStatus === 'checking' ? 'common.loading' : 'wakeup.errorUi.acpCliUnavailable')}
    </p>
  );

  const openTestModal = () => {
    setTestAccountSearchQuery('');
    setTestTypeFilter([]);
    setTestTagFilter([]);
    setTestGroupFilter([]);
    setShowTestModal(true);
  };

  const openHistoryModal = () => {
    setHistoryClearError(null);
    refreshHistory();
    setShowHistoryModal(true);
  };

  const handleDeleteTask = async (taskId: string) => {
    const task = tasks.find((item) => item.id === taskId);
    if (!task) return;
    const confirmed = await confirmDialog(t('wakeup.dialogs.deleteConfirm', { name: task.name }));
    if (!confirmed) return;
    void updateRules((current) => ({
      ...current,
      tasks: current.tasks.filter((item) => item.id !== taskId),
    })).catch(reportRulesSaveError);
  };

  const handleToggleTask = (taskId: string) => {
    void updateRules((current) => ({
      ...current,
      tasks: current.tasks.map((task) => task.id === taskId ? { ...task, enabled: !task.enabled } : task),
    })).catch(reportRulesSaveError);
  };

  const handleToggleWakeup = async (event?: React.MouseEvent) => {
    event?.preventDefault();
    try {
      await updateRules((current) => ({ ...current, enabled: !current.enabled }));
      setNotice({ text: t(rulesRef.current?.enabled ? 'wakeup.notice.featureOn' : 'wakeup.notice.featureOff') });
    } catch (error) {
      reportRulesSaveError(error);
    }
  };

  const previewSchedule = useMemo(() => {
    if (formTriggerMode !== 'scheduled') return [];
    const config = normalizeSchedule({
      ...DEFAULT_SCHEDULE,
      repeatMode: formRepeatMode,
      dailyTimes: getEffectiveTimesForPreview('daily'),
      weeklyDays: formWeeklyDays,
      weeklyTimes: getEffectiveTimesForPreview('weekly'),
      intervalHours: formIntervalHours,
      intervalStartTime: formIntervalStart,
      intervalEndTime: formIntervalEnd,
    });
    return calculateNextRuns(config, 5);
  }, [
    formTriggerMode,
    formRepeatMode,
    formDailyTimes,
    customDailyTime,
    formWeeklyDays,
    formWeeklyTimes,
    customWeeklyTime,
    formIntervalHours,
    formIntervalStart,
    formIntervalEnd,
  ]);

  const previewCrontab = useMemo(() => {
    if (formTriggerMode !== 'crontab') return [];
    if (!formCrontab.trim()) return [];
    return calculateCrontabNextRuns(formCrontab, 5);
  }, [formTriggerMode, formCrontab]);

  const triggerSourceLabel = (source: HistoryTriggerSource) => {
    switch (source) {
      case 'scheduled':
        return t('wakeup.triggerSource.scheduled');
      case 'crontab':
        return t('wakeup.triggerSource.crontab');
      case 'quota_reset':
        return t('wakeup.triggerSource.quotaReset');
      case 'startup':
        return t('wakeup.triggerSource.startup');
      case 'manual':
        return t('wakeup.triggerSource.manual');
      default:
        return t('wakeup.triggerSource.unknown');
    }
  };

  return (
    <main className="main-content wakeup-page accounts-page">
      <OverviewTabsHeader
        active="wakeup"
        onNavigate={onNavigate}
        subtitle={t('wakeup.subtitle')}
      />
      <div className="toolbar wakeup-toolbar">
        <div className="toolbar-left">
          <div className={`wakeup-global-toggle ${wakeupEnabled ? 'is-on' : 'is-off'}`}>
            <span className="toggle-label">{t('wakeup.globalToggle')}</span>
            <span className={`pill ${wakeupEnabled ? 'pill-success' : 'pill-secondary'}`}>
              {wakeupEnabled ? t('wakeup.statusEnabled') : t('wakeup.statusDisabled')}
            </span>
            <label className="wakeup-switch" onClick={handleToggleWakeup}>
              <input
                type="checkbox"
                checked={wakeupEnabled}
                aria-label={t('wakeup.globalToggle')}
                aria-describedby="wakeup-network-notice"
                readOnly
              />
              <span className="wakeup-slider" />
            </label>
          </div>
        </div>
        <div className="toolbar-right">
          <button className="btn btn-primary" onClick={openCreateModal}>
            <Plus size={16} /> {t('wakeup.newTask')}
          </button>
          <QuickActions variant="tools" scope="antigravity.wakeup.tools">
            <button data-quick="test"
              className="btn btn-secondary"
              onClick={openTestModal}
            >
              {t('wakeup.runTest')}
            </button>
            <button data-quick="history" className="btn btn-secondary" onClick={openHistoryModal}>
              {historyRecords.length > 0 && !historyMigrating && !historyReadError
                ? t('wakeup.historyCount', { count: historyRecords.length })
                : t('wakeup.history')}
            </button>
            {accounts.length === 0 && (
              <button data-quick="add" className="btn btn-secondary" onClick={() => onNavigate?.('overview')}>
                {t('wakeup.gotoAddAccount')}
              </button>
            )}
          </QuickActions>
        </div>
      </div>

      <p className="wakeup-hint" id="wakeup-network-notice">{t('wakeup.networkNotice')}</p>

      {notice && (
        <div className={`action-message${notice.tone ? ` ${notice.tone}` : ''}`}>
          <span className="action-message-text">{notice.text}</span>
          <button className="action-message-close" onClick={() => setNotice(null)} aria-label={t('common.close')}>
            <X size={14} />
          </button>
        </div>
      )}

      {rulesLoading && tasks.length === 0 ? (
        <p className="wakeup-hint" role="status">{t('common.loading')}</p>
      ) : tasks.length === 0 ? (
        <div className="empty-state">
          <div className="icon">
            <Power size={40} />
          </div>
          <h3>{t('wakeup.emptyTitle')}</h3>
          <p>{t('wakeup.emptyDesc')}</p>
          <button className="btn btn-primary" onClick={openCreateModal}>
            <Plus size={18} /> {t('wakeup.newTask')}
          </button>
        </div>
      ) : (
        <WakeupTaskGrid items={buildWakeupTaskQueue(tasks)} enabled={({ task }) => task.enabled}
          keywords={({ task }) => [task.name, ...task.schedule.selectedModels.flatMap(id =>
            [id, modelById.get(id)?.displayName || getReadableModelLabel(id)])]}>
          {({ task, mode, nextRun }) => {
            const modelLabels = task.schedule.selectedModels.map(
              (id) => modelById.get(id)?.displayName || getReadableModelLabel(id)
            );
            const accountLabels = task.schedule.selectedAccounts.map((email) => maskAccountText(email));
            return (
              <div
                key={task.id}
                className={`wakeup-task-card ${task.enabled ? '' : 'is-disabled'}`}
              >
                <div className="wakeup-task-header">
                  <div className="wakeup-task-title">
                    <span title={task.name}>{task.name}</span>
                    {task.enabled ? (
                      <span className="pill pill-success">{t('wakeup.statusEnabled')}</span>
                    ) : (
                      <span className="pill pill-secondary">{t('wakeup.statusDisabled')}</span>
                    )}
                  </div>
                  <div className="wakeup-task-actions">
                    <button
                      className="btn btn-secondary icon-only"
                      onClick={() => openEditModal(task)}
                      title={t('wakeup.edit')}
                    >
                      <Pencil size={14} />
                    </button>
                    <QuickActions variant="card" scope="antigravity.wakeup.card" priority={['toggle']}>
                      <button data-quick="toggle"
                        className="btn btn-secondary icon-only"
                        onClick={() => handleToggleTask(task.id)}
                        title={task.enabled ? t('wakeup.statusDisabled') : t('wakeup.statusEnabled')}
                      >
                        <Power size={14} />
                      </button>
                      <button data-quick="delete" data-quick-menu
                        className="btn btn-danger icon-only"
                        onClick={() => handleDeleteTask(task.id)}
                        title={t('common.delete')}
                      >
                        <Trash2 size={14} />
                      </button>
                    </QuickActions>
                  </div>
                </div>
                <div className="wakeup-task-meta">
                  <span>{describeTask(task)}</span>
                </div>
                <div className="wakeup-task-meta">
                  <span>{t('wakeup.taskCard.accountsCount', { count: task.schedule.selectedAccounts.length })}</span>
                  <span>{t('wakeup.taskCard.modelsCount', { count: task.schedule.selectedModels.length })}</span>
                </div>
                <div className="wakeup-task-meta">
                  {accountLabels.length > 0 ? <TaskAccounts platform="antigravity" names={accountLabels}
                    plan={index => {
                      const email = task.schedule.selectedAccounts[index];
                      const plan = getAntigravityTierBadge(accountByEmail.get(email.toLowerCase())?.quota);
                      return { planLabel: plan.label, planClass: plan.className };
                    }} /> : <span>
                      {t('wakeup.taskCard.accountsLabel', {
                        preview: formatSelectionPreview(accountLabels, 2, t),
                      })}
                    </span>}
                  <span>
                    {t('wakeup.taskCard.modelsLabel', {
                      preview: formatSelectionPreview(modelLabels, 2, t),
                    })}
                  </span>
                </div>
                <div className="wakeup-task-meta">
                  <span>
                    {t('wakeup.taskCard.lastRun', { time: formatDateTime(task.lastRunAt, locale, t) })}
                  </span>
                  <span>{t('wakeup.taskCard.nextRun', { time: getNextRunLabel(task, mode, nextRun) })}</span>
                </div>
              </div>
            );
          }}
        </WakeupTaskGrid>
      )}

      {showTestModal && (
        <div className="modal-overlay">
          <div
            ref={testDialog} tabIndex={-1} role="dialog" aria-modal="true" aria-labelledby="ag-wakeup-test-title"
            className="modal wakeup-modal wakeup-test-modal"
            onClick={(event) => event.stopPropagation()}
          >
            <div className="modal-header">
              <h2 id="ag-wakeup-test-title">{t('wakeup.dialogs.testTitle')}</h2>
              <button
                className="modal-close"
                onClick={closeTestModal}
                aria-label={t('common.close', '关闭')}
              >
                <X />
              </button>
            </div>
            <div className="modal-body">
              {acpStatus}
              <div className="wakeup-form-group">
                <label>{t('wakeup.test.modelsLabel')}</label>
                <div className="wakeup-chip-list">
                  {modelsLoading && <span className="wakeup-hint">{t('common.loading')}</span>}
                  {!modelsLoading && filteredModels.length === 0 && (
                    <span className="wakeup-hint">{t('wakeup.form.modelsEmpty')}</span>
                  )}
                  {!modelsLoading &&
                    filteredModels.map((model) => (
                      <button
                        key={model.id}
                        type="button"
                        className={`wakeup-chip ${testSelectedModels.includes(model.id) ? 'selected' : ''}`}
                        aria-pressed={testSelectedModels.includes(model.id)}
                        onClick={() =>
                          setTestSelectedModels((prev) => toggleListValue(prev, model.id, { allowEmpty: true }))
                        }
                      >
                        {model.displayName}
                      </button>
                    ))}
                </div>
              </div>
              <div className="wakeup-form-group">
                <label>{t('wakeup.test.accountsLabel')}</label>
                <p className="wakeup-hint">{t('wakeup.test.accountsHint')}</p>
                <div className="wakeup-account-selector">
                  <div className="verification-account-select-all wakeup-account-select-toolbar">
                    <label className="verification-checkbox-row verification-checkbox-row-head">
                      <input
                        ref={testAccountSelectAllRef}
                        type="checkbox"
                        className="verification-checkbox-input"
                        checked={allVisibleTestAccountsSelected}
                        disabled={filteredTestAccountEmails.length === 0}
                        onChange={toggleAllTestAccountsSelection}
                      />
                      <span className="verification-checkbox-ui" aria-hidden="true" />
                      <span className="verification-checkbox-label">{t('wakeup.verification.actions.selectAllAccounts')}</span>
                    </label>
                    <div className="verification-account-search-wrap wakeup-account-search-wrap">
                      <input
                        type="text"
                        className="verification-account-search"
                        placeholder={t('accounts.search')}
                        value={testAccountSearchQuery}
                        onChange={(event) => setTestAccountSearchQuery(event.target.value)}
                      />
                    </div>
                    <div className="verification-account-filters wakeup-account-filter-row">
                      <MultiSelectFilterDropdown
                        options={typeFilterOptions}
                        selectedValues={testTypeFilter}
                        allLabel={t('wakeup.verification.filters.typeShort')}
                        filterLabel={t('wakeup.verification.filters.typeShort')}
                        clearLabel={t('accounts.clearFilter')}
                        emptyLabel={t('common.none')}
                        ariaLabel={t('wakeup.verification.filters.typeShort')}
                        onToggleValue={toggleTestTypeFilterValue}
                        onClear={clearTestTypeFilter}
                      />
                      <MultiSelectFilterDropdown
                        options={availableFilterTagOptions}
                        selectedValues={testTagFilter}
                        allLabel={t('wakeup.verification.filters.tagsShort')}
                        filterLabel={t('wakeup.verification.filters.tagsShort')}
                        clearLabel={t('accounts.clearFilter')}
                        emptyLabel={t('accounts.noAvailableTags')}
                        ariaLabel={t('wakeup.verification.filters.tagsShort')}
                        onToggleValue={toggleTestTagFilterValue}
                        onClear={clearTestTagFilter}
                      />
                      <MultiSelectFilterDropdown
                        options={groupFilterOptions}
                        selectedValues={testGroupFilter}
                        allLabel={t('wakeup.verification.filters.groupsShort')}
                        filterLabel={t('wakeup.verification.filters.groupsShort')}
                        clearLabel={t('accounts.clearFilter')}
                        emptyLabel={t('accounts.groups.noGroups')}
                        ariaLabel={t('wakeup.verification.filters.groupsShort')}
                        onToggleValue={toggleTestGroupFilterValue}
                        onClear={clearTestGroupFilter}
                      />
                    </div>
                    <span className="verification-account-select-count wakeup-account-select-count">
                      {testSelectedVisibleAccountsCount}/{filteredTestAccountEmails.length}
                      {filteredTestAccountEmails.length !== accountEmails.length
                        ? ` · ${testSelectedAccounts.length}/${accountEmails.length}`
                        : ''}
                    </span>
                  </div>
                  <div className="verification-account-list wakeup-account-list">
                    {accountEmails.length === 0 ? (
                      <span className="wakeup-hint wakeup-account-empty">{t('wakeup.form.accountsEmpty')}</span>
                    ) : filteredTestAccounts.length === 0 ? (
                      <span className="wakeup-hint wakeup-account-empty">{t('accounts.noMatch.title')}</span>
                    ) : (
                      filteredTestAccounts.map((account) => {
                        const maskedEmail = maskAccountText(account.email);
                        const isSelected = testSelectedAccountSet.has(account.email);
                        const planBadge = getAntigravityTierBadge(account.quota);
                        return (
                          <label
                            key={account.id}
                            className={`verification-account-item ${isSelected ? 'selected' : ''}`}
                          >
                            <input
                              type="checkbox"
                              className="verification-checkbox-input"
                              checked={isSelected}
                              onChange={() =>
                                setTestSelectedAccounts((prev) =>
                                  toggleListValue(prev, account.email, { allowEmpty: true }),
                                )
                              }
                            />
                            <span className="verification-checkbox-ui" aria-hidden="true" />
                            <span className="verification-account-item-email" title={maskedEmail}>
                              {maskedEmail}
                            </span>
                            {planBadge && (
                              <span className={`tier-badge ${planBadge.className}`} title={planBadge.rawTier || planBadge.label}>
                                {planBadge.label}
                              </span>
                            )}
                          </label>
                        );
                      })
                    )}
                  </div>
                </div>
              </div>
              <div className="wakeup-form-group">
                <label>{t('wakeup.form.customPrompt')}</label>
                <input
                  className="wakeup-input"
                  value={testCustomPrompt}
                  onChange={(event) => setTestCustomPrompt(event.target.value)}
                  placeholder={t('wakeup.form.promptPlaceholder', { word: DEFAULT_PROMPT })}
                  maxLength={100}
                />
                <p className="wakeup-hint">{t('wakeup.form.promptHint', { word: DEFAULT_PROMPT })}</p>
              </div>
              <p className="wakeup-hint">{t('wakeup.form.acpTokenLimit')}</p>
              {testDetail ? (
                <DiagnosticDialog title={t('common.operationFailedTitle')} onClose={clearTestModalError}>
                  {testDetail.message && <div className="diagnostic-dialog-message" role="alert">{testDetail.message}</div>}
                  <AntigravityErrorActions accountId={accountByEmail.get(testFailureEmail?.toLowerCase() ?? '')?.id}
                    message={testDetail.message} appealUrl={testDetail.appealUrl}
                    validationUrl={formatGoogleValidationUrl(testDetail.validationUrl || '', testFailureEmail)} />
                </DiagnosticDialog>
              ) : (
                <ModalErrorMessage message={testModalError} position="bottom" scrollKey={testModalErrorScrollKey} />
              )}
            </div>
            <div className="modal-footer">
              <button className="btn btn-secondary" onClick={closeTestModal}>
                {t('common.cancel')}
              </button>
              <button
                className="btn btn-primary"
                onClick={runImmediateTest}
                disabled={testing || filteredModels.length === 0 || accountEmails.length === 0}
              >
                {testing ? t('wakeup.test.testing') : t('wakeup.test.start')}
              </button>
            </div>
          </div>
        </div>
      )}

      {showHistoryModal && (
        <div className="modal-overlay">
          <div
            ref={historyDialog} tabIndex={-1} role="dialog" aria-modal="true" aria-labelledby="ag-wakeup-history-title"
            className="modal wakeup-modal wakeup-history-modal"
            onClick={(event) => event.stopPropagation()}
          >
            <div className="modal-header">
              <h2 id="ag-wakeup-history-title">{t('wakeup.dialogs.historyTitle')}</h2>
              <button
                className="modal-close"
                onClick={() => setShowHistoryModal(false)}
                aria-label={t('common.close', '关闭')}
              >
                <X />
              </button>
            </div>
            <div className="modal-body">
              {historyMigrating && <p className="wakeup-hint" role="status">{t('common.historyRestoring')}</p>}
              {historyLoading && !historyMigrating && historyRecords.length === 0 && (
                <p className="wakeup-hint" role="status">{t('common.loading')}</p>
              )}
              {historyReadError && (
                <div role="alert">
                  <p className="wakeup-hint">{historyReadError === LOCAL_HISTORY_TIMEOUT
                    ? t('common.dataQueryBusy') : historyReadError}</p>
                  <button type="button" className="btn btn-secondary btn-sm" onClick={() => refreshHistory(true)}>
                    {t('common.retry')}
                  </button>
                </div>
              )}
              {historyClearError && <p className="wakeup-hint" role="alert">{historyClearError}</p>}
              {historyRecords.length === 0 ? (
                !historyLoading && !historyMigrating && !historyReadError
                  && <p className="wakeup-hint">{t('wakeup.historyEmpty')}</p>
              ) : (
                <ul className="wakeup-history-list">
                  {historyRecords.map((record) => (
                    <li
                      key={record.id}
                      className={`wakeup-history-item ${record.success ? 'is-success' : 'is-failed'}`}
                    >
                      <div className="wakeup-history-main">
                        <span className="wakeup-history-status">
                          {record.success ? t('common.success') : t('common.failed')}
                        </span>
                        <span className="wakeup-history-time">
                          {formatDateTime(record.timestamp, locale, t)}
                        </span>
                        <span className={`wakeup-history-badge ${record.triggerType}`}>
                          {triggerSourceLabel(record.triggerSource)}
                        </span>
                        {record.taskName && record.triggerSource !== 'manual' && (
                          <span className="wakeup-history-task">{record.taskName}</span>
                        )}
                      </div>
                      <div className="wakeup-history-meta">
                        <span>{getHistoryModelLabel(record.modelId)}</span>
                        <span>{maskAccountText(record.accountEmail)}</span>
                        {record.duration ? <span>{record.duration}ms</span> : null}
                      </div>
                      {record.prompt && (
                        <div className="wakeup-history-prompt">
                          {t('wakeup.historyPromptLabel', { prompt: record.prompt })}
                        </div>
                      )}
                      {record.message && (
                        <div className="wakeup-history-message">
                          {renderWakeupHistoryMessage(record)}
                        </div>
                      )}
                    </li>
                  ))}
                </ul>
              )}
            </div>
            <div className="modal-footer">
              <button className="btn btn-secondary" onClick={() => setShowHistoryModal(false)}>
                {t('common.close')}
              </button>
              <button
                className="btn btn-secondary"
                onClick={clearHistoryRecords}
                disabled={historyRecords.length === 0}
              >
                {t('wakeup.historyClear')}
              </button>
            </div>
          </div>
        </div>
      )}

      {showModal && (
        <div className="modal-overlay">
          <div ref={validation.dialog} tabIndex={-1} role="dialog" aria-modal="true" aria-labelledby="ag-wakeup-task-title"
            className="modal wakeup-modal" data-task-editor onClick={(event) => event.stopPropagation()}>
            <div className="modal-header">
              <h2 id="ag-wakeup-task-title">{editingTaskId ? t('wakeup.dialogs.taskTitleEdit') : t('wakeup.dialogs.taskTitleNew')}</h2>
              <button
                className="modal-close"
                onClick={() => setShowModal(false)}
                aria-label={t('common.close', '关闭')}
              >
                <X />
              </button>
            </div>
            <DialogSectionNav label={editingTaskId ? t('wakeup.dialogs.taskTitleEdit') : t('wakeup.dialogs.taskTitleNew')} />
            <div className="modal-body">
              {acpStatus}
              <div className="wakeup-basics" data-dialog-section={t('common.commonSettings')}>
                <div className="wakeup-form-group wakeup-name-field" data-dialog-field="name" tabIndex={-1}>
                  <label htmlFor="wakeup-form-name">{t('wakeup.form.taskName')}</label>
                  <input
                    className="wakeup-input"
                    id="wakeup-form-name"
                    aria-invalid={validation.invalid('name') || undefined} aria-describedby={validation.description('name')}
                    value={formName}
                    onChange={(event) => setFormName(event.target.value)}
                  />
                  {validation.message('name')}
                </div>

                <div className="wakeup-form-group wakeup-status-field">
                  <label>{t('wakeup.form.taskStatus')}</label>
                  <div className="wakeup-toggle-group">
                    <button
                      aria-pressed={formEnabled} className={`btn btn-secondary ${formEnabled ? 'is-active' : ''}`}
                      onClick={() => setFormEnabled(true)}
                    >
                      {t('common.enable')}
                    </button>
                    <button
                      aria-pressed={!formEnabled} className={`btn btn-secondary ${!formEnabled ? 'is-active' : ''}`}
                      onClick={() => setFormEnabled(false)}
                    >
                      {t('common.disable')}
                    </button>
                  </div>
                </div>
              </div>

              <div className="wakeup-form-group" data-dialog-field="model" tabIndex={-1}>
                <label>{t('wakeup.form.modelSelect')}</label>
                {validation.message('model')}
                <p className="wakeup-hint">{t('wakeup.form.modelHint')}</p>
                <div className="wakeup-chip-list">
                  {modelsLoading && <span className="wakeup-hint">{t('common.loading')}</span>}
                  {!modelsLoading && filteredModels.length === 0 && (
                    <span className="wakeup-hint">{t('wakeup.form.modelsEmpty')}</span>
                  )}
                  {!modelsLoading &&
                    filteredModels.map((model) => (
                      <button
                        key={model.id}
                        type="button"
                        className={`wakeup-chip ${formSelectedModels.includes(model.id) ? 'selected' : ''}`}
                        aria-pressed={formSelectedModels.includes(model.id)}
                        onClick={() =>
                          setFormSelectedModels((prev) => toggleListValue(prev, model.id, { allowEmpty: true }))
                        }
                      >
                        {model.displayName}
                      </button>
                    ))}
                  {!modelsLoading && formSelectedModels.filter((id) => !modelById.has(id)).map((id) => (
                    <button
                      key={id}
                      type="button"
                      className="wakeup-chip selected"
                      aria-pressed="true"
                      onClick={() => setFormSelectedModels((prev) => prev.filter((value) => value !== id))}
                    >
                      {getReadableModelLabel(id)} · {t('wakeup.form.targetNotListed')}
                    </button>
                  ))}
                </div>
              </div>
              <div className="wakeup-form-group" data-dialog-section={t('wakeup.form.accountSelect')} data-dialog-field="accounts" tabIndex={-1}>
                <label>{t('wakeup.form.accountSelect')}</label>
                {validation.message('accounts')}
                <p className="wakeup-hint">{t('wakeup.form.accountHint')}</p>
                <div className="wakeup-account-selector">
                  <div className="verification-account-select-all wakeup-account-select-toolbar">
                    <label className="verification-checkbox-row verification-checkbox-row-head">
                      <input
                        ref={formAccountSelectAllRef}
                        type="checkbox"
                        className="verification-checkbox-input"
                        checked={allVisibleFormAccountsSelected}
                        disabled={filteredFormAccountEmails.length === 0}
                        onChange={toggleAllFormAccountsSelection}
                      />
                      <span className="verification-checkbox-ui" aria-hidden="true" />
                      <span className="verification-checkbox-label">{t('wakeup.verification.actions.selectAllAccounts')}</span>
                    </label>
                    <div className="verification-account-search-wrap wakeup-account-search-wrap">
                      <input
                        type="text"
                        className="verification-account-search"
                        placeholder={t('accounts.search')}
                        value={formAccountSearchQuery}
                        onChange={(event) => setFormAccountSearchQuery(event.target.value)}
                      />
                    </div>
                    <div className="verification-account-filters wakeup-account-filter-row">
                      <MultiSelectFilterDropdown
                        options={typeFilterOptions}
                        selectedValues={formTypeFilter}
                        allLabel={t('wakeup.verification.filters.typeShort')}
                        filterLabel={t('wakeup.verification.filters.typeShort')}
                        clearLabel={t('accounts.clearFilter')}
                        emptyLabel={t('common.none')}
                        ariaLabel={t('wakeup.verification.filters.typeShort')}
                        onToggleValue={toggleFormTypeFilterValue}
                        onClear={clearFormTypeFilter}
                      />
                      <MultiSelectFilterDropdown
                        options={availableFilterTagOptions}
                        selectedValues={formTagFilter}
                        allLabel={t('wakeup.verification.filters.tagsShort')}
                        filterLabel={t('wakeup.verification.filters.tagsShort')}
                        clearLabel={t('accounts.clearFilter')}
                        emptyLabel={t('accounts.noAvailableTags')}
                        ariaLabel={t('wakeup.verification.filters.tagsShort')}
                        onToggleValue={toggleFormTagFilterValue}
                        onClear={clearFormTagFilter}
                      />
                      <MultiSelectFilterDropdown
                        options={groupFilterOptions}
                        selectedValues={formGroupFilter}
                        allLabel={t('wakeup.verification.filters.groupsShort')}
                        filterLabel={t('wakeup.verification.filters.groupsShort')}
                        clearLabel={t('accounts.clearFilter')}
                        emptyLabel={t('accounts.groups.noGroups')}
                        ariaLabel={t('wakeup.verification.filters.groupsShort')}
                        onToggleValue={toggleFormGroupFilterValue}
                        onClear={clearFormGroupFilter}
                      />
                    </div>
                    <span className="verification-account-select-count wakeup-account-select-count">
                      {formSelectedVisibleAccountsCount}/{filteredFormAccountEmails.length}
                      {filteredFormAccountEmails.length !== accountEmails.length
                        ? ` · ${formSelectedAccounts.length - unlistedFormAccounts.length}/${accountEmails.length}`
                        : ''}
                    </span>
                  </div>
                  <div className="verification-account-list wakeup-account-list">
                    {accountEmails.length === 0 ? (
                      <span className="wakeup-hint wakeup-account-empty">{t('wakeup.form.accountsEmpty')}</span>
                    ) : filteredFormAccounts.length === 0 ? (
                      <span className="wakeup-hint wakeup-account-empty">{t('accounts.noMatch.title')}</span>
                    ) : (
                      filteredFormAccounts.map((account) => {
                        const maskedEmail = maskAccountText(account.email);
                        const emailKey = wakeupAccountKey(account.email);
                        const isSelected = formSelectedAccountSet.has(emailKey);
                        const planBadge = getAntigravityTierBadge(account.quota);
                        return (
                          <label
                            key={account.id}
                            className={`verification-account-item ${isSelected ? 'selected' : ''}`}
                          >
                            <input
                              type="checkbox"
                              className="verification-checkbox-input"
                              checked={isSelected}
                              onChange={() =>
                                setFormSelectedAccounts((prev) =>
                                  isSelected
                                    ? prev.filter((email) => wakeupAccountKey(email) !== emailKey)
                                    : [...prev, account.email],
                                )
                              }
                            />
                            <span className="verification-checkbox-ui" aria-hidden="true" />
                            <span className="verification-account-item-email" title={maskedEmail}>
                              {maskedEmail}
                            </span>
                            {planBadge && (
                              <span className={`tier-badge ${planBadge.className}`} title={planBadge.rawTier || planBadge.label}>
                                {planBadge.label}
                              </span>
                            )}
                          </label>
                        );
                      })
                    )}
                    {unlistedFormAccounts.map((email) => {
                      const maskedEmail = maskAccountText(email);
                      const unknownBadge = getAntigravityTierBadge(undefined);
                      const labelText = `${maskedEmail} · ${t('wakeup.form.targetNotListed')}`;
                      return (
                        <label key={email} className="verification-account-item selected">
                          <input
                            type="checkbox"
                            className="verification-checkbox-input"
                            checked
                            onChange={() => setFormSelectedAccounts((prev) => prev.filter((value) => value !== email))}
                          />
                          <span className="verification-checkbox-ui" aria-hidden="true" />
                          <span className="verification-account-item-email" title={labelText}>
                            {labelText}
                          </span>
                          <span className={`tier-badge ${unknownBadge.className}`} title={unknownBadge.label}>
                            {unknownBadge.label}
                          </span>
                        </label>
                      );
                    })}
                  </div>
                </div>
              </div>

              <div className="wakeup-form-group" data-dialog-section={t('wakeup.form.triggerMode')}>
                <label>{t('wakeup.form.triggerMode')}</label>
                <p className="wakeup-hint">
                  {t('wakeup.form.triggerModeHint')}
                </p>
                <div className="wakeup-segmented">
                  <button
                    type="button"
                    aria-pressed={formTriggerMode === 'scheduled'}
                    className={`wakeup-segment-btn ${formTriggerMode === 'scheduled' ? 'active' : ''}`}
                    onClick={() => setFormTriggerMode('scheduled')}
                  >
                    {t('wakeup.form.modeScheduled')}
                  </button>
                  <button
                    type="button"
                    aria-pressed={formTriggerMode === 'crontab'}
                    className={`wakeup-segment-btn ${formTriggerMode === 'crontab' ? 'active' : ''}`}
                    onClick={() => setFormTriggerMode('crontab')}
                  >
                    {t('wakeup.form.modeCrontab')}
                  </button>
                  <button
                    type="button"
                    aria-pressed={formTriggerMode === 'quota_reset'}
                    className={`wakeup-segment-btn ${formTriggerMode === 'quota_reset' ? 'active' : ''}`}
                    onClick={() => setFormTriggerMode('quota_reset')}
                  >
                    {t('wakeup.form.modeQuotaReset')}
                  </button>
                  <button
                    type="button"
                    aria-pressed={formTriggerMode === 'startup'}
                    className={`wakeup-segment-btn ${formTriggerMode === 'startup' ? 'active' : ''}`}
                    onClick={() => setFormTriggerMode('startup')}
                  >
                    {t('wakeup.triggerSource.startup')}
                  </button>
                </div>
              </div>

              {formTriggerMode === 'scheduled' && (
                <div className="wakeup-mode-panel">
                  <div className="wakeup-form-group">
                    <label>{t('wakeup.form.repeatMode')}</label>
                    <SingleSelectDropdown
                      className="wakeup-select-dropdown"
                      value={formRepeatMode}
                      options={[
                        { value: 'daily', label: t('wakeup.form.repeatDaily') },
                        { value: 'weekly', label: t('wakeup.form.repeatWeekly') },
                        { value: 'interval', label: t('wakeup.form.repeatInterval') },
                      ]}
                      ariaLabel={t('wakeup.form.repeatMode')}
                      onChange={(value) => setFormRepeatMode(value as RepeatMode)}
                    />
                  </div>

                  {formRepeatMode === 'daily' && (
                    <div className="wakeup-form-group">
                      <label>{t('wakeup.form.selectTime')}</label>
                      <div className="wakeup-chip-grid">
                        {BASE_TIME_OPTIONS.map((time) => (
                          <button
                            key={time}
                            type="button"
                            className={`wakeup-chip ${formDailyTimes.includes(time) ? 'selected' : ''}`}
                            aria-pressed={formDailyTimes.includes(time)}
                            onClick={() => toggleTimeSelection(time, 'daily')}
                          >
                            {time}
                          </button>
                        ))}
                        {formDailyTimes
                          .filter((time) => !BASE_TIME_OPTIONS.includes(time))
                          .map((time) => (
                            <button
                              key={time}
                              type="button"
                              className={`wakeup-chip selected`}
                              aria-pressed="true"
                              onClick={() => toggleTimeSelection(time, 'daily')}
                            >
                              {time}
                            </button>
                          ))}
                      </div>
                      <div className="wakeup-custom-row">
                        <span>{t('wakeup.form.customTime')}</span>
                        <input
                          className="wakeup-input wakeup-input-time wakeup-input-time-compact"
                          type="time"
                          step={60}
                          aria-label={t('wakeup.form.customTime')}
                          value={customDailyTime || ''}
                          onChange={(event) => setCustomDailyTime(event.target.value)}
                          onKeyDown={(event) => {
                            if (event.key !== 'Enter') return;
                            event.preventDefault();
                            addCustomTime(customDailyTime, 'daily');
                            setCustomDailyTime('');
                          }}
                        />
                        <button
                          className="btn btn-secondary"
                          onClick={() => {
                            addCustomTime(customDailyTime, 'daily');
                            setCustomDailyTime('');
                          }}
                        >
                          {t('common.add')}
                        </button>
                      </div>
                    </div>
                  )}

                  {formRepeatMode === 'weekly' && (
                    <div className="wakeup-form-group">
                      <label>{t('wakeup.form.selectWeekday')}</label>
                      <div className="wakeup-chip-grid">
                        {[1, 2, 3, 4, 5, 6, 0].map((day) => (
                          <button
                            key={day}
                            type="button"
                            className={`wakeup-chip ${formWeeklyDays.includes(day) ? 'selected' : ''}`}
                            aria-pressed={formWeeklyDays.includes(day)}
                            onClick={() => toggleDaySelection(day)}
                          >
                            {t(`wakeup.weekdays.${WEEKDAY_KEYS[day]}`)}
                          </button>
                        ))}
                      </div>
                      <div className="wakeup-quick-actions">
                        <button className="btn btn-secondary" onClick={() => applyQuickDays('workdays')}>
                          {t('wakeup.form.quickWorkdays')}
                        </button>
                        <button className="btn btn-secondary" onClick={() => applyQuickDays('weekend')}>
                          {t('wakeup.form.quickWeekend')}
                        </button>
                        <button className="btn btn-secondary" onClick={() => applyQuickDays('all')}>
                          {t('wakeup.form.quickAll')}
                        </button>
                      </div>
                      <label>{t('wakeup.form.selectTime')}</label>
                      <div className="wakeup-chip-grid">
                        {BASE_TIME_OPTIONS.map((time) => (
                          <button
                            key={time}
                            type="button"
                            className={`wakeup-chip ${formWeeklyTimes.includes(time) ? 'selected' : ''}`}
                            aria-pressed={formWeeklyTimes.includes(time)}
                            onClick={() => toggleTimeSelection(time, 'weekly')}
                          >
                            {time}
                          </button>
                        ))}
                        {formWeeklyTimes
                          .filter((time) => !BASE_TIME_OPTIONS.includes(time))
                          .map((time) => (
                            <button
                              key={time}
                              type="button"
                              className="wakeup-chip selected"
                              aria-pressed="true"
                              onClick={() => toggleTimeSelection(time, 'weekly')}
                            >
                              {time}
                            </button>
                          ))}
                      </div>
                      <div className="wakeup-custom-row">
                        <span>{t('wakeup.form.customTime')}</span>
                        <input
                          className="wakeup-input wakeup-input-time wakeup-input-time-compact"
                          type="time"
                          step={60}
                          aria-label={t('wakeup.form.customTime')}
                          value={customWeeklyTime || ''}
                          onChange={(event) => setCustomWeeklyTime(event.target.value)}
                          onKeyDown={(event) => {
                            if (event.key !== 'Enter') return;
                            event.preventDefault();
                            addCustomTime(customWeeklyTime, 'weekly');
                            setCustomWeeklyTime('');
                          }}
                        />
                        <button
                          className="btn btn-secondary"
                          onClick={() => {
                            addCustomTime(customWeeklyTime, 'weekly');
                            setCustomWeeklyTime('');
                          }}
                        >
                          {t('common.add')}
                        </button>
                      </div>
                    </div>
                  )}

                  {formRepeatMode === 'interval' && (
                    <div className="wakeup-form-group">
                      <label>{t('wakeup.form.intervalSetting')}</label>
                      <div className="wakeup-inline-row">
                        <span>{t('wakeup.form.intervalEvery')}</span>
                        <input
                          className="wakeup-input wakeup-input-small"
                          type="number"
                          min={1}
                          max={12}
                          aria-label={t('wakeup.form.intervalSetting')}
                          value={formIntervalHours}
                          onChange={(event) => setFormIntervalHours(Number(event.target.value))}
                        />
                        <span>{t('wakeup.form.intervalHours')}</span>
                      </div>
                      <div className="wakeup-inline-row">
                        <span>{t('wakeup.form.intervalStart')}</span>
                        <input
                          className="wakeup-input wakeup-input-time"
                          type="time"
                          aria-label={t('wakeup.form.intervalStart')}
                          value={formIntervalStart}
                          onChange={(event) => setFormIntervalStart(event.target.value)}
                        />
                        <span>{t('wakeup.form.intervalEnd')}</span>
                        <input
                          className="wakeup-input wakeup-input-time"
                          type="time"
                          aria-label={t('wakeup.form.intervalEnd')}
                          value={formIntervalEnd}
                          onChange={(event) => setFormIntervalEnd(event.target.value)}
                        />
                      </div>
                    </div>
                  )}

                  <div className="wakeup-form-group">
                    <label>{t('wakeup.form.nextRuns')}</label>
                    <ul className="wakeup-preview-list">
                      {previewSchedule.length === 0 && <li>{t('wakeup.form.nextRunsEmpty')}</li>}
                      {previewSchedule.map((date, idx) => (
                        <li key={`${date.toISOString()}-${idx}`}>
                          {idx + 1}. {formatRunTime(date, locale, t)}
                        </li>
                      ))}
                    </ul>
                  </div>
                </div>
              )}

              {formTriggerMode === 'crontab' && (
                <div className="wakeup-mode-panel">
                  <div className="wakeup-form-group" data-dialog-field="crontab" tabIndex={-1}>
                    <label htmlFor="ag-wakeup-crontab">{t('wakeup.form.crontab')}</label>
                    {validation.message('crontab')}
                    <div className="wakeup-cron-row">
                      <input
                        className="wakeup-input"
                        id="ag-wakeup-crontab" aria-invalid={validation.invalid('crontab') || undefined}
                        aria-describedby={validation.description('crontab')} value={formCrontab}
                        onChange={(event) => {
                          setFormCrontab(event.target.value);
                          setFormCrontabError('');
                        }}
                        placeholder={t('wakeup.form.crontabPlaceholder')}
                      />
                      <button
                        className="btn btn-secondary"
                        onClick={() => {
                          void validateCrontabInput(formCrontab, { showSuccess: true });
                        }}
                      >
                        {t('wakeup.form.crontabValidate')}
                      </button>
                    </div>
                    {formCrontabError && <p className="wakeup-hint">{formCrontabError}</p>}
                  </div>
                  <div className="wakeup-form-group">
                    <label>{t('wakeup.form.nextRuns')}</label>
                    <ul className="wakeup-preview-list">
                      {previewCrontab.length === 0 && <li>{t('wakeup.form.crontabPreviewEmpty')}</li>}
                      {previewCrontab.map((date, idx) => (
                        <li key={`${date.toISOString()}-${idx}`}>
                          {idx + 1}. {formatRunTime(date, locale, t)}
                        </li>
                      ))}
                    </ul>
                  </div>
                </div>
              )}

              {formTriggerMode === 'quota_reset' && (
                <div className="wakeup-mode-panel">
                  <div className="wakeup-form-group">
                    <div className="wakeup-form-row">
                      <label htmlFor="wakeup-weekly-reset-only">{t('wakeup.form.weeklyQuotaResetOnly')}</label>
                      <label className="wakeup-switch">
                        <input
                          id="wakeup-weekly-reset-only"
                          type="checkbox"
                          checked={formWeeklyResetOnly}
                          onChange={(event) => setFormWeeklyResetOnly(event.target.checked)}
                        />
                        <span className="wakeup-slider" />
                      </label>
                    </div>
                    <p className="wakeup-hint">{t('wakeup.form.weeklyQuotaResetHint')}</p>
                  </div>
                  {!formWeeklyResetOnly && (
                    <div className="wakeup-form-group" data-dialog-field="quotaResetDelay" tabIndex={-1}>
                      <label htmlFor="wakeup-quota-reset-cooldown">{t('wakeup.form.quotaResetCooldownLabel')}</label>
                      {validation.message('quotaResetDelay')}
                      <div className="wakeup-inline-row">
                        <input
                          id="wakeup-quota-reset-cooldown"
                          className="wakeup-input wakeup-input-small"
                          type="number"
                          min={DEFAULT_QUOTA_RESET_COOLDOWN_MINUTES}
                          max={MAX_QUOTA_RESET_COOLDOWN_MINUTES}
                          step={1}
                          value={formQuotaResetCooldownMinutes}
                          onChange={(event) => setFormQuotaResetCooldownMinutes(event.target.value)}
                          aria-invalid={validation.invalid('quotaResetDelay') || undefined}
                          aria-describedby={validation.description('quotaResetDelay') || 'wakeup-quota-reset-cooldown-hint'}
                        />
                        <span>{t('settings.general.minutes')}</span>
                      </div>
                      <p id="wakeup-quota-reset-cooldown-hint" className="wakeup-hint">
                        {t('wakeup.form.quotaResetCooldownHint', { min: DEFAULT_QUOTA_RESET_COOLDOWN_MINUTES })}
                      </p>
                    </div>
                  )}
                  <div className="wakeup-form-group">
                    <div className="wakeup-form-row">
                      <label>{t('wakeup.form.timeWindowEnabled')}</label>
                      <label className="wakeup-switch">
                        <input
                          type="checkbox"
                          checked={formTimeWindowEnabled}
                          onChange={(event) => setFormTimeWindowEnabled(event.target.checked)}
                        />
                        <span className="wakeup-slider" />
                      </label>
                    </div>
                    <p className="wakeup-hint">
                      {t('wakeup.form.timeWindowHint')}
                    </p>
                  </div>

                  {formTimeWindowEnabled && (
                    <div className="wakeup-form-group">
                      <label>{t('wakeup.form.timeWindow')}</label>
                      <div className="wakeup-inline-row">
                        <span>{t('wakeup.form.timeWindowFrom')}</span>
                        <input
                          className="wakeup-input wakeup-input-time"
                          type="time"
                          aria-label={t('wakeup.form.timeWindowFrom')}
                          value={formTimeWindowStart}
                          onChange={(event) => setFormTimeWindowStart(event.target.value)}
                        />
                        <span>{t('wakeup.form.timeWindowTo')}</span>
                        <input
                          className="wakeup-input wakeup-input-time"
                          type="time"
                          aria-label={t('wakeup.form.timeWindowTo')}
                          value={formTimeWindowEnd}
                          onChange={(event) => setFormTimeWindowEnd(event.target.value)}
                        />
                      </div>
                      <label>{t('wakeup.form.fallbackTimes')}</label>
                      <div className="wakeup-chip-grid">
                        {['06:00', '07:00', '08:00'].map((time) => (
                          <button
                            key={time}
                            type="button"
                            className={`wakeup-chip ${formFallbackTimes.includes(time) ? 'selected' : ''}`}
                            aria-pressed={formFallbackTimes.includes(time)}
                            onClick={() => toggleTimeSelection(time, 'fallback')}
                          >
                            {time}
                          </button>
                        ))}
                        {formFallbackTimes
                          .filter((time) => !['06:00', '07:00', '08:00'].includes(time))
                          .map((time) => (
                            <button
                              key={time}
                              type="button"
                              className="wakeup-chip selected"
                              aria-pressed="true"
                              onClick={() => toggleTimeSelection(time, 'fallback')}
                            >
                              {time}
                            </button>
                          ))}
                      </div>
                      <div className="wakeup-custom-row">
                        <span>{t('wakeup.form.customTime')}</span>
                        <input
                          className="wakeup-input wakeup-input-time wakeup-input-time-compact"
                          type="time"
                          step={60}
                          aria-label={t('wakeup.form.customTime')}
                          value={customFallbackTime || ''}
                          onChange={(event) => setCustomFallbackTime(event.target.value)}
                          onKeyDown={(event) => {
                            if (event.key !== 'Enter') return;
                            event.preventDefault();
                            addCustomTime(customFallbackTime, 'fallback');
                            setCustomFallbackTime('');
                          }}
                        />
                        <button
                          className="btn btn-secondary"
                          onClick={() => {
                            addCustomTime(customFallbackTime, 'fallback');
                            setCustomFallbackTime('');
                          }}
                        >
                          {t('common.add')}
                        </button>
                      </div>
                    </div>
                  )}
                </div>
              )}

              {formTriggerMode === 'startup' && (
                <div className="wakeup-mode-panel">
                  <div className="wakeup-form-group">
                    <label>{t('wakeup.triggerSource.startup')}</label>
                    <div className="wakeup-toggle-group">
                      <button
                        type="button"
                        className={`btn btn-secondary ${formStartupDelayMode === 'immediate' ? 'is-active' : ''}`}
                        onClick={() => setFormStartupDelayMode('immediate')}
                      >
                        {t('settings.general.startupWakeupImmediate')}
                      </button>
                      <button
                        type="button"
                        className={`btn btn-secondary ${formStartupDelayMode === 'delayed' ? 'is-active' : ''}`}
                        onClick={() => setFormStartupDelayMode('delayed')}
                      >
                        {t('settings.general.startupWakeupDelayed')}
                      </button>
                    </div>
                  </div>
                  {formStartupDelayMode === 'delayed' && (
                    <div className="wakeup-form-group">
                      <label>{t('settings.general.startupWakeupDelayed')}</label>
                      <div className="wakeup-inline-row">
                        <input
                          className="wakeup-input wakeup-input-small"
                          type="number"
                          min={1}
                          max={MAX_STARTUP_DELAY_MINUTES}
                          value={formStartupDelayMinutes}
                          onChange={(event) =>
                            setFormStartupDelayMinutes(event.target.value.replace(/[^\d]/g, ''))
                          }
                        />
                        <span>{t('settings.general.minutes')}</span>
                      </div>
                    </div>
                  )}
                </div>
              )}

              <div className="wakeup-form-group" data-dialog-section={t('wakeup.form.customPrompt')}>
                <label>{t('wakeup.form.customPrompt')}</label>
                <input
                  className="wakeup-input"
                  value={formCustomPrompt}
                  onChange={(event) => setFormCustomPrompt(event.target.value)}
                  placeholder={t('wakeup.form.promptPlaceholder', { word: DEFAULT_PROMPT })}
                  maxLength={100}
                />
                <p className="wakeup-hint">{t('wakeup.form.promptHint', { word: DEFAULT_PROMPT })}</p>
              </div>

              <p className="wakeup-hint">{t('wakeup.form.acpTokenLimit')}</p>

              <div className="wakeup-form-group" data-dialog-section={t('wakeup.form.executionMode')}>
                <label>{t('wakeup.form.executionMode', '执行模式')}</label>
                <SingleSelectDropdown
                  className="wakeup-select-dropdown"
                  value={formExecutionMode}
                  options={[
                    { value: 'auto', label: t('wakeup.form.executionModeAuto', '直接执行') },
                    { value: 'confirm', label: t('wakeup.form.executionModeConfirm', '需要确认') },
                  ]}
                  ariaLabel={t('wakeup.form.executionMode', '执行模式')}
                  onChange={(value) => setFormExecutionMode(value as 'auto' | 'confirm')}
                />
              </div>

              {formExecutionMode === 'confirm' && (
                <div className="wakeup-form-group">
                  <label htmlFor="wakeup-confirm-timeout">{t('wakeup.form.confirmTimeout', '确认超时（分钟）')}</label>
                  <div className="wakeup-input-with-unit">
                    <input
                      className="wakeup-input"
                      type="number"
                      min={1}
                      max={60}
                      id="wakeup-confirm-timeout"
                      value={formConfirmTimeoutMinutes}
                      onChange={(event) => {
                        const value = Math.min(60, Math.max(1, Number(event.target.value)));
                        setFormConfirmTimeoutMinutes(value);
                      }}
                    />
                    <span>{t('settings.general.minutes')}</span>
                  </div>
                </div>
              )}

              <ModalErrorMessage
                message={formError}
                position="bottom"
                scrollKey={formErrorScrollKey}
              />
            </div>
            <div className="modal-footer">
              <button className="btn btn-secondary" onClick={() => setShowModal(false)}>
                {t('common.cancel')}
              </button>
              <button className="btn btn-primary" onClick={handleSaveTask} disabled={savingTask}>
                {savingTask ? t('common.saving') : t('wakeup.form.saveTask')}
              </button>
            </div>
          </div>
        </div>
      )}
    </main>
  );
}
