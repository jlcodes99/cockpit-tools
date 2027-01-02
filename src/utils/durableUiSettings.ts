import { INTERFACE_LAYOUT_KEY, isInterfaceLayout } from './interfaceLayout';
import { invoke } from '@tauri-apps/api/core';
import { CODEX_PELICAN_MAX_PROMPT_LENGTH } from '../types/codexPelican';
import { ALL_PLATFORM_IDS, type PlatformId } from '../types/platform';
import { readClassicPlatformSections } from './sideNavPlatformEntries';
import {
  CODEX_API_STATS_RANGE_STORAGE_KEY,
  CODEX_LOCAL_ACCESS_STATS_RANGE_STORAGE_KEY,
  CODEX_SESSION_USAGE_RANGE_STORAGE_KEY,
  isValidCodexStatsRangePreference,
} from './codexStatsRangePreference';

interface Snapshot {
  values: Record<string, string>;
  revisions?: Record<string, number>;
}

const bool = (value: string) => value === '0' || value === '1';
export const FLOATING_CARD_PLATFORM_STORAGE_KEY = 'agtools.floating_card.platform';
export const ANTIGRAVITY_LAUNCH_CLIENT_STORAGE_KEY = 'agtools.antigravity.launch_client.v1';
// Keep the existing storage names so installed workspaces keep their layout.
export const WORKSPACE_CODEX_TOP_KEY = 'agtools.workspace.v2.codex.top_layout';
export const WORKSPACE_GUIDE_KEY = 'agtools.workspace.v2.guide_seen';
export const WORKSPACE_ACCOUNT_SORT_KEY = 'agtools.workspace.v2.account_sort';
export const WORKSPACE_PINS_KEY = 'agtools.workspace.v2.pins';
export const WORKSPACE_COLLAPSE_KEY = 'agtools.workspace.v2.collapsed';
export const CODEX_API_ENTRY_GUIDE_KEY = 'agtools.codex.local_access_entry_guide_seen';
export const ANTIGRAVITY_COMMON_SETTINGS_VISIBLE_KEY = 'agtools.antigravity.common_settings_visible.v1';
export const CODEBUDDY_CN_LAUNCH_MODE_STORAGE_KEY = 'agtools.codebuddy_cn.launch_mode.v1';
export const T3CODE_PLATFORM_ORDER_STORAGE_KEY = 'agtools.t3code.platform_order.v1';
export const ORCA_PLATFORM_ORDER_STORAGE_KEY = 'agtools.orca.platform_order.v1';
export const CUSTOM_BROWSERS_KEY = 'agtools.codex.custom_browsers.v1';
export const CODEX_PELICAN_PINNED_PROMPT_KEY = 'agtools.codex.pelican.pinned_prompt.v1';
export const CODEX_ACCOUNT_BROWSER_PREFIX = 'agtools.codex.account_browser.v1.';
export const AUTHORIZATION_BROWSER_PREFIX = 'agtools.authorization_browser.v1.';
const topLayout = (value: string) => {
  try {
    const parsed = JSON.parse(value);
    return Array.isArray(parsed?.order) && parsed.order.every((tab: unknown) => typeof tab === 'string');
  } catch {
    return false;
  }
};

const jsonObject = (value: string) => {
  try {
    const parsed = JSON.parse(value);
    return parsed !== null && typeof parsed === 'object' && !Array.isArray(parsed);
  } catch {
    return false;
  }
};

const jsonArrayOrNull = (value: string) => {
  try {
    return value === 'null' || Array.isArray(JSON.parse(value));
  } catch {
    return false;
  }
};

type SettingSpec = {
  valid: (value: string) => boolean;
  event?: string;
  detail?: (value: string | null) => unknown;
  portable?: false;
};

const workspacePins: SettingSpec = {
  valid: value => {
    try {
      const ids: unknown = JSON.parse(value);
      return Array.isArray(ids) && ids.every(id => typeof id === 'string');
    } catch {
      return false;
    }
  },
};

const settings = {
  [CUSTOM_BROWSERS_KEY]: { valid: jsonArrayOrNull, portable: false },
  'agtools.codex.authorization_queue.v1': { valid: jsonObject, portable: false },
  'agtools.codex.pelican.benchmark_model.v1': { valid: jsonObject, portable: false },
  'agtools.codex.pelican.fingerprint_model.v1': { valid: jsonObject, portable: false },
  [CODEX_PELICAN_PINNED_PROMPT_KEY]: {
    valid: value => value === '' || (value.length <= CODEX_PELICAN_MAX_PROMPT_LENGTH && value.trim().length > 0),
    portable: false,
  },
  [FLOATING_CARD_PLATFORM_STORAGE_KEY]: {
    valid: (value: string) => ALL_PLATFORM_IDS.includes(value as PlatformId),
    portable: false,
  },
  'agtools.breakout.history': { valid: value => value !== 'null' && jsonArrayOrNull(value), portable: false },
  'agtools.breakout.drop_icon_assign.v1': { valid: jsonObject, portable: false },
  'agtools.privacy_mode_enabled': {
    valid: bool, event: 'agtools:privacy-mode-changed', detail: (value: string | null) => value === '1',
  },
  'agtools.codex.top_layout.v1': {
    valid: topLayout, event: 'codex:top-layout-updated',
  },
  'agtools.t3code.top_layout.v1': {
    valid: topLayout, event: 't3code:top-layout-updated', portable: false,
  },
  'agtools.t3code.accounts_view_mode': {
    valid: (value: string) => ['list', 'grid'].includes(value),
  },
  [T3CODE_PLATFORM_ORDER_STORAGE_KEY]: {
    valid: value => value !== 'null' && jsonArrayOrNull(value),
    portable: false,
  },
  [ORCA_PLATFORM_ORDER_STORAGE_KEY]: {
    valid: value => value !== 'null' && jsonArrayOrNull(value),
    portable: false,
  },
  'agtools.orca.flow_notice_collapsed': { valid: bool },
  'agtools.codex_show_code_review_quota': {
    valid: bool, event: 'agtools:codex-code-review-quota-visibility-changed', detail: (value: string | null) => value === '1',
  },
  'agtools.codex_show_additional_quota': {
    valid: bool, event: 'agtools:codex-additional-quota-visibility-changed', detail: (value: string | null) => value !== '0',
  },
  'agtools.codex_plan_badge_style': {
    valid: (value: string) => ['default', 'outline', 'soft', 'mono'].includes(value),
    event: 'agtools:codex-plan-badge-style-changed', detail: (value: string | null) => value ?? 'default',
  },
  'agtools.claude.quota_display_remaining.v1': {
    valid: bool, event: 'claude-quota-display-remaining-changed',
  },
  'agtools.claude.accounts_view_mode': {
    valid: (value: string) => ['compact', 'list', 'grid'].includes(value),
  },
  'agtools.codex.import.sync_api_service.v1': {
    valid: (value: string) => value === 'true' || value === 'false',
  },
  'agtools.codex.accounts.overview_layout_mode': {
    valid: (value: string) => ['compact', 'list', 'grid'].includes(value),
  },
  'agtools.codex.local_access_entry_expanded.v1': { valid: bool },
  'agtools.codex.local_access_address_kind.v1': {
    valid: (value: string) => value === 'local' || value === 'lan',
    portable: false,
  },
  'agtools.codex.local_access.address_kind.v1': {
    valid: (value: string) => value === 'local' || value === 'lan',
    portable: false,
  },
  'agtools.codex.api_service.request_log_page_size.v1': {
    valid: (value: string) => ['20', '50', '100'].includes(value),
  },
  'codex.apiService.highTokenThreshold': {
    valid: (value: string) => /^\d+$/.test(value) && Number.isSafeInteger(Number(value)) && Number(value) > 0,
  },
  'codex.apiService.logColumns.v1': {
    valid: (value: string) => value !== 'null' && jsonArrayOrNull(value),
  },
  [CODEX_API_STATS_RANGE_STORAGE_KEY]: { valid: isValidCodexStatsRangePreference },
  [CODEX_LOCAL_ACCESS_STATS_RANGE_STORAGE_KEY]: { valid: isValidCodexStatsRangePreference },
  [CODEX_SESSION_USAGE_RANGE_STORAGE_KEY]: {
    valid: (value: string) => ['today', '7d', '30d', 'month', 'all'].includes(value),
  },
  'codex.proxyImportProtocol': {
    valid: (value: string) => ['http', 'https', 'socks5', 'socks5h'].includes(value),
  },
  'agtools.codex.wakeup.model_selection': { valid: jsonObject },
  'agtools.codex.modelProviders.custom_sort_active.v1': { valid: bool },
  'agtools.codex.modelProviders.custom_sort_order.v1': {
    valid: (value: string) => value !== 'null' && jsonArrayOrNull(value),
  },
  'agtools.workbuddy.accounts.custom_sort_active.v1': { valid: bool, portable: false },
  'agtools.codex.accounts.custom_sort_active.v1': { valid: bool, portable: false },
  'agtools.antigravity.accounts.custom_sort_active.v1': { valid: bool, portable: false },
  'cockpit.codex.cli.lastWorkingDir': {
    valid: (value: string) => value.trim().length > 0,
    portable: false,
  },
  'agtools.codex_proxy_display': {
    valid: (value: string) => ['compact', 'summary', 'detailed'].includes(value),
    event: 'agtools:codex-proxy-display-changed',
  },
  'agtools.claude.cli.last_working_dir': {
    valid: (value: string) => value.trim().length > 0,
    portable: false,
  },
  'agtools.antigravity.runtime_target.v1': {
    valid: (value: string) => value === 'antigravity' || value === 'antigravity_ide',
    event: 'agtools-antigravity-runtime-target-changed',
    detail: (value: string | null) => value ?? 'antigravity_ide',
  },
  [ANTIGRAVITY_LAUNCH_CLIENT_STORAGE_KEY]: {
    valid: (value: string) => value === 'antigravity' || value === 'antigravity_ide' || value === 'cli',
    portable: false,
  },
  [INTERFACE_LAYOUT_KEY]: { valid: isInterfaceLayout },
  [WORKSPACE_COLLAPSE_KEY]: { valid: bool },
  [CODEX_API_ENTRY_GUIDE_KEY]: { valid: bool, portable: false },
  [WORKSPACE_CODEX_TOP_KEY]: { valid: topLayout, event: 'codex:top-layout-updated' },
  [WORKSPACE_GUIDE_KEY]: { valid: bool, portable: false },
  [WORKSPACE_PINS_KEY]: workspacePins,
  [WORKSPACE_ACCOUNT_SORT_KEY]: {
    valid: value => ['default', 'platform', 'created', 'recent', 'name', 'custom'].includes(value),
    portable: false,
  },
  [ANTIGRAVITY_COMMON_SETTINGS_VISIBLE_KEY]: { valid: bool },
  [CODEBUDDY_CN_LAUNCH_MODE_STORAGE_KEY]: {
    valid: (value: string) => value === 'desktop' || value === 'cli',
    portable: false,
  },
  'agtools.antigravity.cli_working_dir.v1': { valid: (value: string) => !value.includes('\0'), portable: false },
  'agtools.qoder.global.launch_client.v1': { valid: value => ['desktop', 'ide', 'cli'].includes(value), portable: false },
  'agtools.qoder.cn.launch_client.v1': { valid: value => ['desktop', 'ide', 'cli'].includes(value), portable: false },
  'agtools.qoder.global.cli_working_dir.v1': { valid: value => !value.includes('\0'), portable: false },
  'agtools.qoder.cn.cli_working_dir.v1': { valid: value => !value.includes('\0'), portable: false },
  'agtools.current_account_refresh_minutes.v1': {
    valid: jsonObject, event: 'agtools:current-account-refresh-preferences-changed',
    portable: false, // Keep exporting the legacy current_account_refresh_minutes field.
  },
  'agtools.account_refresh_overrides.v1': {
    valid: jsonObject, event: 'agtools:current-account-refresh-preferences-changed',
  },
  'agtools.unlock.antigravity_seamless_switch.v1': {
    valid: bool, event: 'agtools:feature-unlock-changed',
    detail: (value: string | null) => ({ feature: 'antigravity.seamless_switch', unlocked: value === '1' }),
  },
  'agtools.ui_config.v1': {
    valid: jsonObject, event: 'agtools:ui-time-display-changed',
  },
  'agtools.side_nav.layout.v1': {
    valid: (value: string) => value === 'classic' || value === 'original',
  },
  'agtools.side_nav.classic_collapsed.v1': {
    valid: bool,
  },
  'agtools.side_nav.classic_platform_sections.v1': {
    valid: (value: string) => value === 'null' || readClassicPlatformSections(value) !== null,
  },
  'agtools.platform_layout.custom_icons.v1': {
    valid: jsonArrayOrNull, event: 'agtools:platform-layout-icons-changed', portable: false,
  },
  compactGroupOrder: {
    valid: jsonArrayOrNull, event: 'agtools:compact-groups-changed', portable: false,
  },
  compactGroupColors: {
    valid: (value: string) => value === 'null' || jsonObject(value),
    event: 'agtools:compact-groups-changed', portable: false,
  },
  compactHiddenGroups: {
    valid: jsonArrayOrNull, event: 'agtools:compact-groups-changed', portable: false,
  },
} satisfies Record<string, SettingSpec>;

type FixedSettingKey = keyof typeof settings;
export type QuickActionSettingKey = `agtools.quick_actions.v1.${string}`;
export type PageSizeSettingKey = `agtools.${string}.accounts_page_size` | 'codex-image-account-picker-page-size';
export type OverviewFilterFlagKey = `agtools.${string}.accounts_overview_filters.persist_enabled`;
export type OverviewFilterValueKey = `agtools.${string}.accounts_overview_filters.${string}`;
export type ActiveGroupSettingKey = `agtools.group_tab_active.${string}`;
export type FlowNoticeSettingKey = `agtools.${string}.flow_notice_collapsed`;
type InstanceSortFieldKey = `agtools.${string}.instances.sort_field`;
type InstanceSortDirectionKey = `agtools.${string}.instances.sort_direction`;
export type AuthorizationBrowserSettingKey = `${typeof AUTHORIZATION_BROWSER_PREFIX}${string}`;
type CodexAccountBrowserKey = `${typeof CODEX_ACCOUNT_BROWSER_PREFIX}${string}`;
export type DurableUiSettingKey =
  FixedSettingKey | PageSizeSettingKey | OverviewFilterValueKey | ActiveGroupSettingKey | FlowNoticeSettingKey
  | QuickActionSettingKey | InstanceSortFieldKey | InstanceSortDirectionKey | CodexAccountBrowserKey | AuthorizationBrowserSettingKey;
type SettingKey = DurableUiSettingKey;
const fixedKeys = Object.keys(settings) as FixedSettingKey[];
export const PAGE_SIZE_PREFERENCE_CHANGED_EVENT = 'agtools:page-size-preference-changed';
const PAGE_SIZE_SPEC: SettingSpec = {
  valid: value => /^[1-9][0-9]*$/.test(value) && Number.isSafeInteger(Number(value)),
  event: PAGE_SIZE_PREFERENCE_CHANGED_EVENT,
};
const FILTER_FLAG_PATTERN = /^agtools\.([a-z0-9_]+)\.accounts_overview_filters\.persist_enabled$/;
const FILTER_FLAG_SPEC: SettingSpec = {
  valid: bool,
  event: 'agtools:accounts-overview-filter-persistence-changed',
};
const ACTIVE_GROUP_SPEC: SettingSpec = {
  valid: value => value.trim().length > 0,
  portable: false,
};
const FLOW_NOTICE_PATTERN = /^agtools\.[a-z0-9_]+\.flow_notice_collapsed$/;
const FLOW_NOTICE_SPEC: SettingSpec = { valid: bool };
const INSTANCE_SORT_FIELD_SPEC: SettingSpec = { valid: value => value === 'createdAt' || value === 'lastLaunchedAt' };
const INSTANCE_SORT_DIRECTION_SPEC: SettingSpec = { valid: value => value === 'asc' || value === 'desc' };
const AUTHORIZATION_BROWSER_SPEC: SettingSpec = {
  valid: value => value === 'null' || jsonObject(value),
  portable: false,
};
const FILTER_FIELD_PATTERN = /^agtools\.[a-z0-9_]+\.accounts_overview_filters\.(view_mode|workspace_view_mode|v2_view_mode|sort_by|sort_direction|filter_type|filter_types|tag_filter|tags|group_by_tag|group_filter|search_query)$/;
export const OVERVIEW_FILTER_VALUES_CHANGED_EVENT = 'agtools:accounts-overview-filter-values-changed';
const FILTER_FIELD_SPEC: SettingSpec = {
  valid: value => {
    try {
      JSON.parse(value);
      return true;
    } catch {
      return false;
    }
  },
  event: OVERVIEW_FILTER_VALUES_CHANGED_EVENT,
  portable: false,
};
const SIDE_NAV_LEGACY_FIELDS: Record<string, string> = {
  'agtools.side_nav.layout.v1': 'mode',
  'agtools.side_nav.classic_collapsed.v1': 'classicCollapsed',
};
const LEGACY_ANTIGRAVITY_SORT_FIELDS = {
  'agtools.antigravity.accounts_overview_filters.sort_by': 'accountsSortBy',
  'agtools.antigravity.accounts_overview_filters.sort_direction': 'accountsSortDirection',
} as const;

function settingFor(key: string): SettingSpec | undefined {
  if (Object.prototype.hasOwnProperty.call(settings, key)) return settings[key as FixedSettingKey];
  if ([CODEX_ACCOUNT_BROWSER_PREFIX, AUTHORIZATION_BROWSER_PREFIX].some(prefix => key.startsWith(prefix) && key.length > prefix.length)) {
    return AUTHORIZATION_BROWSER_SPEC;
  }
  if (/^agtools\.[a-z0-9_]+\.accounts_page_size$/.test(key) || key === 'codex-image-account-picker-page-size') {
    return PAGE_SIZE_SPEC;
  }
  if (/^agtools\.quick_actions\.v1\.[a-zA-Z0-9_.-]+$/.test(key)) return { valid: jsonObject };
  if (FILTER_FLAG_PATTERN.test(key)) return FILTER_FLAG_SPEC;
  if (FILTER_FIELD_PATTERN.test(key)) return FILTER_FIELD_SPEC;
  if (/^agtools\.group_tab_active\.[a-z0-9_-]+$/.test(key)) return ACTIVE_GROUP_SPEC;
  if (FLOW_NOTICE_PATTERN.test(key)) return FLOW_NOTICE_SPEC;
  if (/^agtools\.[a-z0-9_-]+\.instances\.sort_field$/.test(key)) return INSTANCE_SORT_FIELD_SPEC;
  if (/^agtools\.[a-z0-9_-]+\.instances\.sort_direction$/.test(key)) return INSTANCE_SORT_DIRECTION_SPEC;
  return undefined;
}

function knownKeys(...sources: string[][]): SettingKey[] {
  return [...new Set([...fixedKeys, ...Object.keys(LEGACY_ANTIGRAVITY_SORT_FIELDS), 'agtools.group_tab_active.codex', ...sources.flat()])]
    .filter(key => settingFor(key)) as SettingKey[];
}

const IPC_TIMEOUT_MS = 3000;

function withDeadline<T>(operation: Promise<T>): Promise<T> {
  let timer: ReturnType<typeof setTimeout>;
  return Promise.race([
    operation,
    new Promise<never>((_, reject) => {
      timer = setTimeout(() => reject(new Error('ui_preference_timeout')), IPC_TIMEOUT_MS);
    }),
  ]).finally(() => clearTimeout(timer));
}

let snapshot: Snapshot | null = null;
let hydration: Promise<void> | null = null;
let hydrated = false;
let invalidLegacyTopLayout: string | null = null;
interface SettingWrite {
  value: string;
  expectedRevision?: number;
  issued: boolean;
  waiters: Set<(error?: unknown) => void>;
}
const queuedByKey = new Map<SettingKey, SettingWrite[]>();
const pending = new Map<SettingKey, { value: string }>();
const subscribers = new Map<SettingKey, Set<() => void>>();

export function subscribeDurableUiSetting(key: SettingKey, listener: () => void): () => void {
  const listeners = subscribers.get(key) ?? new Set();
  subscribers.set(key, listeners);
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
    if (!listeners.size) subscribers.delete(key);
  };
}

function legacyStorage(): Storage | undefined {
  return globalThis.window?.localStorage ?? globalThis.localStorage;
}

function legacyKeys(): string[] {
  try {
    const storage = legacyStorage();
    if (!storage) return [];
    return Array.from({ length: storage.length }, (_, index) => storage.key(index))
      .filter((key): key is string => key !== null);
  } catch {
    return [];
  }
}

function readLegacy(key: SettingKey): string | null {
  try {
    const storage = legacyStorage();
    if (Object.prototype.hasOwnProperty.call(SIDE_NAV_LEGACY_FIELDS, key)) {
      const old = storage?.getItem('agtools.side_nav.store.v2');
      if (old) {
        try {
          const value = JSON.parse(old)?.state?.[SIDE_NAV_LEGACY_FIELDS[key]];
          if (typeof value === 'boolean') return value ? '1' : '0';
          if (typeof value === 'string' && settingFor(key)?.valid(value)) return value;
        } catch { /* Earlier individual keys can still be read. */ }
      }
    }
    const value = storage?.getItem(key) ?? null;
    if (value === null && Object.prototype.hasOwnProperty.call(LEGACY_ANTIGRAVITY_SORT_FIELDS, key)) {
      const raw = storage?.getItem(LEGACY_ANTIGRAVITY_SORT_FIELDS[key as keyof typeof LEGACY_ANTIGRAVITY_SORT_FIELDS]);
      return raw?.trim() ? JSON.stringify(raw.trim()) : null;
    }
    if (FLOW_NOTICE_PATTERN.test(key)) {
      if (value === 'true') return '1';
      if (value === 'false') return '0';
    }
    if (key === 'agtools.codex.accounts.overview_layout_mode' && (value === null || !settingFor(key)?.valid(value))) {
      const previous = storage?.getItem('agtools.codex.accounts_view_mode');
      return previous === 'list' || previous === 'grid' ? previous : null;
    }
    if (key === 'agtools.group_tab_active.codex' && value === null) {
      const previous = storage?.getItem('agtools.codex.accounts_overview_filters.active_group_id');
      if (previous) {
        const group: unknown = JSON.parse(previous);
        if (typeof group === 'string') return group;
      }
    }
    return value;
  } catch {
    return null;
  }
}

export function readDurableUiSetting(key: SettingKey): string | null {
  const preview = pending.get(key);
  if (preview) return preview.value;
  if (snapshot?.values[key] !== undefined) return snapshot.values[key];
  if (hydrated) return key === 'agtools.codex.top_layout.v1' ? invalidLegacyTopLayout : null;
  if (key === 'agtools.privacy_mode_enabled') return '1';
  const legacy = readLegacy(key);
  return legacy !== null && (key === 'agtools.codex.top_layout.v1' || settingFor(key)?.valid(legacy))
    ? legacy : null;
}

export function areDurableUiSettingsHydrated(): boolean {
  return hydrated;
}

export function readCommittedDurableUiSetting(key: OverviewFilterFlagKey): string | null {
  return snapshot?.values[key] ?? null;
}

function notify(key: SettingKey): void {
  subscribers.get(key)?.forEach(listener => listener());
  if (typeof window === 'undefined') return;
  const setting = settingFor(key);
  if (!setting?.event) return;
  const value = readDurableUiSetting(key);
  const detail = setting === FILTER_FLAG_SPEC
    ? { scope: FILTER_FLAG_PATTERN.exec(key)?.[1], enabled: value !== '0' }
    : setting === PAGE_SIZE_SPEC ? { key } : setting.detail?.(value);
  window.dispatchEvent(new CustomEvent(setting.event, { detail }));
}

// Project only missing presentation choices from the old UI. The native snapshot
// remains authoritative. Inherited values keep revision 0 until the first edit.
function inheritWorkspaceSettings(source: Record<string, string>): Record<string, string> {
  const values = { ...source };
  const fromTopBar = source['agtools.workspace.enabled.v1'] === '1';
  const inherit = (target: string, candidate?: string) => {
    if (values[target] === undefined && candidate !== undefined && settingFor(target)?.valid(candidate)) {
      values[target] = candidate;
    }
  };
  if (fromTopBar) {
    inherit(WORKSPACE_PINS_KEY, source['agtools.workspace.pins.v1']);
    inherit(WORKSPACE_CODEX_TOP_KEY, source['agtools.workspace.codex.top_layout.v1']);
  }
  inherit(WORKSPACE_COLLAPSE_KEY, source['agtools.side_nav.classic_collapsed.v1']);
  inherit(WORKSPACE_CODEX_TOP_KEY, source['agtools.codex.top_layout.v1']);
  for (const [key, value] of Object.entries(source)) {
    const match = /^agtools\.([a-z0-9_]+)\.accounts_page_size$/.exec(key);
    if (match && !/^(workspace_|v2_)/.test(match[1])) {
      const target = 'agtools.v2_' + match[1] + '.accounts_page_size';
      if (fromTopBar) inherit(target, source['agtools.workspace_' + match[1] + '.accounts_page_size']);
      inherit(target, value);
    } else if (fromTopBar && match?.[1].startsWith('workspace_')) {
      inherit(key.replace('agtools.workspace_', 'agtools.v2_'), value);
    }
    const view = /^agtools\.([a-z0-9_]+)\.accounts_overview_filters\.(?:workspace_)?view_mode$/.exec(key);
    if (view) {
      const base = 'agtools.' + view[1] + '.accounts_overview_filters.';
      if (fromTopBar) inherit(base + 'v2_view_mode', source[base + 'workspace_view_mode']);
      inherit(base + 'v2_view_mode', source[base + 'view_mode']);
    }
  }
  for (const [platform, key] of [['codex', 'agtools.codex.accounts.overview_layout_mode'], ['claude', 'agtools.claude.accounts_view_mode']]) {
    if (source[key] && settingFor(key)?.valid(source[key])) {
      inherit('agtools.' + platform + '.accounts_overview_filters.v2_view_mode', JSON.stringify(source[key]));
    }
  }
  return values;
}

export function applyDurableUiSnapshot(incoming: Snapshot, fromHydration = false): void {
  if (fromHydration) incoming = { ...incoming, values: inheritWorkspaceSettings(incoming.values) };
  const keys = knownKeys(hydrated ? [] : legacyKeys(), Object.keys(snapshot?.values ?? {}), Object.keys(incoming.values));
  const before = new Map(keys.map(key => [key, readDurableUiSetting(key)]));
  const next: Snapshot = { values: { ...snapshot?.values }, revisions: { ...snapshot?.revisions } };
  let filterFlagCommitted = false;
  for (const key of keys) {
    const value = incoming.values[key];
    const revision = incoming.revisions?.[key] ?? 0;
    if (value !== undefined && revision >= (next.revisions?.[key] ?? 0)) {
      if (FILTER_FLAG_PATTERN.test(key) && next.values[key] !== value) filterFlagCommitted = true;
      next.values[key] = value;
      next.revisions![key] = revision;
    }
  }
  // Keep only the committed layout as a first-frame hint. The versioned snapshot wins.
  const layout = next.values[INTERFACE_LAYOUT_KEY];
  if (isInterfaceLayout(layout) && snapshot?.values[INTERFACE_LAYOUT_KEY] !== layout) {
    try { legacyStorage()?.setItem(INTERFACE_LAYOUT_KEY, layout); }
    catch (error) { console.warn('[Layout] Could not cache startup preference', error); }
  }
  snapshot = next;
  if (fromHydration) hydrated = true;
  for (const key of keys) {
    if (before.get(key) !== readDurableUiSetting(key)) notify(key);
  }
  if ((fromHydration || filterFlagCommitted) && typeof window !== 'undefined') {
    window.dispatchEvent(new Event(OVERVIEW_FILTER_VALUES_CHANGED_EVENT));
  }
}

export function hydrateDurableUiSettings(): Promise<void> {
  if (hydration) return withDeadline(hydration);
  if (hydrated) return Promise.resolve();
  const legacy: Record<string, string> = {};
  for (const key of knownKeys(legacyKeys())) {
    const value = readLegacy(key);
    if (value !== null && settingFor(key)?.valid(value)) legacy[key] = value;
    else if (key === 'agtools.codex.top_layout.v1') invalidLegacyTopLayout = value;
  }
  hydration = invoke<Snapshot>('migrate_ui_preference_values', { legacy })
    .then(loaded => applyDurableUiSnapshot(loaded, true))
    .finally(() => { hydration = null; });
  return withDeadline(hydration);
}

function clearPreview(key: SettingKey, write: SettingWrite) {
  if (pending.get(key) !== write) return;
  pending.delete(key);
  if (readDurableUiSetting(key) !== write.value) notify(key);
}

// A key keeps ownership of its issued IPC until the native result arrives.
// Expired, unissued edits are removed immediately, even if the head never returns.
async function flushSettingWrites(key: SettingKey, queue: SettingWrite[]) {
  while (queue.length) {
    const write = queue[0];
    let failure: unknown;
    let committed: number | undefined;
    try {
      if (!hydrated) {
        await hydrateDurableUiSettings();
        // Edits queued before hydration share the first observed revision.
        // A conflict reload is not authorization to overwrite a later edit.
        for (const queued of queue) queued.expectedRevision ??= snapshot?.revisions?.[key] ?? 0;
      }
      if (!write.waiters.size) continue;
      const expectedRevision = write.expectedRevision ?? snapshot?.revisions?.[key] ?? 0;
      write.issued = true;
      const saved = await invoke<Snapshot>('update_ui_preference', { key, value: write.value, expectedRevision });
      applyDurableUiSnapshot(saved);
      committed = saved.revisions?.[key] ?? expectedRevision;
    } catch (error) {
      failure = error ?? new Error('ui_preference_write_failed');
      if (String(error).includes('ui_preference_revision_conflict')) {
        try {
          const current = await withDeadline(invoke<Snapshot>('load_ui_preferences'));
          applyDurableUiSnapshot(current);
        } catch (readError) {
          console.warn('[UI preferences] Failed to reload', key, readError);
        }
      }
    } finally {
      queue.shift();
      // Advance only through revisions acknowledged for this window's writes.
      if (queue[0] && committed !== undefined) {
        queue[0].expectedRevision = Math.max(queue[0].expectedRevision ?? 0, committed);
      }
      clearPreview(key, write);
      for (const settle of write.waiters) settle(failure);
    }
  }
  queuedByKey.delete(key);
}

export function saveDurableUiSetting(key: SettingKey, value: string, optimistic = false): Promise<void> {
  if (!settingFor(key)?.valid(value)) return Promise.reject(new Error('invalid_ui_preference'));
  const queue = queuedByKey.get(key) ?? [];
  const start = !queuedByKey.has(key);
  if (start) queuedByKey.set(key, queue);
  const last = queue[queue.length - 1];
  const write: SettingWrite = last?.value === value ? last : {
    value,
    expectedRevision: hydrated ? (snapshot?.revisions?.[key] ?? 0) : undefined,
    issued: false,
    waiters: new Set(),
  };
  if (last !== write) queue.push(write);
  const result = new Promise<void>((resolve, reject) => {
    const settle = (error?: unknown) => {
      clearTimeout(timer);
      write.waiters.delete(settle);
      if (error === undefined) resolve();
      else reject(error);
    };
    const timer = setTimeout(() => {
      const reason = write.issued ? 'ui_preference_timeout' : 'ui_preference_queue_timeout';
      settle(new Error(reason + ' ' + key));
      if (!write.waiters.size) {
        const index = queue.indexOf(write);
        if (index > 0) queue.splice(index, 1);
        clearPreview(key, write);
      }
    }, IPC_TIMEOUT_MS);
    write.waiters.add(settle);
  });
  if (optimistic) {
    pending.set(key, write);
    notify(key);
  }
  if (start) void flushSettingWrites(key, queue);
  return result;
}

export function previewDurableUiSetting(key: SettingKey, value: string): void {
  void saveDurableUiSetting(key, value, true).catch(error => console.warn('[UI preferences]', error));
}

function isPortable(key: SettingKey): boolean {
  return key !== 'agtools.codex.top_layout.v1' && settingFor(key)?.portable !== false;
}

export async function exportDurableUiSettings(): Promise<Record<string, string>> {
  await hydrateDurableUiSettings();
  return Object.fromEntries(knownKeys(Object.keys(snapshot?.values ?? {})).flatMap(key => {
    const value = snapshot?.values[key];
    return isPortable(key) && value !== undefined ? [[key, value]] : [];
  }));
}

export async function importDurableUiSettings(values: Record<string, unknown>): Promise<void> {
  if (!values || typeof values !== 'object' || Array.isArray(values)) throw new Error('invalid_ui_preference');
  const strings = Object.fromEntries(Object.entries(values).filter(
    (item): item is [string, string] => typeof item[1] === 'string',
  ));
  values = { ...inheritWorkspaceSettings(strings), ...values };
  const keys = knownKeys(Object.keys(values));
  for (const key of keys) {
    const value = values[key];
    if (!isPortable(key) || value === undefined) continue;
    if (typeof value !== 'string' || !settingFor(key)?.valid(value)) throw new Error('invalid_ui_preference');
  }
  for (const key of keys) {
    const value = values[key];
    if (isPortable(key) && typeof value === 'string') await saveDurableUiSetting(key, value);
  }
}
