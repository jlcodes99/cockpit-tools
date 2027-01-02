import { DialogFrame } from './components/DialogFrame';
import { readMainWindowPreferences } from './services/mainWindowPreferences';
import { CLI_PATH_LABELS, isCliPathApp, readCliLaunchPath, saveCliLaunchPath, type CliPathApp } from './utils/cliLaunchPath';
import { AcpRuntimeHelp, checkAcpRuntime } from './components/codex/AcpRuntimeHelp';
import { APP_PATH_LABELS, INSTANCE_START_COMMANDS, LAUNCH_ONLY_COMMANDS, isLaunchPathApp, readMissingLaunchPathApp, type LaunchPathApp } from './utils/appLaunchPath';
import { useWorkbuddyAiAccountStore } from './stores/useWorkbuddyAiAccountStore';
import { useZcodeAccountStore } from './stores/useZcodeAccountStore';
import { useT3codeAccountStore } from './stores/useT3codeAccountStore';
import { AppBackground } from './components/AppBackground';
import { LinuxWindowTitlebar } from './components/layout/LinuxWindowTitlebar';
import { WindowsWindowTitlebar } from './components/layout/WindowsWindowTitlebar';
import { CodexPathRecoveryDialog } from './components/codex/CodexPathRecoveryDialog';
import { recoverLegacyCodexPath } from './utils/codexPathRecoveryEvents';
import { subscribeTauriEvent } from "./utils/tauriEventListener";
import {
  Suspense,
  lazy,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type MouseEvent as ReactMouseEvent,
} from 'react';
import './App.css';
import { getVersion } from '@tauri-apps/api/app';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { invoke } from '@tauri-apps/api/core';
import { open } from '@tauri-apps/plugin-dialog';
import { openUrl } from '@tauri-apps/plugin-opener';
import { useTranslation } from 'react-i18next';
import { FolderOpen, RefreshCw } from 'lucide-react';
import { WorkspaceProvider, WorkspacePreferenceNotice, useWorkspace } from './components/workspace/WorkspaceProvider';
import { InterfaceLayoutDialog } from './components/layout/InterfaceLayoutDialog';
import { InterfaceLayoutProvider, useInterfaceLayout } from './components/layout/InterfaceLayout';
import { ClassicSideNav, useClassicSidebar } from './components/layout/ClassicSideNav';
import { WorkspaceNav } from './components/workspace/WorkspaceNav';
import { WorkspaceTools } from './components/workspace/WorkspaceTools';
import './components/workspace/workspace.css';
import './components/layout/InterfaceLayout.css';
import { BootReadyMarker, VisibleBootPage } from './components/BootReadyMarker';
import { GlobalModal } from './components/GlobalModal';
import { AntigravityRecoveryDialog } from './components/antigravity/AntigravityRecoveryDialog';
import { WindowsOperationDialog } from './components/WindowsOperationDialog';
import { CodexSwitchProgressModal } from './components/CodexSwitchProgressModal';
import { CodexCliDaemonNotice } from './components/CodexCliDaemonNotice';
import { CodexInstanceLaunchProgressModal } from './components/CodexInstanceLaunchProgressModal';
import { CodexPelicanHost } from './components/codex/pelican/CodexPelicanHost';
import { AnnouncementHost } from './components/AnnouncementCenter';
import { TopCenterPromoBanner } from './components/TopCenterPromoBanner';
import { RemoteEnvironmentBanner } from './components/remote-environment/RemoteEnvironmentBanner';
import { RemoteEnvironmentManageModal } from './components/remote-environment/RemoteEnvironmentManageModal';
import {
  isPageSupportedInRemoteEnvironment,
  LOCAL_ENVIRONMENT_ID,
  useRemoteEnvironmentStore,
} from './stores/useRemoteEnvironmentStore';
import type { QuickSettingsType } from './components/QuickSettingsPopover';
import type { LogViewerMode } from './components/LogViewerModal';
import { useCodexPageMounts } from './hooks/useCodexPageMounts';
import { useMainWindowNavigation } from './hooks/useMainWindowNavigation';
import { isPageAvailable, type Page } from './types/navigation';
import { isPlatformAvailable } from './types/platform';
import { isPrivacyModeEnabledByDefault, maskSensitiveValue } from './utils/privacy';
import { isTopPromoAdVisibleOnPage } from './utils/topPromoTargeting';
import { useAutoRefresh } from './hooks/useAutoRefresh';
import { listenForCodebuddyRateLimitQueries } from './utils/workbuddyLogLimits';
import { useCodexQuotaSync } from './hooks/useCodexQuotaSync';
import { useCodebuddyCnAccountSync } from './hooks/useCodebuddyCnAccountSync';
import { useEasterEggTrigger } from './hooks/useEasterEggTrigger';
import { useGlobalModal } from './hooks/useGlobalModal';
import { useGlobalModalStore } from './stores/useGlobalModalStore';
import { isRecentCodexSwitch } from './utils/codexDesktopLogin';
import { changeLanguage, getCurrentLanguage, localizedVersionJump, normalizeLanguage, syncLanguage } from './i18n';
import { refreshAfterAntigravityDeletion, useAccountStore } from './stores/useAccountStore';
import { useCodexAccountStore } from './stores/useCodexAccountStore';
import { useClaudeAccountStore } from './stores/useClaudeAccountStore';
import { useGitHubCopilotAccountStore } from './stores/useGitHubCopilotAccountStore';
import { useWindsurfAccountStore } from './stores/useWindsurfAccountStore';
import { useKiroAccountStore } from './stores/useKiroAccountStore';
import { useCursorAccountStore } from './stores/useCursorAccountStore';
import { useGrokAccountStore } from './stores/useGrokAccountStore';
import { useCodebuddyAccountStore } from './stores/useCodebuddyAccountStore';
import { useCodebuddyCnAccountStore } from './stores/useCodebuddyCnAccountStore';
import { formatQoderError } from './utils/qoderErrors';
import { useQoderAccountStore } from './stores/useQoderAccountStore';
import { useQoderCnAccountStore } from './stores/useQoderCnAccountStore';
import { useTraeAccountStore } from './stores/useTraeAccountStore';
import { useWorkbuddyAccountStore } from './stores/useWorkbuddyAccountStore';
import { useMinimaxCodeAccountStore } from './stores/useMinimaxCodeAccountStore';
import { useGeminiAccountStore } from './stores/useGeminiAccountStore';
import { useZedAccountStore } from './stores/useZedAccountStore';
import { antigravityAppPathTarget, getAntigravityRuntimeTarget, normalizeAntigravityRuntimeTarget, resolveAntigravityStartupTarget, setAntigravityRuntimeTarget } from './utils/antigravityRuntimeTarget';
import { useTopRightAdStore } from './stores/useTopRightAdStore';
import { useSponsorStore } from './stores/useSponsorStore';
import { useRemoteConfigStore } from './stores/useRemoteConfigStore';
import type { UpdateCheckResult, UpdateInfo } from './components/UpdateNotification';
import type {
  VersionJumpInfo, UpdateCheckSource,
  LinuxUpdateProgressPayload, UpdateAction,
} from './types/updater';
import type { RemoteUpdatePromptMode } from './types/remoteConfig';
import type { Update as UpdaterUpdate } from '@tauri-apps/plugin-updater';
import {
  parseUpdaterReleaseNotes, resolveUpdaterDownloadUrl,
} from './utils/updaterReleaseNotes';
import { savePendingUpdateNotes } from './services/localUpdateNotes';
import { CodexWakeupConfirmation } from './components/CodexWakeupConfirmation';
import { WakeupFailureAlert } from './components/WakeupFailureAlert';
import { initWakeupNotificationListener } from './utils/wakeupNotificationListener';
import {
  createUpdaterCanceledError,
  isRetryableUpdaterError,
  isUpdaterCanceledError,
  retryWithBackoff,
  sanitizeUpdaterErrorMessage,
  UPDATE_CHECK_RETRY_DELAYS_MS,
  UPDATE_DOWNLOAD_RETRY_DELAYS_MS,
} from './utils/updaterRetry';
import { initializeAntigravityWakeupState } from './services/antigravityWakeupStateService';
import { UpdatePromptPolicy } from './utils/updatePromptPolicy';
import { createUpdaterDownloadProgress } from './utils/updaterDownloadProgress';
import { useUpdaterRuntime } from './hooks/useUpdaterRuntime';
import { canInstallUpdateInAppForRuntime, linuxUpdateProgress } from './utils/linuxUpdateProgress';
import {
  dispatchExternalProviderImportEvent,
  normalizeExternalProviderImportPayload,
  type ExternalProviderImportPayload,
} from './utils/externalProviderImport';
import { runAutoBackupCycle } from './services/scheduledBackupService';
import {
  hydrateUserMemory,
} from './utils/userMemory';
import {
  getWorkbuddyAutoCheckinConfigAsync,
  stageWorkbuddyAutoCheckinLegacyLogs,
} from './services/workbuddyAutoCheckinService';
import { getMinimaxCodeAutoCheckinConfigAsync } from './services/minimaxCodeAutoCheckinService';
import { getTraeAutoCheckinConfigAsync } from './services/traeAutoCheckinService';
import { prepareCodexLocalAccessForRestart } from './services/codexLocalAccessService';
import { applyReducedMotion } from './utils/reducedMotion';
import { initLocalTimeZone } from './utils/localTimeZone';
import { isCodexInstanceAccountConflict } from './utils/codexInstanceLaunchConflict';
import {
  resolveUpdateActionAfterApplyFailure,
  resolveUpdateApplyFailureMessage,
  shouldResetPendingUpdateOnApplyFailure,
  type UpdateApplyFailureStage,
} from './utils/updateApplyFailureMessage';
import {
  applyWebviewUiScale,
  isUiScaleResetKey,
  isUiScaleZoomInKey,
  isUiScaleZoomOutKey,
  normalizeUiScale,
  stepUiScale,
  UI_SCALE_DEFAULT,
} from './utils/uiScale';
import {
  ACCOUNTS_CHANGED_EVENT, CURRENT_ACCOUNT_CHANGED_EVENT,
  type AccountSyncEventPayload,
  emitAccountsChanged,
  emitActivePlatformFocus,
  isAntigravityDeletionRefresh,
  resolvePlatformIdFromPage,
} from './utils/accountSyncEvents';

const FloatingCardWindow = lazy(() =>
  import('./pages/FloatingCardWindow').then(({ FloatingCardWindow }) => ({ default: FloatingCardWindow })),
);
const DashboardPage = lazy(() =>
  import('./pages/DashboardPage').then((module) => ({ default: module.DashboardPage })),
);
const AccountsPage = lazy(() =>
  import('./pages/AccountsPage').then((module) => ({ default: module.AccountsPage })),
);
const GeminiDesktopPage = lazy(() => import('./pages/GeminiDesktopPage'));
const AntigravityQuotaForecastPage = lazy(() => import('./pages/AntigravityQuotaForecastPage'));
const AntigravityTokenUsagePage = lazy(() =>
  import('./pages/AntigravityTokenUsagePage').then((module) => ({
    default: module.AntigravityTokenUsagePage,
  })),
);
const CodexAccountsPage = lazy(() =>
  import('./pages/CodexAccountsPage').then((module) => ({ default: module.CodexAccountsPage })),
);
const CodexApiServicePage = lazy(() =>
  import('./pages/CodexApiServicePage').then((module) => ({ default: module.CodexApiServicePage })),
);
const ClaudeAccountsPage = lazy(() =>
  import('./pages/ClaudeAccountsPage').then((module) => ({ default: module.ClaudeAccountsPage })),
);
const GitHubCopilotAccountsPage = lazy(() =>
  import('./pages/GitHubCopilotAccountsPage').then((module) => ({
    default: module.GitHubCopilotAccountsPage,
  })),
);
const WindsurfAccountsPage = lazy(() =>
  import('./pages/WindsurfAccountsPage').then((module) => ({ default: module.WindsurfAccountsPage })),
);
const KiroAccountsPage = lazy(() =>
  import('./pages/KiroAccountsPage').then((module) => ({ default: module.KiroAccountsPage })),
);
const CursorAccountsPage = lazy(() =>
  import('./pages/CursorAccountsPage').then((module) => ({ default: module.CursorAccountsPage })),
);
const GrokAccountsPage = lazy(() =>
  import('./pages/GrokAccountsPage').then((module) => ({ default: module.GrokAccountsPage })),
);
const CodebuddyAccountsPage = lazy(() =>
  import('./pages/CodebuddyAccountsPage').then((module) => ({ default: module.CodebuddyAccountsPage })),
);
const CodebuddyCnAccountsPage = lazy(() =>
  import('./pages/CodebuddyCnAccountsPage').then((module) => ({ default: module.CodebuddyCnAccountsPage })),
);
const CodebuddyCliAccountsPage = lazy(() =>
  import('./pages/CodebuddyCliAccountsPage').then((module) => ({ default: module.CodebuddyCliAccountsPage })),
);
const QoderAccountsPage = lazy(() =>
  import('./pages/QoderAccountsPage').then((module) => ({ default: module.QoderAccountsPage })),
);
const QoderCnAccountsPage = lazy(() =>
  import('./pages/QoderCnAccountsPage').then((module) => ({ default: module.QoderCnAccountsPage })),
);
const ZcodeAccountsPage = lazy(() =>
  import('./pages/ZcodeAccountsPage').then((module) => ({ default: module.ZcodeAccountsPage })),
);
const T3codeAccountsPage = lazy(() =>
  import('./pages/T3codeAccountsPage').then((module) => ({ default: module.T3codeAccountsPage })),
);
const OrcaAccountsPage = lazy(() =>
  import('./pages/OrcaAccountsPage').then((module) => ({ default: module.OrcaAccountsPage })),
);
const TraeAccountsPage = lazy(() =>
  import('./pages/TraeAccountsPage').then((module) => ({ default: module.TraeAccountsPage })),
);
const WorkbuddyAiAccountsPage = lazy(() => import('./pages/WorkbuddyAiAccountsPage').then(({ WorkbuddyAiAccountsPage }) => ({ default: WorkbuddyAiAccountsPage })));
const WorkbuddyAccountsPage = lazy(() =>
  import('./pages/WorkbuddyAccountsPage').then((module) => ({ default: module.WorkbuddyAccountsPage })),
);
const MinimaxCodeAccountsPage = lazy(() =>
  import('./pages/MinimaxCodeAccountsPage').then((module) => ({ default: module.MinimaxCodeAccountsPage })),
);
const ZedAccountsPage = lazy(() =>
  import('./pages/ZedAccountsPage').then((module) => ({ default: module.ZedAccountsPage })),
);
const WakeupTasksPage = lazy(() =>
  import('./pages/WakeupTasksPage').then((module) => ({ default: module.WakeupTasksPage })),
);
const WakeupVerificationPage = lazy(() =>
  import('./pages/WakeupVerificationPage').then((module) => ({
    default: module.WakeupVerificationPage,
  })),
);
const SettingsPage = lazy(() =>
  import('./pages/SettingsPage').then((module) => ({ default: module.SettingsPage })),
);
const ProxyManagementPage = lazy(() => import('./pages/ProxyManagementPage'));
const TwoFactorAuthPage = lazy(() =>
  import('./pages/TwoFactorAuthPage').then((module) => ({ default: module.TwoFactorAuthPage })),
);
const ClientExtensionsPage = lazy(() => import('./pages/ClientExtensionsPage'));
const ManualPage = lazy(() =>
  import('./pages/ManualPage').then((module) => ({ default: module.ManualPage })),
);
const ApiKeyFunPage = lazy(() =>
  import('./pages/ApiKeyFunPage').then((module) => ({ default: module.ApiKeyFunPage })),
);
const InstancesPage = lazy(() =>
  import('./pages/InstancesPage').then((module) => ({ default: module.InstancesPage })),
);
const PlatformLayoutModal = lazy(() =>
  import('./components/PlatformLayoutModal').then((module) => ({
    default: module.PlatformLayoutModal,
  })),
);
const UpdateNotification = lazy(() =>
  import('./components/UpdateNotification').then((module) => ({ default: module.UpdateNotification })),
);
const VersionJumpNotification = lazy(() =>
  import('./components/VersionJumpNotification').then((module) => ({ default: module.VersionJumpNotification })),
);
const CloseConfirmDialog = lazy(() =>
  import('./components/CloseConfirmDialog').then((module) => ({ default: module.CloseConfirmDialog })),
);
const BreakoutModal = lazy(() =>
  import('./components/easter-egg/BreakoutModal').then((module) => ({ default: module.BreakoutModal })),
);
const LogViewerModal = lazy(() =>
  import('./components/LogViewerModal').then((module) => ({ default: module.LogViewerModal })),
);

const ACTIVE_PAGE_STORAGE_KEY = 'agtools.active_page';
const RENDERABLE_PAGE_VALUES: readonly Page[] = [
  'dashboard',
  'api-relay',
  'overview',
  'gemini-desktop',
  'antigravity-usage',
  'antigravity-forecast',
  'codex',
  'claude',
  'claude-cli',
  'codex-api-service',
  'github-copilot',
  'windsurf',
  'kiro',
  'cursor',
  'grok',
  'codebuddy',
  'codebuddy-cn',
  'codebuddy-cli',
  'qoder',
  'qoder-cn',
  'zcode',
  't3code',
  'orca',
  'trae',
  'trae-solo',
  'trae-cn',
  'trae-solo-cn',
  'workbuddy',
  'workbuddy_ai',
  'minimaxcode',
  'zed',
  'instances',
  'wakeup',
  'verification',
  'proxy-management',
  'mcp-manager',
  'skills-manager',
  '2fa',
  'manual',
  'settings',
];
const RENDERABLE_PAGE_SET = new Set<string>(RENDERABLE_PAGE_VALUES.filter(isPageAvailable));

function normalizeStoredActivePage(value: string | null): Page | null {
  const normalized = value?.trim();
  if (!normalized) {
    return null;
  }
  return RENDERABLE_PAGE_SET.has(normalized) ? (normalized as Page) : null;
}

/** 启动页偏好：`last` 表示恢复上次页面，其它为具体 Page id */
function normalizeStartupPagePreference(value: string | null | undefined): 'last' | Page {
  if (resolveAntigravityStartupTarget(value)) return 'overview';
  const normalized = value?.trim().toLowerCase();
  if (!normalized || normalized === 'last') {
    return 'last';
  }
  return RENDERABLE_PAGE_SET.has(normalized) ? (normalized as Page) : 'last';
}

interface GeneralConfigTheme {
  theme: string;
  theme_color?: string;
  reduced_motion_enabled: boolean;
  ui_scale?: number;
}

interface GeneralConfigLanguage {
  language: string;
}

interface GeneralConfig extends GeneralConfigTheme, GeneralConfigLanguage {
  opencode_app_path: string;
  antigravity_app_path: string;
  antigravity_legacy_app_path: string;
  codex_app_path: string;
  codex_launch_on_switch: boolean;
  top_right_ad_visible?: boolean;
  vscode_app_path: string;
  windsurf_app_path: string;
  kiro_app_path: string;
  cursor_app_path: string;
  claude_app_path: string;
  claude_app_scan_roots: string;
  codebuddy_app_path: string;
  codebuddy_cn_app_path: string;
  qoder_app_path: string;
  qoder_cn_app_path: string;
  trae_app_path: string;
  trae_solo_app_path: string;
  trae_cn_app_path: string;
  trae_solo_cn_app_path: string;
  trae_app_scan_roots: string;
  trae_solo_app_scan_roots: string;
  trae_cn_app_scan_roots: string;
  trae_solo_cn_app_scan_roots: string;
  workbuddy_app_path: string;
  minimax_code_app_path: string;
  workbuddy_ai_app_path: string;
  zcode_app_path: string;
  t3code_app_path: string;
  orca_app_path: string;
  minimax_code_auto_refresh_minutes: number;
  minimax_code_region: string;
  minimax_code_quota_alert_enabled: boolean;
  minimax_code_quota_alert_threshold: number;
  zed_app_path: string;
}

type AppPathMissingDetail = {
  acpRuntime?: 'antigravity' | 'workbuddy';
  pathRuntimeTarget?: string;
  invalidWorkbuddyPath?: string;
  app: LaunchPathApp | CliPathApp;
  resume?: () => Promise<void>;
  cancel?: () => void;
  retry?:
    | { kind: 'configure' | 'cli'; runtimeTarget?: undefined }
    | { kind: 'default'; runtimeTarget?: string }
    | { kind: 'launchOnly'; runtimeTarget?: string; instanceId?: string }
    | { kind: 'instance'; instanceId?: string; runtimeTarget?: string }
    | { kind: 'switchAccount'; accountId?: string; runtimeTarget?: string; launch?: boolean }
    | { kind: 'codexCommand'; command: 'switch_codex_account' | 'codex_local_access_activate'; args: Record<string, unknown>; runtimeTarget?: undefined; instanceId?: undefined; accountId?: undefined };
};

type AppLaunchCandidate = {
  target_type: string;
  label: string;
  target: string;
  source: string;
  supports_multi_instance: boolean;
};

function isClaudeWindowsAppLaunchTarget(value: string): boolean {
  const trimmed = value.trim().toLowerCase();
  return trimmed.startsWith('shell:appsfolder\\') || trimmed.startsWith('shell:appsfolder/');
}


function isTraePlatformApp(app: string): app is 'trae' | 'trae_solo' | 'trae_cn' | 'trae_solo_cn' {
  return app === 'trae' || app === 'trae_solo' || app === 'trae_cn' || app === 'trae_solo_cn';
}

type TraePlatformApp = 'trae' | 'trae_solo' | 'trae_cn' | 'trae_solo_cn';

function getTraeAppPath(config: GeneralConfig, app: TraePlatformApp): string {
  switch (app) {
    case 'trae_solo':
      return config.trae_solo_app_path;
    case 'trae_cn':
      return config.trae_cn_app_path;
    case 'trae_solo_cn':
      return config.trae_solo_cn_app_path;
    case 'trae':
    default:
      return config.trae_app_path;
  }
}

const TOP_RIGHT_AD_REFRESH_INTERVAL_MS = 10 * 60 * 1000;
const REMOTE_CONFIG_FALLBACK_REFRESH_INTERVAL_MS = 60 * 60 * 1000;
const EXTERNAL_IMPORT_DEDUPE_WINDOW_MS = 30 * 1000;

type WakeupHistoryRecord = {
  id: string;
  timestamp: number;
  triggerType: string;
  triggerSource: string;
  taskName?: string;
  accountEmail: string;
  modelId: string;
  prompt?: string;
  success: boolean;
  message?: string;
  duration?: number;
};

type WakeupTaskResultPayload = {
  taskId: string;
  lastRunAt: number;
  records: WakeupHistoryRecord[];
};

type QuotaAlertPayload = {
  platform?: string;
  current_account_id?: string;
  current_email?: string;
  accountId?: string;
  email?: string;
  message?: string;
  threshold?: number;
  threshold_display?: string | null;
  lowest_percentage?: number;
  low_models?: string[];
  recommended_account_id?: string | null;
  recommended_email?: string | null;
  triggered_at?: number;
};

type QuotaAlertPlatform =
  | 'antigravity'
  | 'codex'
  | 'claude'
  | 'github_copilot'
  | 'windsurf'
  | 'kiro'
  | 'cursor'
  | 'grok'
  | 'codebuddy'
  | 'codebuddy_cn'
  | 'qoder'
  | 'qoder_cn'
  | 'trae'
  | 'workbuddy'
  | 'workbuddy_ai'
  | 'minimaxcode'
  | 'zed';
function buildExternalImportDedupeKey(payload: {
  providerId: string;
  page: string;
  token: string;
  importUrl?: string | null;
  apiBaseUrl?: string | null;
  minAppVersion?: string | null;
  rawUrl?: string | null;
}): string {
  return [
    payload.providerId,
    payload.page,
    payload.rawUrl ?? '',
    payload.importUrl ?? '',
    payload.apiBaseUrl ?? '',
    payload.minAppVersion ?? '',
    payload.token,
  ].join('|');
}

function parseVersionParts(value: string | null | undefined): number[] {
  if (!value) return [];
  return value
    .trim()
    .replace(/^v/i, '')
    .split(/[^\d]+/)
    .filter(Boolean)
    .map((part) => Number.parseInt(part, 10))
    .filter((part) => Number.isFinite(part) && part >= 0);
}

function isVersionLowerThan(currentVersion: string, minimumVersion: string): boolean {
  const currentParts = parseVersionParts(currentVersion);
  const minimumParts = parseVersionParts(minimumVersion);
  if (currentParts.length === 0 || minimumParts.length === 0) {
    return false;
  }
  const maxLength = Math.max(currentParts.length, minimumParts.length);
  for (let index = 0; index < maxLength; index += 1) {
    const current = currentParts[index] ?? 0;
    const minimum = minimumParts[index] ?? 0;
    if (current < minimum) return true;
    if (current > minimum) return false;
  }
  return false;
}

function normalizeQuotaAlertPlatform(platform: string | undefined): QuotaAlertPlatform {
  switch (platform) {
    case 'codex':
      return 'codex';
    case 'claude':
    case 'claude-cli':
      return 'claude';
    case 'github_copilot':
      return 'github_copilot';
    case 'windsurf':
      return 'windsurf';
    case 'kiro':
      return 'kiro';
    case 'cursor':
      return 'cursor';
    case 'grok':
      return 'grok';
    case 'codebuddy':
      return 'codebuddy';
    case 'codebuddy_cn':
      return 'codebuddy_cn';
    case 'qoder':
      return 'qoder';
    case 'qoder_cn':
      return 'qoder_cn';
    case 'trae':
    case 'trae-solo':
    case 'trae_solo':
    case 'trae-cn':
    case 'trae_cn':
    case 'trae-solo-cn':
    case 'trae_solo_cn':
      return 'trae';
    case 'workbuddy':
      return 'workbuddy';
    case 'workbuddy_ai':
      return 'workbuddy_ai';
    case 'minimaxcode':
      return 'minimaxcode';
    case 'zed':
      return 'zed';
    default:
      return 'antigravity';
  }
}

function getQuotaAlertPlatformLabel(
  platform: QuotaAlertPlatform,
  t: (key: string, defaultValue: string) => string,
): string {
  switch (platform) {
    case 'codex':
      return t('nav.codex', 'Codex');
    case 'claude':
      return t('nav.claude', 'Claude');
    case 'github_copilot':
      return t('nav.githubCopilot', 'GitHub Copilot');
    case 'windsurf':
      return 'Devin';
    case 'kiro':
      return 'Kiro';
    case 'cursor':
      return t('nav.cursor', 'Grok Build');
    case 'grok':
      return 'Grok CLI';
    case 'codebuddy':
      return 'CodeBuddy';
    case 'codebuddy_cn':
      return t('nav.codebuddyCn', 'WorkBuddy Code CN');
    case 'qoder':
      return t('nav.qoder', 'Qoder');
    case 'qoder_cn':
      return t('nav.qoderCn', 'Qoder CN');
    case 'trae':
      return t('nav.trae', 'Trae');
    case 'workbuddy':
      return t('nav.workbuddy', 'WorkBuddy');
    case 'workbuddy_ai':
      return t('nav.workbuddyAi', 'WorkBuddy AI');
    case 'minimaxcode':
      return t('nav.minimaxcode', 'MiniMax Code');
    case 'zed':
      return t('nav.zed', 'Zed');
    default:
      return t('nav.overview', 'Antigravity IDE');
  }
}

function getQuotaAlertTargetPage(platform: QuotaAlertPlatform): Page {
  switch (platform) {
    case 'codex':
      return 'codex';
    case 'claude':
      return 'claude';
    case 'github_copilot':
      return 'github-copilot';
    case 'windsurf':
      return 'windsurf';
    case 'kiro':
      return 'kiro';
    case 'cursor':
      return 'cursor';
    case 'grok':
      return 'grok';
    case 'codebuddy':
      return 'codebuddy';
    case 'codebuddy_cn':
      return 'codebuddy-cn';
    case 'qoder':
      return 'qoder';
    case 'qoder_cn':
      return 'qoder-cn';
    case 'trae':
      return 'trae';
    case 'workbuddy_ai':
      return 'workbuddy_ai';
    case 'workbuddy':
      return 'workbuddy';
    case 'minimaxcode':
      return 'minimaxcode';
    case 'zed':
      return 'zed';
    default:
      return 'overview';
  }
}

function getQuotaAlertQuickSettingsType(
  platform: QuotaAlertPlatform,
): QuickSettingsType {
  switch (platform) {
    case 'codex':
      return 'codex';
    case 'claude':
      return 'claude';
    case 'github_copilot':
      return 'github_copilot';
    case 'windsurf':
      return 'windsurf';
    case 'kiro':
      return 'kiro';
    case 'cursor':
      return 'cursor';
    case 'grok':
      return 'grok';
    case 'codebuddy':
      return 'codebuddy';
    case 'codebuddy_cn':
      return 'codebuddy_cn';
    case 'qoder':
      return 'qoder';
    case 'qoder_cn':
      return 'qoder_cn';
    case 'trae':
      return 'trae';
    case 'workbuddy_ai':
      return 'workbuddy_ai';
    case 'workbuddy':
      return 'workbuddy';
    case 'minimaxcode':
      return 'minimaxcode';
    case 'zed':
      return 'zed';
    default:
      return 'antigravity';
  }
}

function isElementVisible(element: HTMLElement): boolean {
  return element.getClientRects().length > 0;
}

function triggerPageRefreshButton(): boolean {
  const buttons = Array.from(
    document.querySelectorAll<HTMLButtonElement>('button.btn.btn-secondary.icon-only:not(:disabled)'),
  );

  const target = buttons.find((button) => {
    if (!isElementVisible(button)) {
      return false;
    }
    return !!button.querySelector('svg.lucide-refresh-cw');
  });

  if (!target) {
    return false;
  }

  target.click();
  return true;
}

function isWindowsPlatform(): boolean {
  const navWithUAData = navigator as Navigator & { userAgentData?: { platform?: string } };
  const platform = navWithUAData.userAgentData?.platform || navigator.platform || '';
  return platform.toLowerCase().includes('win');
}

function MainApp() {
  const { t, i18n } = useTranslation();
  const isLinux = /^linux\b/i.test(navigator.platform);
  const { view: workspaceView } = useWorkspace();
  const { classic, showChoice: showLayoutChoice, initialize: initializeLayout } = useInterfaceLayout();
  const [narrowWindow, setNarrowWindow] = useState(() => window.matchMedia('(max-width: 1040px)').matches);
  useEffect(() => {
    const query = window.matchMedia('(max-width: 1040px)');
    const update = () => {
      // Minimizing makes WebView2 report a tiny viewport; ignore it so restoring
      // the window doesn't flip narrowWindow and replay the sidebar animation.
      if (window.innerWidth < 320 || window.innerHeight < 200) {
        return;
      }
      setNarrowWindow(query.matches);
    };
    query.addEventListener('change', update);
    return () => query.removeEventListener('change', update);
  }, []);

  const [page, setCurrentPage] = useState<Page>(() => {
    try {
      const saved = normalizeStoredActivePage(localStorage.getItem(ACTIVE_PAGE_STORAGE_KEY));
      if (saved) {
        return saved;
      }
      localStorage.removeItem(ACTIVE_PAGE_STORAGE_KEY);
    } catch {}
    return 'dashboard';
  });
  const sidebar = useClassicSidebar(narrowWindow);
  const sharedDetail = page === 'settings' || page === 'antigravity-usage' || page === 'antigravity-forecast'
    || page === 'codex-api-service' || page === 'manual' || page === 'mcp-manager' || page === 'skills-manager'
    || page === '2fa' || (page === 'dashboard' && workspaceView !== 'home');
  const shell = classic ? sidebar.className + (sharedDetail ? ' workspace-shell' : '') : 'workspace-shell';
  const applyStartupPreference = useCallback((preference?: string) => {
    const preferred = normalizeStartupPagePreference(preference);
    const antigravityTarget = resolveAntigravityStartupTarget(preference);
    if (antigravityTarget) setAntigravityRuntimeTarget(antigravityTarget);
    if (preferred !== 'last') setCurrentPage(preferred);
  }, []);
  const setPage = useMainWindowNavigation(setCurrentPage, applyStartupPreference);
  const [cliForT3, setCliForT3] = useState<string>();
  const openCliInT3 = (id: string) => { setCliForT3(id); setPage('t3code'); };
  const { accounts: mountCodexAccounts, service: mountCodexService } = useCodexPageMounts(page);

  useEffect(() => {
    void import('./services/mfaRecoveryService')
      .then(({ startMfaRecovery }) => startMfaRecovery())
      .then(() => import('./services/apiKeyFunVault'))
      .then(({ initializeApiKeyFunVault }) => initializeApiKeyFunVault())
      .catch(() => console.warn('[Storage] Could not initialize saved credentials'));
    void hydrateUserMemory().catch(error => console.warn('[User memory]', error));
  }, []);

  useEffect(() => {
    try {
      const normalized = normalizeStoredActivePage(page);
      if (normalized) {
        localStorage.setItem(ACTIVE_PAGE_STORAGE_KEY, normalized);
      } else {
        localStorage.removeItem(ACTIVE_PAGE_STORAGE_KEY);
        setCurrentPage('dashboard');
      }
    } catch (e) {
      console.warn('Failed to save active page to localStorage:', e);
    }
  }, [page]);

  // 冷启动：根据用户配置自动恢复 Codex 代理接管状态
  useEffect(() => {
    void useCodexAccountStore.getState().restoreActiveTakeoverIfNeeded();
  }, []);

  // 主窗口切到某平台页（如 Grok）时，同步悬浮窗/菜单栏当前平台，避免一直停在默认 antigravity
  useEffect(() => {
    const platformId = resolvePlatformIdFromPage(page);
    if (!platformId) {
      return;
    }
    void emitActivePlatformFocus({
      platformId,
      page,
      reason: 'main-window-page',
    });
  }, [page]);
  const [showUpdateNotification, setShowUpdateNotification] = useState(false);
  const [updateNotificationKey, setUpdateNotificationKey] = useState(0);
  const [closeDialogTrayVisible, setCloseDialogTrayVisible] = useState<boolean | null>(null);
  const [logViewerMode, setLogViewerMode] = useState<LogViewerMode>('closed');
  const [showPlatformLayoutModal, setShowPlatformLayoutModal] = useState(false);
  const [platformLayoutRequestedGroupId, setPlatformLayoutRequestedGroupId] = useState<string | null>(null);
  const [showBreakout, setShowBreakout] = useState(false);
  const [hasBreakoutSession, setHasBreakoutSession] = useState(false);
  const [appPathMissing, setAppPathMissing] = useState<AppPathMissingDetail | null>(null);
  const appPathRequests = useRef<AppPathMissingDetail[]>([]);
  const advanceAppPathRequest = () => {
    appPathRequests.current.shift();
    setAppPathMissing(appPathRequests.current[0] ?? null);
  };
  const antigravityRecoveryTarget = normalizeAntigravityRuntimeTarget(appPathMissing?.retry?.runtimeTarget);
  const antigravityRecoveryApp = antigravityAppPathTarget(normalizeAntigravityRuntimeTarget(
    appPathMissing?.pathRuntimeTarget ?? antigravityRecoveryTarget,
  ));
  const [appPathSetting, setAppPathSetting] = useState(false);
  const [appPathDetecting, setAppPathDetecting] = useState(false);
  const [appPathDraft, setAppPathDraft] = useState('');
  const [appLaunchCandidates, setAppLaunchCandidates] = useState<AppLaunchCandidate[]>([]);
  const [appPathActionError, setAppPathActionError] = useState('');
  const [appPathScanError, setAppPathScanError] = useState('');
  const [versionJumpInfo, setVersionJumpInfo] = useState<VersionJumpInfo | null>(null);
  const [showVersionJumpNotification, setShowVersionJumpNotification] = useState(false);
  const [updateNotificationInfo, setUpdateNotificationInfo] = useState<UpdateInfo | null>(null);
  const [updateNotificationChecking, setUpdateNotificationChecking] = useState(false);
  const [updateRemindersEnabled, setUpdateRemindersEnabled] = useState(false);
  const [updateSkipError, setUpdateSkipError] = useState('');
  const [silentUpdateVersion, setSilentUpdateVersion] = useState<string | null>(null);
  const [updateAction, setUpdateAction] = useState<UpdateAction>({
    state: 'hidden',
    version: null,
    progress: 0,
    requiresInstall: true,
  });
  const [updateRetryStatus, setUpdateRetryStatus] = useState('');
  const [updateDownloadError, setUpdateDownloadError] = useState('');
  const [updateErrorDetails, setUpdateErrorDetails] = useState('');
  const pendingSilentUpdateRef = useRef<UpdaterUpdate | null>(null);
  const applyingUpdateRef = useRef(false);
  const activeUpdateDownloadRef = useRef<UpdaterUpdate | null>(null);
  const updateCancelRequestedRef = useRef(false);
  const updateDownloadTaskIdRef = useRef(0);
  const updateDownloadOwnerRef = useRef<'none' | 'shared' | 'linux'>('none');
  const updateCheckInFlightRef = useRef(false);
  const updateCheckRequestIdRef = useRef(0);
  const updatePromptPolicyRef = useRef(new UpdatePromptPolicy());
  const externalImportHandledAtRef = useRef<Map<string, number>>(new Map());
  const { showModal, closeModal } = useGlobalModal();
  const topRightAdState = useTopRightAdStore((state) => state.state);
  const fetchTopRightAdState = useTopRightAdStore((state) => state.fetchState);
  const forceRefreshTopRightAdState = useTopRightAdStore((state) => state.forceRefreshState);
  const sponsorModuleState = useSponsorStore((state) => state.state);
  const fetchSponsorModuleState = useSponsorStore((state) => state.fetchState);
  const sponsorModuleInitialized = useSponsorStore((state) => state.initialized);
  const fetchRemoteConfigState = useRemoteConfigStore((state) => state.fetchState);
  const sponsorEntryVisible = Boolean(sponsorModuleState.sponsorModule);
  const [topRightAdVisible, setTopRightAdVisible] = useState(true);
  const topRightAdVisibleRef = useRef<boolean | null>(null);
  const visibleTopCenterPromoAds = useMemo(
    () => topRightAdState.ads.filter((ad) => isTopPromoAdVisibleOnPage(ad, page)),
    [page, topRightAdState.ads],
  );
  const trayRefreshInFlightRef = useRef(false);
  const openPlatformLayoutModal = useCallback(() => {
    setPlatformLayoutRequestedGroupId(null);
    setShowPlatformLayoutModal(true);
  }, []);
  const openBreakout = useCallback(() => {
    setHasBreakoutSession(true);
    setShowBreakout(true);
  }, []);
  const ensureExternalImportVersionCompatible = useCallback(
    async (payload: ExternalProviderImportPayload): Promise<boolean> => {
      const requiredVersion = payload.minAppVersion?.trim().replace(/^v/i, '');
      if (!requiredVersion) return true;

      let currentVersion = '';
      try {
        currentVersion = await getVersion();
      } catch (error) {
        console.warn('[ExternalImport][App] 读取当前应用版本失败，已终止外部导入', error);
      }

      if (currentVersion && !isVersionLowerThan(currentVersion, requiredVersion)) {
        return true;
      }

      showModal({
        title: t('common.shared.externalImport.versionUnsupportedTitle', '应用版本过低'),
        description: t(
          'common.shared.externalImport.versionUnsupportedDesc',
          '暂不支持此方式，请下载最新版。',
        ),
        width: 'sm',
        actions: [
          {
            id: 'check-update',
            label: t('common.shared.externalImport.checkUpdate', '检查更新'),
            variant: 'primary',
            onClick: () => {
              window.dispatchEvent(
                new CustomEvent('update-check-requested', {
                  detail: { source: 'manual' satisfies UpdateCheckSource },
                }),
              );
            },
          },
          {
            id: 'close',
            label: t('common.close', '关闭'),
            variant: 'secondary',
          },
        ],
      });
      console.warn('[ExternalImport][App] 当前版本不支持外部导入方式，已终止导入', {
        currentVersion: currentVersion || null,
        providerId: payload.providerId,
      });
      return false;
    },
    [showModal, t],
  );

  const handleExternalProviderImportRawPayload = useCallback(async (rawPayload: unknown) => {
    const normalized = normalizeExternalProviderImportPayload(rawPayload);
    if (!normalized) {
      console.warn('[ExternalImport][App] payload 归一化失败，已忽略');
      return;
    }
    if (!(await ensureExternalImportVersionCompatible(normalized))) {
      return;
    }
    const now = Date.now();
    for (const [key, handledAt] of externalImportHandledAtRef.current) {
      if (now - handledAt > EXTERNAL_IMPORT_DEDUPE_WINDOW_MS) {
        externalImportHandledAtRef.current.delete(key);
      }
    }
    const dedupeKey = buildExternalImportDedupeKey(normalized);
    if (externalImportHandledAtRef.current.has(dedupeKey)) {
      console.info('[ExternalImport][App] 重复外部导入 payload 已忽略');
      return;
    }
    const handled = externalImportHandledAtRef.current;
    handled.set(dedupeKey, now);
    // The key contains import contents. Expire it even if no later link arrives.
    window.setTimeout(() => {
      if (handled.get(dedupeKey) === now) handled.delete(dedupeKey);
    }, EXTERNAL_IMPORT_DEDUPE_WINDOW_MS);
    console.info('[ExternalImport][App] payload 归一化成功:', {
      providerId: normalized.providerId,
      page: normalized.page,
      autoImport: normalized.autoImport,
      hasImportUrl: Boolean(normalized.importUrl),
    });
    setPage(normalized.page);
    window.setTimeout(() => {
      console.info('[ExternalImport][App] 分发前端外部导入事件');
      dispatchExternalProviderImportEvent(normalized);
    }, 0);
  }, [ensureExternalImportVersionCompatible]);
  const handleBreakoutMinimize = useCallback(() => {
    setShowBreakout(false);
  }, []);
  const handleBreakoutTerminate = useCallback(() => {
    setShowBreakout(false);
    setHasBreakoutSession(false);
  }, []);
  const handleResumeBreakout = useCallback(() => {
    if (!hasBreakoutSession) return;
    setShowBreakout(true);
  }, [hasBreakoutSession]);

  const {
    count: easterEggClickCount,
    registerClick: handleEasterEggTriggerClick,
    reset: resetEasterEggTrigger,
  } = useEasterEggTrigger({
    threshold: 20,
    windowMs: 8000,
    onTrigger: openBreakout,
  });
  const handleBreakoutEntryTriggerClick = useCallback(() => {
    if (hasBreakoutSession) {
      resetEasterEggTrigger();
      handleResumeBreakout();
      return;
    }
    handleEasterEggTriggerClick();
  }, [handleEasterEggTriggerClick, handleResumeBreakout, hasBreakoutSession, resetEasterEggTrigger]);
  
  // 启用自动刷新 hook
  useAutoRefresh();
  useCodexQuotaSync();
  useCodebuddyCnAccountSync();
  useEffect(listenForCodebuddyRateLimitQueries, []);

  // 初始化唤醒通知监听器
  useEffect(() => {
    initWakeupNotificationListener();
  }, []);

  useEffect(() => {
    let disposed = false;

    const syncLanguageFromConfig = async (event?: Event) => {
      try {
        const nextLanguage = await syncLanguage(
          readMainWindowPreferences(event).then(config => disposed ? '' : config.language),
        );
        if (disposed || !nextLanguage) {
          return;
        }
        window.dispatchEvent(
          new CustomEvent('general-language-updated', { detail: { language: nextLanguage } }),
        );
      } catch (error) {
        console.error('Failed to sync language config:', error);
      }
    };

    void syncLanguageFromConfig();
    void initLocalTimeZone();
    window.addEventListener('config-updated', syncLanguageFromConfig);
    return () => {
      disposed = true;
      window.removeEventListener('config-updated', syncLanguageFromConfig);
    };
  }, []);

  useEffect(() => {
    const handleRefreshShortcut = (event: KeyboardEvent) => {
      const isRefreshKey = event.key.toLowerCase() === 'r';
      const isWindowsF5 = isWindowsPlatform() && event.key === 'F5';
      const hasMainModifier = event.metaKey || event.ctrlKey;
      const matchMainRefresh = isRefreshKey && hasMainModifier && !event.altKey && !event.shiftKey;
      const matchWindowsRefresh = isWindowsF5 && !event.metaKey && !event.ctrlKey && !event.altKey && !event.shiftKey;
      if ((!matchMainRefresh && !matchWindowsRefresh) || event.repeat) {
        return;
      }
      event.preventDefault();
      event.stopPropagation();
      triggerPageRefreshButton();
    };

    window.addEventListener('keydown', handleRefreshShortcut, true);
    return () => {
      window.removeEventListener('keydown', handleRefreshShortcut, true);
    };
  }, []);

  // ⌘+/⌘-（Windows/Linux: Ctrl+/Ctrl-）步进界面缩放；⌘0 / Ctrl+0 重置。
  useEffect(() => {
    let disposed = false;
    let currentScale = UI_SCALE_DEFAULT;
    let saveTimer: number | null = null;
    let pendingScale: number | null = null;
    let saveQueue: Promise<void> = Promise.resolve();

    let latestRead = 0;
    const loadCurrentScale = async (event?: Event) => {
      const request = ++latestRead;
      try {
        const config = await readMainWindowPreferences(event);
        if (disposed || request !== latestRead) return;
        currentScale = normalizeUiScale(config.ui_scale);
      } catch (error) {
        console.error('Failed to load UI scale for shortcuts:', error);
      }
    };

    const persistScale = (scale: number) => {
      pendingScale = scale;
      if (saveTimer !== null) {
        window.clearTimeout(saveTimer);
      }
      saveTimer = window.setTimeout(() => {
        saveTimer = null;
        const toSave = pendingScale;
        pendingScale = null;
        if (toSave == null) return;
        saveQueue = saveQueue
          .catch(() => undefined)
          .then(async () => {
            if (disposed) return;
            try {
              await invoke('patch_general_config', {
                updates: { ui_scale: toSave },
              });
              window.dispatchEvent(new Event('config-updated'));
            } catch (error) {
              console.error('Failed to save UI scale:', error);
            }
          });
      }, 250);
    };

    const handleZoomShortcut = (event: KeyboardEvent) => {
      const hasMainModifier = event.metaKey || event.ctrlKey;
      if (!hasMainModifier || event.altKey) {
        return;
      }

      const zoomIn = isUiScaleZoomInKey(event);
      const zoomOut = isUiScaleZoomOutKey(event);
      const reset = isUiScaleResetKey(event);
      if (!zoomIn && !zoomOut && !reset) {
        return;
      }
      // 重置不需要连发；放大缩小允许按住连按。
      if (reset && event.repeat) {
        return;
      }

      event.preventDefault();
      event.stopPropagation();

      const nextScale = reset
        ? UI_SCALE_DEFAULT
        : stepUiScale(currentScale, zoomIn ? 1 : -1);
      if (nextScale === currentScale) {
        return;
      }
      ++latestRead;
      currentScale = nextScale;
      void applyWebviewUiScale(nextScale).catch((error) => {
        console.error('Failed to apply UI scale shortcut:', error);
      });
      persistScale(nextScale);
    };

    void loadCurrentScale();
    window.addEventListener('keydown', handleZoomShortcut, true);
    window.addEventListener('config-updated', loadCurrentScale);
    return () => {
      disposed = true;
      window.removeEventListener('keydown', handleZoomShortcut, true);
      window.removeEventListener('config-updated', loadCurrentScale);
      if (saveTimer !== null) {
        window.clearTimeout(saveTimer);
      }
    };
  }, []);

  useEffect(() => {
    void fetchTopRightAdState();
  }, [fetchTopRightAdState]);

  useEffect(() => {
    let disposed = false;

    let latestRead = 0;
    const loadTopRightAdVisible = async (event?: Event) => {
      const request = ++latestRead;
      try {
        const config = await readMainWindowPreferences(event);
        if (disposed || request !== latestRead) {
          return;
        }
        const nextVisible = config.top_right_ad_visible ?? true;
        const previousVisible = topRightAdVisibleRef.current;
        topRightAdVisibleRef.current = nextVisible;
        setTopRightAdVisible(nextVisible);
        if (previousVisible === false && nextVisible) {
          void forceRefreshTopRightAdState();
        }
      } catch (error) {
        if (disposed || request !== latestRead) {
          return;
        }
        console.error('Failed to load top-right ad visibility config:', error);
      }
    };

    void loadTopRightAdVisible();
    window.addEventListener('config-updated', loadTopRightAdVisible);
    return () => {
      disposed = true;
      window.removeEventListener('config-updated', loadTopRightAdVisible);
    };
  }, [forceRefreshTopRightAdState]);

  useEffect(() => {
    void fetchSponsorModuleState();
  }, [fetchSponsorModuleState]);

  useEffect(() => {
    let disposed = false;
    let timer: number | null = null;

    const scheduleNextRefresh = (delayMs: number) => {
      if (disposed) return;
      const normalizedDelay = Number.isFinite(delayMs) && delayMs >= 60_000
        ? delayMs
        : REMOTE_CONFIG_FALLBACK_REFRESH_INTERVAL_MS;
      timer = window.setTimeout(() => {
        void refresh(false);
      }, normalizedDelay);
    };

    const refresh = async (force: boolean) => {
      if (timer !== null) {
        window.clearTimeout(timer);
        timer = null;
      }
      const state = await fetchRemoteConfigState(force);
      scheduleNextRefresh(state.refreshIntervalMs);
    };

    void refresh(true);

    return () => {
      disposed = true;
      if (timer !== null) {
        window.clearTimeout(timer);
      }
    };
  }, [fetchRemoteConfigState]);

  useEffect(() => {
    const intervalId = window.setInterval(() => {
      void fetchTopRightAdState();
      void fetchSponsorModuleState();
    }, TOP_RIGHT_AD_REFRESH_INTERVAL_MS);
    return () => {
      window.clearInterval(intervalId);
    };
  }, [fetchSponsorModuleState, fetchTopRightAdState]);

  useEffect(() => {
    const handleLanguageChanged = () => {
      void fetchTopRightAdState();
      void fetchSponsorModuleState();
    };
    window.addEventListener('general-language-updated', handleLanguageChanged);
    return () => {
      window.removeEventListener('general-language-updated', handleLanguageChanged);
    };
  }, [fetchSponsorModuleState, fetchTopRightAdState]);

  useEffect(() => {
    const handleSponsorRoutesUpdated = () => {
      void useCodexAccountStore.getState().fetchAccounts();
      void useClaudeAccountStore.getState().fetchAccounts();
    };
    window.addEventListener('sponsor-routes-updated', handleSponsorRoutesUpdated);
    return () => {
      window.removeEventListener('sponsor-routes-updated', handleSponsorRoutesUpdated);
    };
  }, []);

  useEffect(() => {
    if (sponsorModuleInitialized && page === 'api-relay' && !sponsorEntryVisible) {
      setCurrentPage('dashboard');
    }
  }, [page, sponsorEntryVisible, sponsorModuleInitialized]);

  const openUpdateNotificationDetails = useCallback((source: UpdateCheckSource = 'manual') => {
    if (source === 'manual') updatePromptPolicyRef.current.openManual();
    setUpdateSkipError('');
    setUpdateNotificationKey(Date.now());
    setShowUpdateNotification(true);
  }, []);

  const openUpdateNotification = useCallback((source: UpdateCheckSource) => {
    if (source === 'manual') {
      window.dispatchEvent(new CustomEvent('update-check-started', { detail: { source } }));
    }
    openUpdateNotificationDetails();
  }, [openUpdateNotificationDetails]);

  const closeUpdateNotification = useCallback(() => {
    updatePromptPolicyRef.current.close();
    setShowUpdateNotification(false);
    setUpdateSkipError('');
    if (updateAction.state === 'hidden') {
      setUpdateNotificationInfo(null);
      setUpdateRetryStatus('');
      setUpdateDownloadError('');
      setUpdateErrorDetails('');
    }
  }, [updateAction.state]);

  const writeUpdateLog = useCallback((level: 'info' | 'warn' | 'error', message: string) => {
    void invoke('update_log', { level, message }).catch(() => {});
  }, []);

  const {
    updateRuntimeInfo, updateRuntimeInfoLoaded, updateRuntimeInfoRef, loadUpdateRuntimeInfo, runUpdaterCheck,
    recheckWindowsInstall,
  } = useUpdaterRuntime(writeUpdateLog);

  const openAutomaticUpdatePrompt = useCallback((
    version: string,
    mode: RemoteUpdatePromptMode,
  ) => {
    if (!updatePromptPolicyRef.current.openAutomatic(version, mode)) {
      return false;
    }
    openUpdateNotificationDetails('auto');
    writeUpdateLog('info', `远端更新策略已自动打开更新弹框: version=${version}`);
    return true;
  }, [openUpdateNotificationDetails, writeUpdateLog]);

  const applyUpdateReminderPreference = useCallback((enabled: boolean, revision?: number) => {
    const policy = updatePromptPolicyRef.current;
    if (!policy.applyPreference(enabled, revision)) return;
    setUpdateRemindersEnabled(policy.enabled);
    if (policy.shouldCloseAutomaticPrompt()) {
      policy.close();
      setShowUpdateNotification(false);
    }
  }, []);

  const prepareCodexLocalAccessBeforeRelaunch = useCallback(async () => {
    setUpdateRetryStatus(
      t('update_notification.stoppingApiService', '正在关闭 API 服务...'),
    );
    try {
      const state = await prepareCodexLocalAccessForRestart();
      writeUpdateLog(
        'info',
        `应用重启前已关闭 Codex API 服务监听: enabled=${Boolean(state.collection?.enabled)}, running=${state.running}`,
      );
    } catch (error) {
      const compactError = sanitizeUpdaterErrorMessage(error);
      writeUpdateLog(
        'warn',
        `应用重启前关闭 Codex API 服务监听失败，将继续重启: error=${compactError}`,
      );
      setUpdateRetryStatus(
        t(
          'update_notification.stopApiServiceFailedContinue',
          'API 服务未正常关闭，将继续重启...',
        ),
      );
    }
  }, [t, writeUpdateLog]);

  const restoreCodexLocalAccessAfterRelaunchFailure = useCallback(async () => {
    await invoke('codex_local_access_resume_after_failed_update').catch((error) => {
      writeUpdateLog(
        'warn',
        `应用重启失败后恢复 Codex API 服务状态失败: error=${sanitizeUpdaterErrorMessage(error)}`,
      );
    });
  }, [writeUpdateLog]);

  const prepareUpdateNotificationInfo = useCallback(async (update: UpdaterUpdate): Promise<UpdateInfo> => {
    const { releaseNotes, releaseNotesZh } = parseUpdaterReleaseNotes(update.body);
    const currentVersion = update.currentVersion || (await getVersion());
    const runtime = updateRuntimeInfoRef.current;
    const manualOnly = !canInstallUpdateInAppForRuntime(runtime, isLinux || isWindowsPlatform());
    return {
      current_version: currentVersion,
      latest_version: update.version,
      download_url: resolveUpdaterDownloadUrl(
        update.version,
        manualOnly ? undefined : update.rawJson,
        runtime?.windows_portable,
      ),
      release_notes: releaseNotes, release_notes_zh: releaseNotesZh,
    };
  }, [isLinux, updateRuntimeInfoRef]);

  const handleUpdateCheckResult = useCallback((result: UpdateCheckResult) => {
    const latestVersion = result.latestVersion;
    if (result.status === 'has_update' && latestVersion) {
      setUpdateAction((prev) => {
        if (prev.state === 'downloading' && prev.version === latestVersion) {
          return prev;
        }
        if ((prev.state === 'installing' || prev.state === 'authorizing') && prev.version === latestVersion) {
          return prev;
        }
        if (prev.state === 'ready' && prev.version === latestVersion) {
          return prev;
        }
        return {
          state: 'available',
          version: latestVersion,
          progress: 0,
          requiresInstall: true,
        };
      });
      setUpdateRetryStatus('');
    } else if (result.status === 'up_to_date') {
      setUpdateAction((prev) => {
        if (prev.state === 'ready' || prev.state === 'downloading' || prev.state === 'authorizing' || prev.state === 'installing') {
          return prev;
        }
        return {
          state: 'hidden',
          version: null,
          progress: 0,
          requiresInstall: true,
        };
      });
      setUpdateRetryStatus('');
      setUpdateDownloadError('');
      setUpdateErrorDetails('');
    }

    if (result.source === 'manual') {
      window.dispatchEvent(new CustomEvent('update-check-finished', { detail: result }));
    }
  }, []);

  useEffect(() => {
    let cancelled = false;
    const preferenceRevision = updatePromptPolicyRef.current.revision;
    invoke<{
      auto_check?: boolean;
      check_interval_hours?: number;
      auto_install?: boolean;
      last_run_version?: string;
      remind_on_update?: boolean;
      skipped_version?: string;
    }>('get_update_settings')
      .then((settings) => {
        if (cancelled) {
          return;
        }
        initializeLayout(settings?.last_run_version);
        applyUpdateReminderPreference(settings?.remind_on_update ?? true, preferenceRevision);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [applyUpdateReminderPreference, initializeLayout]);

  useEffect(() => {
    const handleUpdateReminderChanged = (event: Event) => {
      const detail = (event as CustomEvent<{ enabled?: boolean }>).detail;
      if (typeof detail?.enabled === 'boolean') {
        applyUpdateReminderPreference(detail.enabled);
      }
    };
    window.addEventListener('update-reminder-changed', handleUpdateReminderChanged as EventListener);
    return () => {
      window.removeEventListener('update-reminder-changed', handleUpdateReminderChanged as EventListener);
    };
  }, [applyUpdateReminderPreference]);

  const isLinuxManagedUpdate = updateRuntimeInfo?.platform === 'linux'
    && updateRuntimeInfo.linux_managed_install_supported;
  const canInstallUpdateInApp = canInstallUpdateInAppForRuntime(updateRuntimeInfo, isLinux || isWindowsPlatform());
  const installPathUnavailable = updateRuntimeInfo?.platform === 'windows'
    && !updateRuntimeInfo.windows_portable && updateRuntimeInfo.windows_update_path_safe === false;

  const closeUpdaterHandle = useCallback(async (handle: UpdaterUpdate | null | undefined) => {
    if (!handle) {
      return;
    }
    await handle.close().catch(() => {});
  }, []);

  const runModalUpdateCheck = useCallback(async (source: UpdateCheckSource) => {
    if (updateDownloadOwnerRef.current === 'linux') {
      openUpdateNotificationDetails(source);
      return;
    }
    const requestId = Date.now();
    updateCheckRequestIdRef.current = requestId;
    setUpdateNotificationInfo(null);
    setUpdateNotificationChecking(true);
    setUpdateRetryStatus('');
    setUpdateDownloadError('');
    setUpdateErrorDetails('');
    openUpdateNotification(source);

    try {
      const update = await retryWithBackoff(
        async () => runUpdaterCheck(),
        {
          delaysMs: UPDATE_CHECK_RETRY_DELAYS_MS,
          shouldRetry: isRetryableUpdaterError,
          onRetry: ({ retryIndex, totalRetries, delayMs, error }) => {
            if (updateCheckRequestIdRef.current !== requestId) {
              return;
            }
            const compactError = sanitizeUpdaterErrorMessage(error);
            setUpdateRetryStatus(
              t('update_notification.checkRetrying', {
                attempt: retryIndex,
                total: totalRetries,
              }),
            );
            writeUpdateLog(
              'warn',
              `交互式更新检查失败，准备重试(${retryIndex}/${totalRetries})，delay=${delayMs}ms，error=${compactError}`,
            );
          },
        },
      );

      if (updateCheckRequestIdRef.current !== requestId) {
        await closeUpdaterHandle(update);
        return;
      }

      setUpdateRetryStatus('');
      if (update) {
        const info = await prepareUpdateNotificationInfo(update);
        if (updateCheckRequestIdRef.current !== requestId) {
          await closeUpdaterHandle(update);
          return;
        }
        setUpdateNotificationInfo(info);
        handleUpdateCheckResult({
          source,
          status: 'has_update',
          currentVersion: info.current_version,
          latestVersion: info.latest_version,
        });
        await closeUpdaterHandle(update);
        return;
      }

      const currentVersion = await getVersion();
      if (updateCheckRequestIdRef.current !== requestId) {
        return;
      }
      updatePromptPolicyRef.current.close();
      setShowUpdateNotification(false);
      setUpdateNotificationInfo(null);
      handleUpdateCheckResult({
        source,
        status: 'up_to_date',
        currentVersion,
        latestVersion: currentVersion,
      });
    } catch (error) {
      if (updateCheckRequestIdRef.current !== requestId) {
        return;
      }
      console.error('[App] Interactive update check failed:', error);
      writeUpdateLog(
        'warn',
        `交互式更新检查失败，关闭弹窗: error=${sanitizeUpdaterErrorMessage(error)}`,
      );
      updatePromptPolicyRef.current.close();
      setShowUpdateNotification(false);
      setUpdateNotificationInfo(null);
      handleUpdateCheckResult({
        source,
        status: 'failed',
        error: String(error),
      });
    } finally {
      if (updateCheckRequestIdRef.current === requestId) {
        setUpdateNotificationChecking(false);
      }
    }
  }, [
    closeUpdaterHandle,
    handleUpdateCheckResult,
    openUpdateNotification,
    openUpdateNotificationDetails,
    prepareUpdateNotificationInfo,
    runUpdaterCheck,
    t,
    writeUpdateLog,
  ]);

  const handleApplyPendingUpdate = useCallback(async (): Promise<void | false> => {
    if (applyingUpdateRef.current) return;
    applyingUpdateRef.current = true;
    const targetVersion = updateAction.version || silentUpdateVersion || '';
    const shouldInstall = updateAction.state === 'ready'
      ? updateAction.requiresInstall
      : Boolean(pendingSilentUpdateRef.current);
    let failureStage: UpdateApplyFailureStage = 'prepare';
    try {
      writeUpdateLog(
        'info',
        `用户点击立即重启应用更新: version=${targetVersion || 'unknown'}, install_before_restart=${shouldInstall}`,
      );
      const pendingUpdate = pendingSilentUpdateRef.current;
      if (shouldInstall && isWindowsPlatform()) {
        if (!pendingUpdate) return false;
        const runtime = await recheckWindowsInstall(pendingUpdate.rawJson);
        if (pendingSilentUpdateRef.current !== pendingUpdate) return false;
        if (!canInstallUpdateInAppForRuntime(runtime, true)) {
          // Do not stop the API or reuse the old installer URL for a manual update.
          pendingSilentUpdateRef.current = null;
          setSilentUpdateVersion(null);
          setUpdateRetryStatus('');
          setUpdateErrorDetails('');
          setUpdateDownloadError(runtime ? '' : t('update_notification.autoUpdateFailed'));
          setUpdateAction({ state: 'available', version: pendingUpdate.version, progress: 0, requiresInstall: true });
          setUpdateNotificationInfo(await prepareUpdateNotificationInfo(pendingUpdate));
          openUpdateNotificationDetails();
          await closeUpdaterHandle(pendingUpdate);
          return false;
        }
      }
      setUpdateRetryStatus(
        t('update_notification.stoppingApiService', '正在关闭 API 服务...'),
      );
      setUpdateDownloadError('');
      setUpdateErrorDetails('');
      await prepareCodexLocalAccessBeforeRelaunch();
      failureStage = 'install';
      if (shouldInstall && pendingUpdate) {
        await pendingUpdate.install();
      }
      if (pendingUpdate) {
        await pendingUpdate.close().catch(() => {});
        pendingSilentUpdateRef.current = null;
      }
      setSilentUpdateVersion(null);
      setUpdateRetryStatus('');
      setUpdateDownloadError('');
      setUpdateErrorDetails('');
      setUpdateAction({
        state: 'ready',
        version: targetVersion || null,
        progress: 100,
        requiresInstall: false,
      });
      failureStage = 'relaunch';
      await invoke('relaunch_after_update');
    } catch (error) {
      console.error('[App] Failed to apply pending update:', error);
      const compactError = sanitizeUpdaterErrorMessage(error);
      const runtimeInfo = updateRuntimeInfoRef.current ?? updateRuntimeInfo;
      const errorMessage = resolveUpdateApplyFailureMessage(
        t,
        failureStage,
        runtimeInfo?.macos_translocated === true,
      );
      // Only reset out of ready when the pending update has not been installed yet.
      const shouldResetReadyState = shouldResetPendingUpdateOnApplyFailure(
        failureStage,
        shouldInstall,
      );
      const failedPendingUpdate = shouldResetReadyState ? pendingSilentUpdateRef.current : null;
      if (shouldResetReadyState) {
        pendingSilentUpdateRef.current = null;
      }
      writeUpdateLog(
        'error',
        `用户手动应用更新失败: stage=${failureStage}, error=${compactError}`,
      );
      if (failedPendingUpdate) {
        await closeUpdaterHandle(failedPendingUpdate);
      }
      await restoreCodexLocalAccessAfterRelaunchFailure();
      if (shouldResetReadyState) {
        setSilentUpdateVersion(null);
        setUpdateAction((prev) =>
          resolveUpdateActionAfterApplyFailure(prev, targetVersion, failureStage, shouldInstall),
        );
      }
      setUpdateRetryStatus('');
      setUpdateDownloadError(errorMessage);
      setUpdateErrorDetails(compactError);
      throw error;
    } finally {
      applyingUpdateRef.current = false;
    }
  }, [
    closeUpdaterHandle,
    openUpdateNotificationDetails,
    prepareUpdateNotificationInfo,
    prepareCodexLocalAccessBeforeRelaunch,
    recheckWindowsInstall,
    restoreCodexLocalAccessAfterRelaunchFailure,
    silentUpdateVersion,
    updateAction,
    updateRuntimeInfo,
    t,
    writeUpdateLog,
  ]);

  const runLinuxManagedUpdate = useCallback(async (expectedVersion: string) => {
    if (updateDownloadOwnerRef.current !== 'none') return;
    updateDownloadOwnerRef.current = 'linux';
    setUpdateRetryStatus('');
    setUpdateDownloadError('');
    setUpdateErrorDetails('');
    setSilentUpdateVersion(null);
    setUpdateAction({
      state: 'downloading',
      version: expectedVersion,
      progress: 0,
      requiresInstall: false,
    });

    if (pendingSilentUpdateRef.current) {
      await closeUpdaterHandle(pendingSilentUpdateRef.current);
      pendingSilentUpdateRef.current = null;
    }

    writeUpdateLog('info', `Linux 托管更新开始执行: version=${expectedVersion}`);

    try {
      await invoke('install_linux_update', {
        expectedVersion,
      });

      setUpdateAction({
        state: 'ready',
        version: expectedVersion,
        progress: 100,
        requiresInstall: false,
      });
      setUpdateRetryStatus(t('update_notification.installSuccess', '更新已安装，正在重启...'));
      setUpdateDownloadError('');
      setUpdateErrorDetails('');

      let relaunchStage: 'prepare' | 'relaunch' = 'prepare';
      try {
        await prepareCodexLocalAccessBeforeRelaunch();
        relaunchStage = 'relaunch';
        await invoke('relaunch_after_update');
      } catch (error) {
        const compactError = sanitizeUpdaterErrorMessage(error);
        console.error('[App] Linux managed update installed but relaunch failed:', error);
        writeUpdateLog(
          'error',
          `Linux 托管更新安装完成但重启失败: version=${expectedVersion}, error=${compactError}`,
        );
        setUpdateRetryStatus('');
        setUpdateDownloadError(
          relaunchStage === 'prepare'
            ? t('update_notification.stopApiServiceFailed', '无法关闭 API 服务，请先停用后重试。')
            : t('update_notification.restartRequiredAfterInstall', '更新已安装，请手动重启应用完成切换。'),
        );
        setUpdateErrorDetails(compactError);
        await restoreCodexLocalAccessAfterRelaunchFailure();
      }
    } catch (error) {
      const cancelled = isUpdaterCanceledError(error);
      const compactError = sanitizeUpdaterErrorMessage(error);
      writeUpdateLog(cancelled ? 'info' : 'error', `Linux 托管更新未完成: version=${expectedVersion}, error=${compactError}`);
      setUpdateRetryStatus('');
      setUpdateDownloadError(
        cancelled ? t('update_notification.updateCancelled')
          : t('update_notification.installFailed', '系统安装失败，请稍后重试或手动下载安装。'),
      );
      setUpdateErrorDetails(cancelled ? '' : compactError);
      setUpdateAction((prev) => ({
        state: 'available',
        version: expectedVersion,
        progress: 0,
        requiresInstall: true,
        debPackagePath: prev.version === expectedVersion ? prev.debPackagePath : undefined,
      }));
      openUpdateNotificationDetails();
    } finally {
      updateDownloadOwnerRef.current = 'none';
    }
  }, [
    closeUpdaterHandle,
    openUpdateNotificationDetails,
    prepareCodexLocalAccessBeforeRelaunch,
    restoreCodexLocalAccessAfterRelaunchFailure,
    t,
    writeUpdateLog,
  ]);

  const runSharedUpdateDownload = useCallback(async (
    expectedVersion: string,
    initialUpdate?: UpdaterUpdate,
  ) => {
    if (updateDownloadOwnerRef.current !== 'none' || pendingSilentUpdateRef.current) {
      if (initialUpdate !== activeUpdateDownloadRef.current && initialUpdate !== pendingSilentUpdateRef.current) {
        await closeUpdaterHandle(initialUpdate);
      }
      writeUpdateLog('info', `复用已有更新任务，跳过重复下载: version=${expectedVersion}`);
      return;
    }
    const taskId = ++updateDownloadTaskIdRef.current;
    updateCancelRequestedRef.current = false;
    updateDownloadOwnerRef.current = 'shared';
    setUpdateRetryStatus('');
    setUpdateDownloadError('');
    setUpdateErrorDetails('');
    setUpdateAction({
      state: 'downloading',
      version: expectedVersion,
      progress: 0,
      requiresInstall: true,
    });
    writeUpdateLog('info', `统一更新任务开始下载: version=${expectedVersion}`);

    let usedAttempts = 0;
    try {
      const downloadedUpdate = await retryWithBackoff(
        async (attempt) => {
          usedAttempts = attempt;
          if (updateCancelRequestedRef.current || updateDownloadTaskIdRef.current !== taskId) {
            throw createUpdaterCanceledError();
          }

          let candidate: UpdaterUpdate | null = null;
          let acceptingProgress = true;
          try {
            candidate = attempt === 1 && initialUpdate ? initialUpdate : await runUpdaterCheck();
            if (!candidate) {
              throw new Error('No update available from updater plugin');
            }
            if (updateCancelRequestedRef.current || updateDownloadTaskIdRef.current !== taskId) {
              throw createUpdaterCanceledError();
            }
            activeUpdateDownloadRef.current = candidate;

            const candidateVersion = candidate.version;
            savePendingUpdateNotes(candidateVersion, candidate.body);
            const trackProgress = createUpdaterDownloadProgress();
            await candidate.download((event) => {
              if (!acceptingProgress || updateCancelRequestedRef.current
                || updateDownloadTaskIdRef.current !== taskId
                || activeUpdateDownloadRef.current !== candidate) {
                return;
              }
              const progress = trackProgress(event);
              setUpdateAction((prev) => {
                if (!acceptingProgress || prev.state !== 'downloading' || updateDownloadTaskIdRef.current !== taskId) {
                  return prev;
                }
                return {
                  ...prev,
                  version: candidateVersion,
                  progress,
                };
              });
            });

            if (updateCancelRequestedRef.current || updateDownloadTaskIdRef.current !== taskId) {
              throw createUpdaterCanceledError();
            }

            return candidate;
          } catch (error) {
            acceptingProgress = false;
            if (candidate) {
              await closeUpdaterHandle(candidate);
            }
            if (activeUpdateDownloadRef.current === candidate) {
              activeUpdateDownloadRef.current = null;
            }
            throw error;
          }
        },
        {
          delaysMs: UPDATE_DOWNLOAD_RETRY_DELAYS_MS,
          shouldRetry: isRetryableUpdaterError,
          onRetry: ({ retryIndex, totalRetries, delayMs, error }) => {
            if (updateCancelRequestedRef.current || updateDownloadTaskIdRef.current !== taskId) {
              throw createUpdaterCanceledError();
            }
            const compactError = sanitizeUpdaterErrorMessage(error);
            setUpdateRetryStatus(
              t('update_notification.downloadRetrying', {
                attempt: retryIndex,
                total: totalRetries,
              }),
            );
            writeUpdateLog(
              'warn',
              `统一更新下载失败，准备重试(${retryIndex}/${totalRetries})，delay=${delayMs}ms，error=${compactError}`,
            );
            setUpdateAction((prev) => {
              if (prev.state !== 'downloading' || updateDownloadTaskIdRef.current !== taskId) {
                return prev;
              }
              return {
                ...prev,
                progress: 0,
              };
            });
          },
        },
      );

      if (updateCancelRequestedRef.current || updateDownloadTaskIdRef.current !== taskId) {
        await closeUpdaterHandle(downloadedUpdate);
        return;
      }

      if (pendingSilentUpdateRef.current) {
        await closeUpdaterHandle(pendingSilentUpdateRef.current);
      }
      pendingSilentUpdateRef.current = downloadedUpdate;
      activeUpdateDownloadRef.current = null;
      setSilentUpdateVersion(downloadedUpdate.version);
      setUpdateRetryStatus('');
      setUpdateDownloadError('');
      setUpdateErrorDetails('');
      setUpdateAction({
        state: 'ready',
        version: downloadedUpdate.version,
        progress: 100,
        requiresInstall: true,
      });
      writeUpdateLog('info', `统一更新下载完成，等待重启安装: version=${downloadedUpdate.version}`);
      return downloadedUpdate.version;
    } catch (error) {
      if (isUpdaterCanceledError(error) || updateCancelRequestedRef.current || updateDownloadTaskIdRef.current !== taskId) {
        writeUpdateLog('info', `统一更新下载已取消: version=${expectedVersion}`);
        if (updateDownloadTaskIdRef.current !== taskId) return;
        setUpdateRetryStatus(t('update_notification.updateCancelled', '已取消更新'));
        setUpdateDownloadError('');
        setUpdateErrorDetails('');
        return;
      }

      console.error('[App] Shared update download failed:', error);
      writeUpdateLog('error', `统一更新下载失败: error=${sanitizeUpdaterErrorMessage(error)}`);
      setUpdateRetryStatus('');
      setUpdateDownloadError(
        t('update_notification.autoUpdateFailedAfterRetries', {
          count: Math.max(usedAttempts, 1),
        }),
      );
      setUpdateErrorDetails(sanitizeUpdaterErrorMessage(error));
      setUpdateAction({
        state: 'available',
        version: expectedVersion,
        progress: 0,
        requiresInstall: true,
      });
      throw error;
    } finally {
      if (updateDownloadTaskIdRef.current === taskId && updateDownloadOwnerRef.current === 'shared') {
        updateDownloadOwnerRef.current = 'none';
      }
    }
  }, [closeUpdaterHandle, runUpdaterCheck, t, writeUpdateLog]);

  const cancelUpdateDownload = useCallback(async () => {
    if (updateAction.state !== 'downloading') {
      return;
    }
    if (updateDownloadOwnerRef.current !== 'shared') {
      writeUpdateLog('info', '当前下载任务不支持取消（非统一更新任务）');
      return;
    }

    const version = updateAction.version;
    updateCancelRequestedRef.current = true;
    updateDownloadTaskIdRef.current += 1;
    setUpdateRetryStatus('');
    setUpdateDownloadError('');
    setUpdateErrorDetails('');

    const active = activeUpdateDownloadRef.current;
    if (active) {
      await closeUpdaterHandle(active);
      activeUpdateDownloadRef.current = null;
    }

    if (version) {
      setUpdateAction({
        state: 'available',
        version,
        progress: 0,
        requiresInstall: true,
      });
    } else {
      setUpdateAction({
        state: 'hidden',
        version: null,
        progress: 0,
        requiresInstall: true,
      });
    }
    updateDownloadOwnerRef.current = 'none';
    writeUpdateLog('info', `用户取消统一更新下载: version=${version || 'unknown'}`);
  }, [closeUpdaterHandle, updateAction.state, updateAction.version, writeUpdateLog]);

  const handleUpdatePrimaryAction = useCallback(async () => {
    updatePromptPolicyRef.current.openManual();
    if (updateAction.state === 'downloading') {
      openUpdateNotificationDetails();
      return;
    }
    if (updateAction.state === 'authorizing' || updateAction.state === 'installing') {
      return;
    }

    if (updateAction.state === 'ready') {
      try {
        await handleApplyPendingUpdate();
      } catch (error) {
        console.error('[App] Update restart failed:', error);
        writeUpdateLog('error', `更新重启失败: error=${sanitizeUpdaterErrorMessage(error)}`);
        openUpdateNotificationDetails();
      }
      return;
    }

    if (updateAction.state !== 'available' || !updateAction.version) {
      return;
    }

    const expectedVersion = updateAction.version;
    const runtimeInfo = await loadUpdateRuntimeInfo();
    const linuxManagedUpdate = runtimeInfo?.platform === 'linux'
      && runtimeInfo.linux_managed_install_supported;
    const inAppUpdateSupported = canInstallUpdateInAppForRuntime(runtimeInfo, isLinux || isWindowsPlatform());

    if (!inAppUpdateSupported) {
      const downloadUrl =
        (!isWindowsPlatform() && updateNotificationInfo?.latest_version === expectedVersion
          ? updateNotificationInfo.download_url
          : '')
        || resolveUpdaterDownloadUrl(expectedVersion, undefined, runtimeInfo?.windows_portable);
      writeUpdateLog(
        'info',
        `当前安装方式(${runtimeInfo?.platform || 'unknown'})不支持应用内更新，改为打开手动下载链接: version=${expectedVersion}`,
      );
      try {
        await openUrl(downloadUrl);
      } catch {
        window.open(downloadUrl, '_blank');
      }
      closeUpdateNotification();
      return;
    }

    try {
      if (linuxManagedUpdate) {
        await runLinuxManagedUpdate(expectedVersion);
      } else {
        await runSharedUpdateDownload(expectedVersion);
      }
    } catch (error) {
      console.error('[App] Update download failed:', error);
      writeUpdateLog('error', `更新下载失败: error=${sanitizeUpdaterErrorMessage(error)}`);
      openUpdateNotificationDetails();
    }
  }, [
    closeUpdateNotification,
    handleApplyPendingUpdate,
    isLinux,
    loadUpdateRuntimeInfo,
    openUpdateNotificationDetails,
    runLinuxManagedUpdate,
    runSharedUpdateDownload,
    updateAction,
    updateNotificationInfo,
    writeUpdateLog,
  ]);

  const handleQuickUpdateActionClick = useCallback(() => {
    const shouldOpenUpdateDetails = updateAction.state !== 'hidden'
      && (
        updateRemindersEnabled
        || updateAction.state === 'downloading'
        || updateAction.state === 'authorizing'
        || updateAction.state === 'installing'
        || updateAction.state === 'ready'
      );

    if (!shouldOpenUpdateDetails) {
      if (versionJumpInfo) {
        (
          window as Window & {
            __agtoolsVersionJumpModalRequestedAt?: number;
          }
        ).__agtoolsVersionJumpModalRequestedAt = performance.now();
        setShowVersionJumpNotification(true);
      }
      return;
    }

    if (updateAction.state === 'installing') {
      return;
    }

    openUpdateNotificationDetails();
  }, [openUpdateNotificationDetails, updateAction.state, updateRemindersEnabled, versionJumpInfo]);

  const handleSkipUpdateVersion = useCallback(async () => {
    const targetVersion = updateNotificationInfo?.latest_version;
    if (!targetVersion) {
      return;
    }
    setUpdateSkipError('');
    try {
      await invoke('patch_update_settings', { skippedVersion: targetVersion });
      const pendingUpdate = pendingSilentUpdateRef.current;
      if (pendingUpdate && pendingUpdate.version === targetVersion) {
        await closeUpdaterHandle(pendingUpdate);
        pendingSilentUpdateRef.current = null;
      }
      writeUpdateLog('info', `用户跳过更新版本: version=${targetVersion}`);
      setUpdateAction((prev) => {
        if (
          prev.version === targetVersion
          && (prev.state === 'available' || prev.state === 'downloading' || prev.state === 'ready')
        ) {
          return {
            state: 'hidden',
            version: null,
            progress: 0,
            requiresInstall: true,
          };
        }
        return prev;
      });
      updatePromptPolicyRef.current.close();
      setShowUpdateNotification(false);
      setUpdateNotificationInfo(null);
      setUpdateRetryStatus('');
      setUpdateDownloadError('');
      setUpdateErrorDetails('');
      setSilentUpdateVersion(null);
      updateDownloadOwnerRef.current = 'none';
      setUpdateSkipError('');
    } catch (error) {
      console.error('[App] Failed to skip update version:', error);
      setUpdateSkipError(
        t('update_notification.skipFailed', {
          error: sanitizeUpdaterErrorMessage(error),
        }),
      );
      writeUpdateLog('error', `跳过更新版本失败: error=${sanitizeUpdaterErrorMessage(error)}`);
    }
  }, [closeUpdaterHandle, t, updateNotificationInfo, writeUpdateLog]);

  useEffect(() => {
    return () => {
      const pendingUpdate = pendingSilentUpdateRef.current;
      if (pendingUpdate) {
        void pendingUpdate.close();
        pendingSilentUpdateRef.current = null;
      }
      const activeUpdate = activeUpdateDownloadRef.current;
      if (activeUpdate) {
        void activeUpdate.close();
        activeUpdateDownloadRef.current = null;
      }
    };
  }, []);

  const openQuickSettingsForPlatform = useCallback((platform: QuotaAlertPlatform) => {
    const targetPage = getQuotaAlertTargetPage(platform);
    const targetType = getQuotaAlertQuickSettingsType(platform);
    closeModal();
    setPage(targetPage);
    window.requestAnimationFrame(() => {
      window.requestAnimationFrame(() => {
        window.dispatchEvent(new CustomEvent('quick-settings:open', { detail: { type: targetType } }));
      });
    });
  }, [closeModal]);

  useEffect(() => {
    let cleanup: (() => void) | null = null;
    let disposed = false;

    const syncWindowsTitlebar = (isDark: boolean) => {
      if (!isWindowsPlatform()) {
        return;
      }
      const backgroundColor = window
        .getComputedStyle(document.documentElement)
        .getPropertyValue('--bg-primary')
        .trim();
      void invoke('sync_main_window_theme', {
        isDark,
        backgroundColor: backgroundColor || null,
      }).catch(() => {});
    };

    const applyTheme = (newTheme: string): boolean => {
      const isDark = newTheme === 'system'
        ? window.matchMedia('(prefers-color-scheme: dark)').matches
        : newTheme === 'dark';
      document.documentElement.setAttribute('data-theme', isDark ? 'dark' : 'light');
      return isDark;
    };

    const applyUiScale = async (rawScale?: number) => {
      try {
        await applyWebviewUiScale(rawScale);
      } catch (error) {
        console.error('Failed to apply UI scale:', error);
      }
    };

    const watchSystemTheme = () => {
      const mediaQuery = window.matchMedia('(prefers-color-scheme: dark)');
      const handleChange = () => {
        const isDark = applyTheme('system');
        syncWindowsTitlebar(isDark);
      };

      if (mediaQuery.addEventListener) {
        mediaQuery.addEventListener('change', handleChange);
      } else {
        mediaQuery.addListener(handleChange);
      }

      return () => {
        if (mediaQuery.removeEventListener) {
          mediaQuery.removeEventListener('change', handleChange);
        } else {
          mediaQuery.removeListener(handleChange);
        }
      };
    };

    let latestRead = 0;
    const syncVisualConfig = async (event?: Event) => {
      const request = ++latestRead;
      try {
        const config = await readMainWindowPreferences(event);
        if (disposed || request !== latestRead) {
          return;
        }
        const isDark = applyTheme(config.theme);
        try {
          document.documentElement.setAttribute(
            'data-theme-color',
            (config.theme_color || 'default').trim() || 'default',
          );
        } catch {
          /* ignore */
        }
        syncWindowsTitlebar(isDark);
        applyReducedMotion(config.reduced_motion_enabled);
        void applyUiScale(config.ui_scale);
        cleanup?.();
        cleanup = null;
        if (config.theme === 'system') {
          cleanup = watchSystemTheme();
        }
      } catch (error) {
        console.error('Failed to load theme config:', error);
      }
    };

    void syncVisualConfig();
    window.addEventListener('config-updated', syncVisualConfig);

    return () => {
      disposed = true;
      window.removeEventListener('config-updated', syncVisualConfig);
      cleanup?.();
    };
  }, []);

  useEffect(() => {
    void initializeAntigravityWakeupState().catch((error) => {
      console.error('唤醒任务状态初始化失败:', error);
    });
  }, []);

  useEffect(() => {
    const AUTO_BACKUP_STARTUP_DELAY_MS = 5 * 60 * 1000;
    const AUTO_BACKUP_POLL_INTERVAL_MS = 60 * 60 * 1000;
    let startupTimerId: number | undefined;
    let intervalId: number | undefined;
    let inFlight = false;

    const checkAutoBackup = async () => {
      if (inFlight) {
        return;
      }
      inFlight = true;
      try {
        await runAutoBackupCycle();
      } catch (error) {
        console.warn('[AutoBackup] 定期备份执行失败:', error);
      } finally {
        inFlight = false;
      }
    };

    startupTimerId = window.setTimeout(() => {
      void checkAutoBackup();
      intervalId = window.setInterval(() => {
        void checkAutoBackup();
      }, AUTO_BACKUP_POLL_INTERVAL_MS);
    }, AUTO_BACKUP_STARTUP_DELAY_MS);

    return () => {
      if (startupTimerId !== undefined) {
        window.clearTimeout(startupTimerId);
      }
      if (intervalId !== undefined) {
        window.clearInterval(intervalId);
      }
    };
  }, []);

  // 启动时把可读的旧 WebView 签到配置交给后台调度器。
  useEffect(() => {
    void getWorkbuddyAutoCheckinConfigAsync();
    void stageWorkbuddyAutoCheckinLegacyLogs().catch(() => {});
    void getMinimaxCodeAutoCheckinConfigAsync();
    void getTraeAutoCheckinConfigAsync();
  }, []);

  // Check for updates on startup
  useEffect(() => {
    if (!updateRuntimeInfoLoaded) {
      return;
    }

    const UPDATE_POLL_INTERVAL_MS = 60 * 60 * 1000;
    let intervalId: number | undefined;

    const checkUpdates = async (trigger: 'startup' | 'hourly') => {
      if (updateCheckInFlightRef.current
        || updateDownloadOwnerRef.current !== 'none'
        || pendingSilentUpdateRef.current) {
        writeUpdateLog('info', `${trigger === 'startup' ? '启动' : '每小时轮询'}更新检查跳过：已有检查、下载或待安装更新`);
        return;
      }
      updateCheckInFlightRef.current = true;
      const triggerLabel = trigger === 'startup' ? '启动' : '每小时轮询';
      const updateFlowStartedAt = performance.now();
      try {
        console.log(`[App] ${triggerLabel} update check triggered.`);
        console.log(`[StartupPerf][UpdateCheck] ${triggerLabel} update check started`);
        writeUpdateLog('info', `${triggerLabel}触发自动更新检查流程`);

        const settingsInvokeStartedAt = performance.now();
        const preferenceRevision = updatePromptPolicyRef.current.revision;
        const settings = await invoke<{
          auto_check?: boolean;
          check_interval_hours?: number;
          auto_install?: boolean;
          remind_on_update?: boolean;
          skipped_version?: string;
        }>('get_update_settings');
        const settingsInvokeElapsed = performance.now() - settingsInvokeStartedAt;
        console.log(
          `[StartupPerf][UpdateCheck] get_update_settings completed in ${settingsInvokeElapsed.toFixed(2)}ms`,
        );
        const autoInstall = settings?.auto_install ?? false;
        applyUpdateReminderPreference(settings?.remind_on_update ?? true, preferenceRevision);
        const skippedVersion = (settings?.skipped_version ?? '').trim();
        const remoteConfigState = await fetchRemoteConfigState(false);
        const updatePromptMode = remoteConfigState.updatePromptMode;
        writeUpdateLog(
          'info',
          `读取更新设置: auto_install=${autoInstall}, update_prompt_mode=${updatePromptMode}；启动始终执行更新检查`,
        );

        writeUpdateLog('info', '启动检查立即执行');

        const runtimeInfo = await loadUpdateRuntimeInfo();
        const linuxManagedUpdate = runtimeInfo?.platform === 'linux'
          && runtimeInfo.linux_managed_install_supported;
        const inAppUpdateSupported = canInstallUpdateInAppForRuntime(runtimeInfo, isLinux || isWindowsPlatform());

        if (autoInstall && inAppUpdateSupported && !linuxManagedUpdate) {
          // Silent update: check and download in background, install on restart
          console.log('[App] Auto-install enabled, attempting silent update...');
          writeUpdateLog('info', '后台自动更新已开启，尝试静默检查并下载');
          let preparedUpdateInfo: UpdateInfo | null = null;
          try {
            const silentCheckStartedAt = performance.now();
            const update = await retryWithBackoff(
              async () => runUpdaterCheck(runtimeInfo),
              {
                delaysMs: UPDATE_CHECK_RETRY_DELAYS_MS,
                shouldRetry: isRetryableUpdaterError,
                onRetry: ({ retryIndex, totalRetries, delayMs, error }) => {
                  const compactError = sanitizeUpdaterErrorMessage(error);
                  console.warn(
                    `[App] Silent update check failed, retrying (${retryIndex}/${totalRetries}) in ${delayMs}ms:`,
                    error,
                  );
                  writeUpdateLog(
                    'warn',
                    `静默更新检查失败，准备重试(${retryIndex}/${totalRetries})，delay=${delayMs}ms，error=${compactError}`,
                  );
                },
              },
            );
            console.log(
              `[StartupPerf][UpdateCheck] silent runUpdaterCheck completed in ${(performance.now() - silentCheckStartedAt).toFixed(2)}ms; hasUpdate=${Boolean(update)}`,
            );
            if (updateDownloadOwnerRef.current !== 'none' || pendingSilentUpdateRef.current) {
              await closeUpdaterHandle(update);
              return;
            }
            if (update) {
              if (skippedVersion && update.version === skippedVersion) {
                console.log('[App] Update skipped by user, ignoring:', update.version);
                writeUpdateLog('info', `检测到新版本但已跳过: version=${update.version}`);
                await closeUpdaterHandle(update);
                setUpdateAction((prev) => {
                  if (prev.state === 'available' && prev.version === update.version) {
                    return {
                      state: 'hidden',
                      version: null,
                      progress: 0,
                      requiresInstall: true,
                    };
                  }
                  return prev;
                });
              } else {
                preparedUpdateInfo = await prepareUpdateNotificationInfo(update);
                if (updateDownloadOwnerRef.current !== 'none' || pendingSilentUpdateRef.current) {
                  await closeUpdaterHandle(update);
                  return;
                }
                setUpdateNotificationInfo(preparedUpdateInfo);
                handleUpdateCheckResult({
                  source: 'auto',
                  status: 'has_update',
                  currentVersion: preparedUpdateInfo.current_version,
                  latestVersion: preparedUpdateInfo.latest_version,
                });
                console.log('[App] Update found, downloading silently with retry...');
                writeUpdateLog('info', `检测到新版本，开始静默下载: version=${update.version}`);
                const silentDownloadStartedAt = performance.now();
                const stagedVersion = await runSharedUpdateDownload(update.version, update);
                // Cancellation and superseded downloads also resolve. Prompt only for the
                // version actually staged for restart, never while it is downloading.
                if (stagedVersion === update.version) {
                  openAutomaticUpdatePrompt(update.version, updatePromptMode);
                }
                console.log(
                  `[StartupPerf][UpdateCheck] silent update download finished in ${(performance.now() - silentDownloadStartedAt).toFixed(2)}ms; version=${update.version}`,
                );
              }
            } else {
              console.log('[App] No update available.');
              writeUpdateLog('info', '更新检查完成：当前已是最新版本');
              setUpdateRetryStatus('');
              setUpdateDownloadError('');
              setUpdateErrorDetails('');
              setUpdateAction((prev) => {
                if (prev.state === 'ready') {
                  return prev;
                }
                return {
                  state: 'hidden',
                  version: null,
                  progress: 0,
                  requiresInstall: true,
                };
              });
            }
          } catch (err) {
            console.error('[App] Silent update failed:', err);
            if (updateDownloadOwnerRef.current !== 'none' || pendingSilentUpdateRef.current) return;
            writeUpdateLog(
              'error',
              `静默更新失败，保留左上角更新入口: error=${sanitizeUpdaterErrorMessage(err)}`,
            );
            if (!updatePromptPolicyRef.current.enabled) {
              setUpdateRetryStatus('');
              setUpdateDownloadError('');
              setUpdateErrorDetails('');
              setUpdateAction((prev) => {
                if (prev.state === 'downloading' || prev.state === 'available') {
                  return {
                    state: 'hidden',
                    version: null,
                    progress: 0,
                    requiresInstall: true,
                  };
                }
                return prev;
              });
            }
            if (preparedUpdateInfo && updatePromptPolicyRef.current.enabled) {
              setUpdateNotificationInfo(preparedUpdateInfo);
              setUpdateAction({
                state: 'available',
                version: preparedUpdateInfo.latest_version,
                progress: 0,
                requiresInstall: true,
              });
              writeUpdateLog('info', `静默更新失败后已在左上角显示更新入口: version=${preparedUpdateInfo.latest_version}`);
            }
          }
        } else {
          // Auto-check only opens the dialog after a real update is found.
          if (autoInstall && linuxManagedUpdate) {
            writeUpdateLog(
              'info',
              `Linux 包管理安装(${runtimeInfo?.linux_install_kind || 'unknown'})跳过静默下载，改为左上角一键安装入口`,
            );
          } else if (autoInstall && !inAppUpdateSupported) {
            writeUpdateLog(
              'info',
              `当前安装方式(${runtimeInfo?.platform || 'unknown'})跳过静默下载，仅展示手动下载入口`,
            );
          } else {
            writeUpdateLog('info', '后台自动更新关闭，先执行无弹窗检查，仅在发现新版本时显示左上角入口');
          }
          try {
            const manualCheckStartedAt = performance.now();
            const update = await retryWithBackoff(
              async () => runUpdaterCheck(runtimeInfo),
              {
                delaysMs: UPDATE_CHECK_RETRY_DELAYS_MS,
                shouldRetry: isRetryableUpdaterError,
                onRetry: ({ retryIndex, totalRetries, delayMs, error }) => {
                  const compactError = sanitizeUpdaterErrorMessage(error);
                  console.warn(
                    `[App] Background manual update check failed, retrying (${retryIndex}/${totalRetries}) in ${delayMs}ms:`,
                    error,
                  );
                  writeUpdateLog(
                    'warn',
                    `后台手动更新检查失败，准备重试(${retryIndex}/${totalRetries})，delay=${delayMs}ms，error=${compactError}`,
                  );
                },
              },
            );
            console.log(
              `[StartupPerf][UpdateCheck] manual runUpdaterCheck completed in ${(performance.now() - manualCheckStartedAt).toFixed(2)}ms; hasUpdate=${Boolean(update)}`,
            );
            if (updateDownloadOwnerRef.current !== 'none' || pendingSilentUpdateRef.current) {
              await closeUpdaterHandle(update);
              return;
            }

            if (update) {
              if (skippedVersion && update.version === skippedVersion) {
                console.log('[App] Update skipped by user, ignoring:', update.version);
                writeUpdateLog('info', `检测到新版本但已跳过: version=${update.version}`);
                await closeUpdaterHandle(update);
                setUpdateAction((prev) => {
                  if (prev.state === 'available' && prev.version === update.version) {
                    return {
                      state: 'hidden',
                      version: null,
                      progress: 0,
                      requiresInstall: true,
                    };
                  }
                  return prev;
                });
              } else {
                const info = await prepareUpdateNotificationInfo(update);
                if (updateDownloadOwnerRef.current !== 'none' || pendingSilentUpdateRef.current) {
                  await closeUpdaterHandle(update);
                  return;
                }
                setUpdateNotificationInfo(info);
                handleUpdateCheckResult({
                  source: 'auto',
                  status: 'has_update',
                  currentVersion: info.current_version,
                  latestVersion: info.latest_version,
                });
                const openedPrompt = openAutomaticUpdatePrompt(update.version, updatePromptMode);
                writeUpdateLog(
                  'info',
                  openedPrompt
                    ? `检测到新版本，已按远端策略打开更新弹框: version=${update.version}`
                    : `检测到新版本，已在左上角显示更新入口: version=${update.version}`,
                );
                await closeUpdaterHandle(update);
              }
            } else {
              writeUpdateLog('info', '更新检查完成：当前已是最新版本');
              setUpdateRetryStatus('');
              setUpdateDownloadError('');
              setUpdateErrorDetails('');
              setUpdateAction((prev) => {
                if (prev.state === 'ready') {
                  return prev;
                }
                return {
                  state: 'hidden',
                  version: null,
                  progress: 0,
                  requiresInstall: true,
                };
              });
            }
          } catch (err) {
            console.error('[App] Background update check failed:', err);
            writeUpdateLog(
              'warn',
              `后台手动更新检查失败，跳过弹窗: error=${sanitizeUpdaterErrorMessage(err)}`,
            );
          }
        }

        const updateLastCheckStartedAt = performance.now();
        await invoke('update_last_check_time');
        console.log(
          `[StartupPerf][UpdateCheck] update_last_check_time completed in ${(performance.now() - updateLastCheckStartedAt).toFixed(2)}ms`,
        );
        writeUpdateLog('info', '已更新 last_check_time，结束本次更新检查流程');
        console.log('[App] Update check cycle completed.');
        console.log(
          `[StartupPerf][UpdateCheck] ${triggerLabel} update check completed in ${(performance.now() - updateFlowStartedAt).toFixed(2)}ms`,
        );
      } catch (error) {
        console.error('Failed to check update settings:', error);
        console.error(
          `[StartupPerf][UpdateCheck] ${triggerLabel} update check failed after ${(performance.now() - updateFlowStartedAt).toFixed(2)}ms:`,
          error,
        );
        writeUpdateLog('error', `更新检查流程异常中断: error=${sanitizeUpdaterErrorMessage(error)}`);
      } finally {
        updateCheckInFlightRef.current = false;
      }
    };

    void checkUpdates('startup');
    intervalId = window.setInterval(() => {
      void checkUpdates('hourly');
    }, UPDATE_POLL_INTERVAL_MS);
    return () => {
      if (intervalId !== undefined) {
        window.clearInterval(intervalId);
      }
    };
  }, [
    applyUpdateReminderPreference,
    closeUpdaterHandle,
    fetchRemoteConfigState,
    handleUpdateCheckResult,
    isLinux,
    loadUpdateRuntimeInfo,
    openAutomaticUpdatePrompt,
    prepareUpdateNotificationInfo,
    runSharedUpdateDownload,
    runUpdaterCheck,
    updateRuntimeInfoLoaded,
    writeUpdateLog,
  ]);

  // Version jump detection (post-update changelog)
  useEffect(() => {
    const detectVersionJump = async () => {
      const versionJumpStartedAt = performance.now();
      try {
        console.log('[StartupPerf][VersionJump] detection started');
        const versionJumpInvokeStartedAt = performance.now();
        const jumpInfo = await localizedVersionJump(invoke<VersionJumpInfo | null>('check_version_jump'));
        console.log(
          `[StartupPerf][VersionJump] check_version_jump completed in ${(performance.now() - versionJumpInvokeStartedAt).toFixed(2)}ms; hasJump=${Boolean(jumpInfo)}`,
        );
        if (jumpInfo) {
          initializeLayout(jumpInfo.previous_version);
          console.log('[App] Version jump detected:', jumpInfo.previous_version, '->', jumpInfo.current_version);
          (
            window as Window & {
              __agtoolsVersionJumpModalRequestedAt?: number;
            }
          ).__agtoolsVersionJumpModalRequestedAt = performance.now();
          setVersionJumpInfo(jumpInfo);
          setShowVersionJumpNotification(true);
          requestAnimationFrame(() => {
            console.log(
              `[StartupPerf][VersionJump] first frame after opening version jump modal in ${(performance.now() - versionJumpStartedAt).toFixed(2)}ms`,
            );
          });
        }
        console.log(
          `[StartupPerf][VersionJump] detection finished in ${(performance.now() - versionJumpStartedAt).toFixed(2)}ms`,
        );
      } catch (error) {
        console.error('Failed to check version jump:', error);
        console.error(
          `[StartupPerf][VersionJump] detection failed after ${(performance.now() - versionJumpStartedAt).toFixed(2)}ms:`,
          error,
        );
      }
    };

    const timer = setTimeout(detectVersionJump, 1000);
    return () => clearTimeout(timer);
  }, [initializeLayout]);

  useEffect(() => {
    return subscribeTauriEvent<string>('settings:language_changed', (event) => {
      const nextLanguage = normalizeLanguage(String(event.payload || ''));
      if (!nextLanguage || nextLanguage === getCurrentLanguage()) {
        return;
      }
      const request = new CustomEvent('general-language-sync-requested', {
        cancelable: true,
        detail: { language: nextLanguage },
      });
      if (!window.dispatchEvent(request)) {
        return;
      }
      void changeLanguage(nextLanguage);
      window.dispatchEvent(new CustomEvent('general-language-updated', { detail: { language: nextLanguage } }));
    });
  }, []);

  useEffect(() => {
    return subscribeTauriEvent<string>('codex:desktop-login-mismatch', ({ payload }) => {
      if (useGlobalModalStore.getState().visible ||
          !isRecentCodexSwitch(useCodexAccountStore.getState().currentAccount, payload)) return;
      showModal({
        title: t('codex.switchProgress.desktopMismatch'),
        description: t('codex.switchProgress.desktopMismatchHint'),
        width: 'sm',
        actions: [{ id: 'close', label: t('common.close'), variant: 'primary' }],
      });
    });
  }, [showModal, t]);

  useEffect(() => {
    return subscribeTauriEvent<QuotaAlertPayload>('quota:alert', (event) => {
      const payload = event.payload;
      const currentAccountId = payload?.current_account_id || payload?.accountId;
      if (!payload || !currentAccountId) {
        return;
      }

      const privacyMode = isPrivacyModeEnabledByDefault();
      const platform = normalizeQuotaAlertPlatform(payload.platform);
      const platformLabel = getQuotaAlertPlatformLabel(platform, t);
      const currentEmail = payload.current_email || payload.email || '';
      const maskedCurrentEmail = maskSensitiveValue(currentEmail, privacyMode);
      const maskedRecommendedEmail = payload.recommended_email
        ? maskSensitiveValue(payload.recommended_email, privacyMode)
        : '';
      const hasRecommendation = Boolean(payload.recommended_account_id && payload.recommended_email);
      const lowModels = Array.isArray(payload.low_models) ? payload.low_models : [];
      const lowQuotaItemsText = lowModels.length > 0
        ? lowModels.join(', ')
        : payload.message
          || (platform === 'grok'
            ? t('grok.quotaAlert.unknownItem', '未知配额项')
            : t('quotaAlert.modal.unknownModel', '未知模型'));
      const thresholdText = payload.threshold_display
        || (payload.threshold != null ? `${payload.threshold}%` : '—');
      const lowestText = payload.lowest_percentage != null
        ? `${payload.lowest_percentage}%`
        : '—';

      showModal({
        title: t('quotaAlert.modal.title', '配额预警'),
        description: t(
          'quotaAlert.modal.desc',
          '当前账号配额已达到预警阈值，请尽快处理。'
        ),
        width: 'md',
        content: (
          <div className="quota-alert-modal-content">
            <div className="quota-alert-modal-row">
              <span>{t('quotaAlert.modal.platform', '平台')}</span>
              <strong>{platformLabel}</strong>
            </div>
            <div className="quota-alert-modal-row">
              <span>{t('quotaAlert.modal.account', '当前账号')}</span>
              <strong>{maskedCurrentEmail}</strong>
            </div>
            <div className="quota-alert-modal-row">
              <span>{t('quotaAlert.modal.threshold', '预警阈值')}</span>
              <strong>{thresholdText}</strong>
            </div>
            <div className="quota-alert-modal-row">
              <span>{t('quotaAlert.modal.lowest', '当前最低')}</span>
              <strong>{lowestText}</strong>
            </div>
            <div className="quota-alert-modal-row quota-alert-modal-row--stack">
              <span>
                {platform === 'grok'
                  ? t('grok.quotaAlert.items', '触发配额项')
                  : t('quotaAlert.modal.models', '触发模型')}
              </span>
              <strong>{lowQuotaItemsText}</strong>
            </div>
            <div className="quota-alert-modal-row">
              <span>{t('quotaAlert.modal.recommended', '建议切换')}</span>
              <strong>
                {maskedRecommendedEmail || t('quotaAlert.modal.noRecommendation', '暂无可切换账号')}
              </strong>
            </div>
          </div>
        ),
        actions: [
          {
            id: 'quota-alert-later',
            label: t('quotaAlert.modal.later', '稍后处理'),
            variant: 'secondary',
          },
          {
            id: 'quota-alert-open-settings',
            label: t('quotaAlert.modal.openSettings', '调整预警设置'),
            variant: 'secondary',
            autoClose: false,
            onClick: () => {
              openQuickSettingsForPlatform(platform);
            },
          },
          ...(hasRecommendation
            ? [{
                id: 'quota-alert-switch',
                label: t('quotaAlert.modal.switchNow', '快捷切号到 {{email}}', {
                  email: maskedRecommendedEmail,
                }),
                variant: 'primary' as const,
                autoClose: false,
                onClick: async () => {
                  try {
                    const targetAccountId = payload.recommended_account_id as string;
                    if (platform === 'codex') {
                      await useCodexAccountStore.getState().switchAccount(targetAccountId);
                      setPage('codex');
                    } else if (platform === 'claude') {
                      await useClaudeAccountStore.getState().switchAccount(targetAccountId);
                      setPage('claude');
                    } else if (platform === 'github_copilot') {
                      await useGitHubCopilotAccountStore.getState().switchAccount(targetAccountId);
                      setPage('github-copilot');
                    } else if (platform === 'windsurf') {
                      await useWindsurfAccountStore.getState().switchAccount(targetAccountId);
                      setPage('windsurf');
                    } else if (platform === 'kiro') {
                      await useKiroAccountStore.getState().switchAccount(targetAccountId);
                      setPage('kiro');
                    } else if (platform === 'cursor') {
                      await useCursorAccountStore.getState().switchAccount(targetAccountId);
                      setPage('cursor');
                    } else if (platform === 'grok') {
                      await useGrokAccountStore.getState().switchAccount(targetAccountId);
                      setPage('grok');
                    } else if (platform === 'codebuddy') {
                      await useCodebuddyAccountStore.getState().switchAccount(targetAccountId);
                      setPage('codebuddy');
                    } else if (platform === 'codebuddy_cn') {
                      await useCodebuddyCnAccountStore.getState().switchAccount(targetAccountId);
                      setPage('codebuddy-cn');
                    } else if (platform === 'qoder') {
                      await useQoderAccountStore.getState().switchAccount(targetAccountId);
                      setPage('qoder');
                    } else if (platform === 'qoder_cn') {
                      await useQoderCnAccountStore.getState().switchAccount(targetAccountId);
                      setPage('qoder-cn');
                    } else if (platform === 'trae') {
                      await useTraeAccountStore.getState().switchAccount(targetAccountId);
                      setPage('trae');
                    } else if (platform === 'workbuddy_ai') {
                      await useWorkbuddyAiAccountStore.getState().switchAccount(targetAccountId);
                      setPage('workbuddy_ai');
                    } else if (platform === 'workbuddy') {
                      await useWorkbuddyAccountStore.getState().switchAccount(targetAccountId);
                      setPage('workbuddy');
                    } else if (platform === 'minimaxcode') {
                      await useMinimaxCodeAccountStore.getState().switchAccount(targetAccountId);
                      setPage('minimaxcode');
                    } else if (platform === 'zed') {
                      await useZedAccountStore.getState().switchAccount(targetAccountId);
                      setPage('zed');
                    } else {
                      await useAccountStore.getState().switchAccount(targetAccountId);
                      setPage('overview');
                    }
                    closeModal();
                  } catch (error) {
                    showModal({
                      title: t('quotaAlert.modal.switchFailedTitle', '切号失败'),
                      description: t('quotaAlert.modal.switchFailedBody', '快捷切号失败：{{error}}', {
                        error: String(error),
                      }),
                      width: 'sm',
                      actions: [
                        {
                          id: 'quota-alert-switch-failed-ok',
                          label: t('common.confirm', '确定'),
                          variant: 'primary',
                        },
                      ],
                    });
                  }
                },
              }]
            : []),
        ],
      });
    });
  }, [closeModal, openQuickSettingsForPlatform, showModal, t]);

  useEffect(() => {

    const handleWakeupResult = (payload: WakeupTaskResultPayload) => {
      if (!payload || typeof payload.taskId !== 'string') return;

      window.dispatchEvent(new CustomEvent('wakeup-task-result', { detail: payload }));
    };

    return subscribeTauriEvent<WakeupTaskResultPayload>('wakeup://task-result', (event) => {
      handleWakeupResult(event.payload);
    });
  }, []);

  useEffect(() => {
    const handleUpdateRequest = (event: Event) => {
      const detail = (event as CustomEvent<{ source?: UpdateCheckSource }>).detail;
      // Automatic checks use the background flow and its local-preference gate.
      if (detail?.source !== 'manual') return;
      void runModalUpdateCheck('manual');
    };
    window.addEventListener('update-check-requested', handleUpdateRequest as EventListener);
    return () => {
      window.removeEventListener('update-check-requested', handleUpdateRequest as EventListener);
    };
  }, [runModalUpdateCheck]);

  useEffect(() => {
    return subscribeTauriEvent<LinuxUpdateProgressPayload>('update://linux-progress', (event) => {
      setUpdateAction((prev) => linuxUpdateProgress(prev, event.payload));
    }, { target: 'main' });
  }, []);

  useEffect(() => {

    const refreshTasks = [
      {
        command: 'refresh_current_quota',
        errorMessage: 'Failed to refresh Antigravity IDE quotas:',
      },
      {
        command: 'refresh_current_codex_quota',
        errorMessage: 'Failed to refresh Codex quotas:',
      },
      {
        command: 'refresh_all_claude_quotas',
        errorMessage: 'Failed to refresh Claude quotas:',
      },
      {
        command: 'refresh_all_github_copilot_tokens',
        errorMessage: 'Failed to refresh GitHub Copilot quotas:',
      },
      {
        command: 'refresh_all_windsurf_tokens',
        errorMessage: 'Failed to refresh Devin quotas:',
      },
      {
        command: 'refresh_all_kiro_tokens',
        errorMessage: 'Failed to refresh Kiro quotas:',
      },
      {
        command: 'refresh_all_cursor_tokens',
        errorMessage: 'Failed to refresh Grok Build:',
      },
      {
        command: 'refresh_all_grok_accounts',
        errorMessage: 'Failed to refresh Grok:',
      },
      {
        command: 'refresh_all_codebuddy_tokens',
        errorMessage: 'Failed to refresh CodeBuddy:',
      },
      {
        command: 'refresh_all_codebuddy_cn_tokens',
        errorMessage: 'Failed to refresh WorkBuddy Code CN:',
      },
      {
        command: 'refresh_all_qoder_tokens',
        errorMessage: 'Failed to refresh Qoder:',
      },
      {
        command: 'refresh_all_qoder_cn_tokens',
        errorMessage: 'Failed to refresh Qoder CN:',
      },
      {
        command: 'refresh_all_zcode_accounts',
        errorMessage: 'Failed to refresh ZCode:',
      },
      {
        command: 'refresh_all_t3code_accounts',
        errorMessage: 'Failed to refresh T3 Code:',
      },
      {
        command: 'refresh_all_trae_tokens',
        errorMessage: 'Failed to refresh Trae:',
      },
      {
        command: 'refresh_all_workbuddy_tokens',
        errorMessage: 'Failed to refresh WorkBuddy:',
      },
      {
        command: 'refresh_all_workbuddy_ai_tokens',
        errorMessage: 'Failed to refresh WorkBuddy AI:',
      },
      {
        command: 'refresh_all_minimax_code_tokens',
        errorMessage: 'Failed to refresh MiniMax Code:',
      },
      ...(isPlatformAvailable('gemini_desktop')
        ? [{
            command: 'refresh_all_gemini_desktop_accounts',
            errorMessage: 'Failed to refresh Gemini Desktop:',
          }]
        : []),
      {
        command: 'refresh_all_zed_tokens',
        errorMessage: 'Failed to refresh Zed:',
      },
    ] as const;

    return subscribeTauriEvent('tray:refresh_quota', async () => {
      if (trayRefreshInFlightRef.current) {
        return;
      }
      trayRefreshInFlightRef.current = true;

      try {
        await Promise.all(
          refreshTasks.map(({ command, errorMessage }) =>
            invoke(command, command === 'refresh_current_quota'
              ? { runtimeTarget: getAntigravityRuntimeTarget() }
              : undefined).catch((error) => {
              console.error(errorMessage, error);
            }),
          ),
        );
      } finally {
        trayRefreshInFlightRef.current = false;
      }
    });
  }, []);

  useEffect(() => {
    const handlePayload = (payload: unknown) => {
      if (!payload || typeof payload !== 'object') return;
      const detail = payload as AppPathMissingDetail;
      if (detail.app === 'codex') {
        const retry = detail.retry;
        if (!retry || retry.kind === 'instance' || retry.kind === 'default'
          || retry.kind === 'switchAccount' || retry.kind === 'codexCommand') {
          recoverLegacyCodexPath(retry);
        }
        return;
      }
      if (!isLaunchPathApp(detail.app) && !isCliPathApp(detail.app)) return;
      const queue = appPathRequests.current;
      if (!detail.resume && queue.some((current) => current.app === detail.app
        && JSON.stringify(current.retry) === JSON.stringify(detail.retry))) return;
      queue.push(detail);
      if (queue.length === 1) setAppPathMissing(detail);
    };

    const unlisten = subscribeTauriEvent('app:path_missing', (event) => {
      handlePayload(event.payload);
    });

    const handleWindowEvent = (event: Event) => {
      const custom = event as CustomEvent<AppPathMissingDetail>;
      if (isCliPathApp(custom.detail?.app) && custom.detail.resume) custom.preventDefault();
      handlePayload(custom.detail);
    };
    window.addEventListener('app-path-missing', handleWindowEvent as EventListener);

    return () => {
      unlisten();
      window.removeEventListener('app-path-missing', handleWindowEvent as EventListener);
    };
  }, []);

  useEffect(() => {
    let active = true;
    if (!appPathMissing) {
      setAppPathDraft('');
      setAppLaunchCandidates([]);
      setAppPathDetecting(false);
      setAppPathActionError('');
      setAppPathScanError('');
      return () => {
        active = false;
      };
    }
    setAppPathDraft('');
    setAppPathActionError('');
    setAppPathScanError('');
    setAppLaunchCandidates([]);
    (async () => {
      try {
        const app = appPathMissing.app;
        const currentPath = isCliPathApp(app)
          ? await readCliLaunchPath(app)
          : await invoke<GeneralConfig>('get_general_config').then((config) =>
            isTraePlatformApp(app) ? getTraeAppPath(config, app) : config[app === 'antigravity'
              ? antigravityRecoveryApp === 'antigravity_legacy' ? 'antigravity_legacy_app_path' : 'antigravity_app_path'
              : app === 'minimaxcode' ? 'minimax_code_app_path' : `${app}_app_path` as const]);
        if (active) {
          const normalizedPath = currentPath || '';
          const shouldClearClaudeDefaultTarget =
            appPathMissing.app === 'claude' &&
            appPathMissing.retry?.kind === 'instance' &&
            isClaudeWindowsAppLaunchTarget(normalizedPath);
          setAppPathDraft(shouldClearClaudeDefaultTarget ? '' : normalizedPath);
        }
      } catch (error) {
        console.error('Failed to load app path config:', error);
      }
    })();
    return () => {
      active = false;
    };
  }, [appPathMissing, antigravityRecoveryApp]);

  const handlePickMissingAppPath = async () => {
    if (appPathSetting) return;
    try {
      const selected = await open({
        multiple: false,
        directory: false,
      });
      const path = Array.isArray(selected) ? selected[0] : selected;
      if (path) {
        setAppPathActionError('');
        setAppPathScanError('');
        setAppPathDraft(path);
        setAppLaunchCandidates([]);
      }
    } catch (error) {
      console.error('选择应用路径失败:', error);
    }
  };

  const closeMissingAppPath = () => {
    appPathMissing?.cancel?.();
    advanceAppPathRequest();
  };

  const handleSaveMissingAppPath = async () => {
    if (!appPathMissing || appPathSetting || appPathDetecting) return;
    const path = appPathDraft.trim();
    if (!path && appPathMissing.retry?.kind !== 'configure') return;
    setAppPathScanError('');
    if (
      appPathMissing.app === 'claude' &&
      appPathMissing.retry?.kind === 'instance' &&
      isClaudeWindowsAppLaunchTarget(path)
    ) {
      setAppPathActionError(
        t(
          'appPath.missing.claudeMultiInstanceRequiresExe',
          'Claude 应用多开需要真实 Claude.exe 路径；Microsoft Store 启动目标仅适用于默认桌面端。',
        ),
      );
      return;
    }
    setAppPathSetting(true);
    setAppPathActionError('');
    setAppPathScanError('');
    try {
      const app = appPathMissing.app;
      const retry = appPathMissing.retry;
      const notifySavedPath = async () => {
        if (!appPathMissing.acpRuntime) {
          window.dispatchEvent(new Event('config-updated'));
          return;
        }
        const ready = await checkAcpRuntime(appPathMissing.acpRuntime, true)
          .catch(() => { throw new Error(t('appPath.missing.checkFailed')); });
        if (!ready) throw new Error(t(`acpRuntime.${appPathMissing.acpRuntime}`));
        window.dispatchEvent(new CustomEvent('config-updated', { detail: { launchPathTarget: app } }));
      };
      const antigravityInstanceStartCommand =
        antigravityRecoveryTarget === 'antigravity'
          ? 'antigravity_legacy_start_instance'
          : 'start_instance';
      if (isCliPathApp(app)) {
        await saveCliLaunchPath(app, path);
        await appPathMissing.resume?.();
        await notifySavedPath();
        advanceAppPathRequest();
        return;
      }
      await invoke('set_app_path', { app: app === 'antigravity' ? antigravityRecoveryApp : app, path, validate: true });
      await notifySavedPath();
      if (retry?.kind === 'configure') {
        advanceAppPathRequest();
        return;
      }
      if (retry?.kind === 'switchAccount' && retry.accountId) {
        const store = app === 'workbuddy' ? useWorkbuddyAccountStore
          : app === 'workbuddy_ai' ? useWorkbuddyAiAccountStore
          : app === 'minimaxcode' ? useMinimaxCodeAccountStore
          : app === 'zcode' ? useZcodeAccountStore
          : app === 't3code' ? useT3codeAccountStore
          : app === 'qoder' ? useQoderAccountStore
          : app === 'claude' ? useClaudeAccountStore
          : app === 'zed' ? useZedAccountStore : undefined;
        if (store) {
          await store.getState().switchAccount(retry.accountId);
        } else if (app === 'antigravity') {
          await invoke('switch_account', {
            accountId: retry.accountId,
            runtimeTarget: retry.runtimeTarget,
            launch: retry.launch,
          });
          await Promise.allSettled([
            useAccountStore.getState().fetchAccounts(),
            useAccountStore.getState().fetchCurrentAccount(antigravityRecoveryTarget),
          ]);
        }
      } else {
        const instanceId = retry?.kind === 'instance' || retry?.kind === 'launchOnly'
          ? retry.instanceId ?? '__default__' : '__default__';
        const command = LAUNCH_ONLY_COMMANDS[app];
        const instanceCommand = INSTANCE_START_COMMANDS[app];
        if (command && (retry?.kind === 'launchOnly' || !instanceCommand)) {
          await invoke(command);
        } else if (isTraePlatformApp(app)) {
          await invoke(retry?.kind === 'launchOnly' ? 'trae_launch_current' : 'trae_start_instance', {
            platformId: app, instanceId,
          });
        } else if (instanceCommand) {
          await invoke(instanceCommand, { instanceId });
        } else if (app === 'antigravity') {
          if (retry?.kind === 'launchOnly') {
            await invoke('antigravity_launch_current', { runtimeTarget: antigravityRecoveryTarget });
          } else {
            await invoke(antigravityInstanceStartCommand, { instanceId });
          }
        }
      }
      advanceAppPathRequest();
      setAppPathSetting(false);
    } catch (error) {
      if (isCodexInstanceAccountConflict(error)) {
        advanceAppPathRequest();
        setAppPathSetting(false);
        return;
      }
      console.error('设置应用路径失败:', error);
      setAppPathActionError((readMissingLaunchPathApp(error) || /^CLI_PATH_NOT_FOUND:/.test(String(error).replace(/^Error: /, '')))
        ? t('appPath.missing.invalidPath', { app: appPathMissingAppName })
        : appPathMissing.app === 'qoder' || appPathMissing.app === 'qoder_cn'
          ? formatQoderError(error, appPathMissing.app === 'qoder_cn' ? 'cn' : 'global')
          : String(error));
      setAppPathSetting(false);
    } finally {
      setAppPathSetting(false);
    }
  };

  const handleResetMissingAppPath = async () => {
    if (!appPathMissing || appPathSetting || appPathDetecting) return;
    const scanApp = appPathMissing.app === 'antigravity' ? antigravityRecoveryApp : appPathMissing.app;

    if (isWindowsPlatform() && !isCliPathApp(scanApp)) {
      setAppPathDetecting(true);
      setAppPathActionError('');
      setAppPathScanError('');
      try {
        const candidates = await invoke<AppLaunchCandidate[]>('scan_app_launch_targets', {
          app: scanApp,
        });
        setAppLaunchCandidates(candidates);
        if (appPathMissing.app === 'claude' && appPathMissing.retry?.kind === 'instance') {
          const hasMultiInstanceCandidate = candidates.some(
            (candidate) => candidate.supports_multi_instance,
          );
          if (!hasMultiInstanceCandidate && candidates.length > 0) {
            setAppPathScanError(
              t(
                'appPath.missing.claudeMultiInstanceRequiresExe',
                'Claude 应用多开需要真实 Claude.exe 路径；Microsoft Store 启动目标仅适用于默认桌面端。',
              ),
            );
          }
        }
        if (candidates.length === 0) {
          const detected = await invoke<string | null>('detect_app_path', { app: scanApp, force: true });
          if (detected) {
            setAppPathDraft(detected.trim());
            return;
          }
          setAppPathScanError(
            t('appPath.missing.scanEmptyGeneric', { app: appPathMissingAppName }),
          );
        }
      } catch (error) {
        console.error('Scanning client launch targets failed:', error);
        setAppPathScanError(String(error));
      } finally {
        setAppPathDetecting(false);
      }
      return;
    }
    setAppPathDetecting(true);
    try {
      const detected = isCliPathApp(scanApp) ? await readCliLaunchPath(scanApp, true)
        : await invoke<string | null>('detect_app_path', { app: scanApp, force: true });
      setAppPathActionError('');
      setAppPathScanError('');
      if (detected) setAppPathDraft(detected.trim());
      else setAppPathScanError(t('appPath.missing.scanEmptyGeneric', { app: appPathMissingAppName }));
    } catch (error) {
      console.error('自动探测应用路径失败:', error);
    } finally {
      setAppPathDetecting(false);
    }
  };

  const handleSelectAppLaunchCandidate = (candidate: AppLaunchCandidate) => {
    if (
      appPathMissing?.app === 'claude' &&
      appPathMissing.retry?.kind === 'instance' &&
      !candidate.supports_multi_instance
    ) {
      return;
    }
    setAppPathActionError('');
    setAppPathScanError('');
    setAppPathDraft(candidate.target);
  };

  // 监听窗口关闭请求事件
  useEffect(() => {
    return subscribeTauriEvent<boolean>('window:close_requested', ({ payload }) => {
      setCloseDialogTrayVisible(payload);
    });
  }, []);

  useEffect(() => subscribeTauriEvent<string>('accounts:refresh', ({ payload }) => {
    if (isAntigravityDeletionRefresh(payload)) {
      void refreshAfterAntigravityDeletion().then(() =>
        emitAccountsChanged({ platformId: 'antigravity', reason: 'delete' }),
      );
    }
  }), []);

  useEffect(() => subscribeTauriEvent('cursor:index-recovered', () => {
    void useCursorAccountStore.getState().fetchAccounts();
  }), []);
  useEffect(() => subscribeTauriEvent<AccountSyncEventPayload>(ACCOUNTS_CHANGED_EVENT, ({ payload }) => {
    if (payload?.platformId === 'gemini_desktop' && isPageAvailable('gemini-desktop') && payload.sourceWindowLabel !== getCurrentWindow().label) {
      void useGeminiAccountStore.getState().fetchAccounts(true);
    }
    if (payload?.platformId === 'antigravity' && payload.reason === 'wakeup-quota-refresh') {
      void useAccountStore.getState().fetchAccounts({ background: true });
    }
    if (payload?.platformId === 'codex' &&
        (payload.reason === 'model-catalog-refresh' || payload.reason === 'account-pins' || payload.reason === 'account-alias')) {
      void useCodexAccountStore.getState().fetchAccounts();
    }
  }), []);

  useEffect(() => subscribeTauriEvent<AccountSyncEventPayload>(CURRENT_ACCOUNT_CHANGED_EVENT, ({ payload }) => {
    if (payload?.platformId === 'gemini_desktop' && isPageAvailable('gemini-desktop') && payload.sourceWindowLabel !== getCurrentWindow().label) {
      void useGeminiAccountStore.getState().fetchCurrentAccountId();
    }
  }), []);

  useEffect(() => {
    return subscribeTauriEvent('external:provider-import', (event) => {
      console.info('[ExternalImport][App] 收到 Tauri 事件 external:provider-import');
      void handleExternalProviderImportRawPayload(event.payload);
    });
  }, [handleExternalProviderImportRawPayload]);

  useEffect(() => {
    let canceled = false;
    void invoke<unknown>('external_import_take_pending')
      .then((payload) => {
        if (canceled) return;
        if (!payload) {
          console.info('[ExternalImport][App] 启动时无待处理导入 payload');
          return;
        }
        console.info('[ExternalImport][App] 启动时读取到待处理导入 payload');
        void handleExternalProviderImportRawPayload(payload);
      })
      .catch((error) => {
        console.warn('[ExternalImport] 读取待处理导入请求失败:', error);
      });
    return () => {
      canceled = true;
    };
  }, [handleExternalProviderImportRawPayload]);

  // 窗口拖拽处理
  const handleDragStart = (event: ReactMouseEvent<HTMLDivElement>) => {
    if (event.button !== 0) {
      return;
    }
    void getCurrentWindow().startDragging().catch((error) => {
      console.warn('[Window] startDragging failed:', error);
    });
  };

  useEffect(() => {
    const handleRequestNavigate = (e: Event) => {
      const custom = e as CustomEvent<Page>;
      if (custom.detail) {
        setPage(custom.detail);
      }
    };
    window.addEventListener('app-request-navigate', handleRequestNavigate as EventListener);
    return () => {
      window.removeEventListener('app-request-navigate', handleRequestNavigate as EventListener);
    };
  }, []);

  useEffect(() => {
    const handleOpenPlatformLayout = (e: Event) => {
      const custom = e as CustomEvent<{ groupId?: string | null }>;
      const groupId =
        custom.detail && typeof custom.detail.groupId === 'string' && custom.detail.groupId.trim()
          ? custom.detail.groupId.trim()
          : null;
      setPlatformLayoutRequestedGroupId(groupId);
      setShowPlatformLayoutModal(true);
    };

    window.addEventListener('app-open-platform-layout', handleOpenPlatformLayout as EventListener);
    return () => {
      window.removeEventListener('app-open-platform-layout', handleOpenPlatformLayout as EventListener);
    };
  }, []);
  const suspenseFallback = (
    <div className="loading-state">
      {t('common.loading', '加载中...')}
    </div>
  );

  const appPathMissingAppName = appPathMissing
    ? appPathMissing.app === 'antigravity' && antigravityRecoveryApp === 'antigravity'
      ? 'Antigravity IDE'
      : isCliPathApp(appPathMissing.app) ? CLI_PATH_LABELS[appPathMissing.app] : APP_PATH_LABELS[appPathMissing.app]
    : '';
  const appPathMissingPathLabel = t('appPath.missing.pathLabel', { app: appPathMissingAppName });
  const appPathMissingBusy = appPathSetting || appPathDetecting;
  const claudeWindowsTarget = isWindowsPlatform() && appPathMissing?.app === 'claude';
  const claudeMultiInstanceNeedsExe = claudeWindowsTarget && appPathMissing?.retry?.kind === 'instance';
  const shouldRenderUpdateNotification = showUpdateNotification
    || (updateRemindersEnabled && updateAction.state !== 'hidden');
  const activeEnvironmentId = useRemoteEnvironmentStore((state) => state.activeEnvironmentId);
  const fetchRemoteEnvironments = useRemoteEnvironmentStore((state) => state.fetchEnvironments);

  useEffect(() => {
    void fetchRemoteEnvironments();
  }, [fetchRemoteEnvironments]);

  useEffect(() => {
    if (
      activeEnvironmentId !== LOCAL_ENVIRONMENT_ID &&
      !isPageSupportedInRemoteEnvironment(page)
    ) {
      setPage('codex');
    }
  }, [activeEnvironmentId, page, setPage]);

  return (
    <div
      dir={i18n.dir()}
      className={`app-container${isWindowsPlatform() ? ' app-container-windows' : ''}${isLinux ? ' app-container-linux' : ''} ${shell}`}
    >
      <AppBackground />
      <ClientInitializationStatus />
      {/* 更新通知：活跃状态时保持挂载，关闭后继续保留当前更新状态 */}
      {shouldRenderUpdateNotification && (
        <div style={showUpdateNotification ? undefined : { display: 'none' }}>
        <Suspense fallback={null}>
          <UpdateNotification
            key={updateNotificationKey}
            updateInfo={updateNotificationInfo}
            visible={showUpdateNotification}
            checking={updateNotificationChecking}
            onRestartUpdate={handleApplyPendingUpdate}
            actionState={updateAction.state}
            actionVersion={updateAction.version}
            actionProgress={updateAction.progress}
            requiresInstall={updateAction.requiresInstall}
            manualDownloadOnly={!canInstallUpdateInApp}
            debPackagePath={updateAction.debPackagePath}
            actionRetryStatus={updateRetryStatus}
            actionError={installPathUnavailable ? t('update_notification.installPathUnavailable') : updateDownloadError}
            actionErrorDetails={updateErrorDetails}
            skipError={updateSkipError}
            onPrimaryAction={handleUpdatePrimaryAction}
            onCancelUpdate={isLinuxManagedUpdate ? undefined : cancelUpdateDownload}
            onSkipUpdate={handleSkipUpdateVersion}
            onClose={closeUpdateNotification}
          />
        </Suspense>
        </div>
      )}
      {showLayoutChoice && !showUpdateNotification && <InterfaceLayoutDialog />}
      {/* 版本跳跃通知（更新后首次启动） */}
      {versionJumpInfo && !showLayoutChoice && (
        <Suspense fallback={null}>
          {showVersionJumpNotification && (
            <VersionJumpNotification
              info={versionJumpInfo}
              onClose={() => {
                setShowVersionJumpNotification(false);
                setVersionJumpInfo(null);
              }}
            />
          )}
        </Suspense>
      )}
      <GlobalModal />
      <CodexSwitchProgressModal />
      <CodexCliDaemonNotice />
      <CodexWakeupConfirmation />
      <WakeupFailureAlert />
      <CodexInstanceLaunchProgressModal />
      <CodexPelicanHost />
      <WindowsOperationDialog />
      <AntigravityRecoveryDialog />

      {/* 关闭确认对话框 */}
      {closeDialogTrayVisible !== null && (
        <Suspense fallback={null}>
          <CloseConfirmDialog trayVisible={closeDialogTrayVisible} onClose={() => setCloseDialogTrayVisible(null)} />
        </Suspense>
      )}

      {hasBreakoutSession && (
        <Suspense fallback={null}>
          <BreakoutModal
            open={showBreakout}
            onMinimize={handleBreakoutMinimize}
            onTerminate={handleBreakoutTerminate}
          />
        </Suspense>
      )}

      {appPathMissing && (
        <div className="modal-overlay" style={{ zIndex: 10100 }}>
          <DialogFrame className="modal app-path-missing-modal"
            title={appPathMissing.retry?.kind === 'configure' ? appPathMissingPathLabel : t('appPath.missing.title')}
            onClose={closeMissingAppPath} closeDisabled={appPathMissingBusy}>

            <div className="modal-body qs-body">
              <div className="qs-section">
                {appPathMissing.acpRuntime && <AcpRuntimeHelp
                  key={appPathMissing.acpRuntime} platform={appPathMissing.acpRuntime}
                  reported inPathDialog onReady={() => {
                    if (!appPathSetting && appPathRequests.current[0] === appPathMissing) advanceAppPathRequest();
                  }} />}
                <p className="app-path-missing-desc">
                  {appPathMissing.invalidWorkbuddyPath
                    ? t('workbuddy.errors.nodeAppPath', { path: appPathMissing.invalidWorkbuddyPath })
                    : appPathMissing.retry?.kind === 'configure' ? t('appPath.missing.configureHint')
                    : isCliPathApp(appPathMissing.app) ? t('appPath.missing.cliHint', { app: appPathMissingAppName })
                    : t('appPath.missing.desc', { app: appPathMissingAppName })}
                </p>
                {appPathMissing.retry?.kind === 'launchOnly' && (
                  <p className="app-path-missing-hint">{t('appPath.missing.accountAlreadySwitched')}</p>
                )}
                {claudeMultiInstanceNeedsExe ? (
                  <p className="app-path-missing-hint">
                    {t(
                      'appPath.missing.claudeMultiInstanceRequiresExe',
                      'Claude 应用多开需要真实 Claude.exe 路径；Microsoft Store 启动目标仅适用于默认桌面端。',
                    )}
                  </p>
                ) : null}
              </div>

              <div className="qs-section">
                <div className="qs-section-header">
                  <FolderOpen size={15} />
                  <span>{appPathMissingPathLabel}</span>
                </div>
                <div className="qs-path-control">
                  <input
                    type="text"
                    className="qs-path-input"
                    aria-label={appPathMissingPathLabel}
                    autoFocus
                    value={appPathDraft}
                    placeholder={
                      claudeWindowsTarget
                        ? t(
                            'appPath.missing.claudeTargetPlaceholder',
                            'Claude.exe 路径或 shell:AppsFolder\\...',
                          )
                        : t('settings.general.codexAppPathPlaceholder', '默认路径')
                    }
                    onChange={(e) => {
                      setAppPathActionError('');
                      setAppPathScanError('');
                      setAppLaunchCandidates([]);
                      setAppPathDraft(e.target.value);
                    }}
                    disabled={appPathMissingBusy}
                  />
                  <div className="qs-path-actions">
                    <button
                      className="qs-btn"
                      onClick={handlePickMissingAppPath}
                      disabled={appPathMissingBusy}
                    >
                      {t('settings.general.codexPathSelect', '选择')}
                    </button>
                    <button
                      className="qs-btn"
                      onClick={handleResetMissingAppPath}
                      disabled={appPathMissingBusy}
                      title={
                        appPathDetecting
                          ? t('common.loading', '加载中...')
                          : isWindowsPlatform()
                            ? t('appPath.missing.scanApps', '检测运行中应用')
                            : (
                            appPathMissing.app === 'vscode'
                              ? t('settings.general.vscodePathReset', '重置默认')
                              : appPathMissing.app === 'windsurf'
                                ? t('settings.general.windsurfPathReset', '重置默认')
                                : appPathMissing.app === 'kiro'
                                  ? t('settings.general.kiroPathReset', '重置默认')
                                  : appPathMissing.app === 'cursor'
                                  ? t('settings.general.cursorPathReset', '重置默认')
                                    : appPathMissing.app === 'codebuddy'
                                      ? t('settings.general.codebuddyPathReset', '重置默认')
                                    : appPathMissing.app === 'codebuddy_cn'
                                      ? t('settings.general.codebuddyPathReset', '重置默认')
                                    : appPathMissing.app === 'qoder'
                                      ? t('settings.general.qoderPathReset', '重置默认')
                                    : appPathMissing.app === 'qoder_cn'
                                      ? t('settings.general.qoderCnPathReset', '重置默认')
                                    : isTraePlatformApp(appPathMissing.app)
                                      ? t('settings.general.traePathReset', '重置默认')
                                    : t('settings.general.codexPathReset', '重置默认')
                          )
                      }
                    >
                      {isWindowsPlatform() ? (
                        appPathDetecting
                          ? t('common.loading', '加载中...')
                          : t('appPath.missing.scanApps', '检测运行中应用')
                      ) : (
                        <RefreshCw size={12} className={appPathDetecting ? 'spin' : undefined} />
                      )}
                    </button>
                  </div>
                </div>
                {isWindowsPlatform() ? (
                  <>
                    {appLaunchCandidates.length > 0 ? (
                      <div className="app-path-candidate-list">
                        {appLaunchCandidates.map((candidate) => (
                          <button
                            key={`${candidate.target_type}:${candidate.target}`}
                            type="button"
                            className={`app-path-candidate-item${
                              appPathDraft.trim() === candidate.target ? ' selected' : ''
                            }`}
                            onClick={() => handleSelectAppLaunchCandidate(candidate)}
                            disabled={
                              appPathMissingBusy ||
                              (claudeMultiInstanceNeedsExe && !candidate.supports_multi_instance)
                            }
                          >
                            <div className="app-path-candidate-main">
                              <span>{candidate.label || appPathMissingAppName}</span>
                              <span className="app-path-candidate-badge">
                                {candidate.target_type === 'windows_app'
                                  ? t('appPath.missing.windowsApp', 'Microsoft Store')
                                  : 'EXE'}
                              </span>
                            </div>
                            <div className="app-path-candidate-target">{candidate.target}</div>
                            {!candidate.supports_multi_instance ? (
                              <div className="app-path-candidate-note">
                                {t(
                                  'appPath.missing.defaultOnly',
                                  '仅适用于默认桌面端；应用多开请选择真实 Claude.exe',
                                )}
                              </div>
                            ) : null}
                          </button>
                        ))}
                      </div>
                    ) : null}
                  </>
                ) : null}
                {appPathScanError || appPathActionError ? (
                  <p className="app-path-missing-error">
                    {appPathScanError || appPathActionError}
                  </p>
                ) : null}
              </div>
            </div>

            <div className="modal-footer">
              <button
                className="btn btn-secondary"
                onClick={closeMissingAppPath}
                disabled={appPathMissingBusy}
              >
                {t('common.cancel', '取消')}
              </button>
              <button
                className="btn btn-primary"
                onClick={handleSaveMissingAppPath}
                disabled={appPathMissingBusy || (!appPathDraft.trim() && appPathMissing.retry?.kind !== 'configure')}
              >
                {t(appPathMissing.retry?.kind === 'configure' ? 'common.save' : 'appPath.missing.saveAndRetry')}
              </button>
            </div>
          </DialogFrame>
        </div>
      )}
      
      {isLinux ? (
        <LinuxWindowTitlebar />
      ) : isWindowsPlatform() ? (
        <WindowsWindowTitlebar />
      ) : (
        <div className="drag-region" data-tauri-drag-region onMouseDown={handleDragStart} />
      )}

      <WorkspaceNav
        pauseWelcome={showUpdateNotification || showVersionJumpNotification}
        classicNav={classic ? <ClassicSideNav
          page={page} setPage={setPage} onOpenPlatformLayout={openPlatformLayoutModal}
          classicCollapsed={sidebar.collapsed} onToggleClassicCollapsed={sidebar.toggle}
          isClassicLayout={sidebar.expandedLayout}
          easterEggClickCount={easterEggClickCount} onEasterEggTriggerClick={handleBreakoutEntryTriggerClick}
          hasBreakoutSession={hasBreakoutSession} sponsorEntryVisible={sponsorEntryVisible}
          updateActionState={updateAction.state} updateProgress={updateAction.progress}
          onUpdateActionClick={handleQuickUpdateActionClick} updateRemindersEnabled={updateRemindersEnabled}
          onOpenLogViewer={() => setLogViewerMode('expanded')}
        /> : null}
        narrowWindow={narrowWindow}
        page={page}
        setPage={setPage}
        onOpenPlatformLayout={openPlatformLayoutModal}
        easterEggClickCount={easterEggClickCount}
        onEasterEggTriggerClick={handleBreakoutEntryTriggerClick}
        hasBreakoutSession={hasBreakoutSession}
        updateAction={updateAction}
        onUpdateActionClick={handleQuickUpdateActionClick}
        updateRemindersEnabled={updateRemindersEnabled}
        onOpenLogViewer={() => setLogViewerMode('expanded')}
      />

      <AnnouncementHost onNavigate={setPage} />

      <Suspense fallback={null}>
        <PlatformLayoutModal
          open={showPlatformLayoutModal}
          requestedEditGroupId={platformLayoutRequestedGroupId}
          onClose={() => {
            setShowPlatformLayoutModal(false);
            setPlatformLayoutRequestedGroupId(null);
          }}
        />
        <LogViewerModal mode={logViewerMode} onModeChange={setLogViewerMode} />
      </Suspense>
      <RemoteEnvironmentManageModal />

      <div
        className="main-wrapper"
      >
        <WorkspacePreferenceNotice />
        {topRightAdVisible && visibleTopCenterPromoAds.length > 0 ? (
          <TopCenterPromoBanner ads={visibleTopCenterPromoAds} />
        ) : null}
        <RemoteEnvironmentBanner
          page={page}
          onImportedAccount={(agent) => {
            if (agent === 'codex') {
              void useCodexAccountStore.getState().fetchAccounts();
            } else if (agent === 'claude') {
              void useClaudeAccountStore.getState().fetchAccounts();
            } else if (agent === 'antigravity') {
              void useAccountStore.getState().fetchAccounts();
            }
          }}
        />
        {/* overview 现在是合并后的账号总览页面 */}
        <Suspense fallback={suspenseFallback}>
          <VisibleBootPage when={page === 'dashboard'}>
            {workspaceView === 'tools' ? (
              <WorkspaceTools onNavigate={setPage} onOpenPlatformLayout={openPlatformLayoutModal}
                onOpenLogViewer={() => setLogViewerMode('expanded')} />
            ) : (
              <DashboardPage onOpenT3={openCliInT3} onNavigate={setPage} onOpenPlatformLayout={openPlatformLayoutModal}
                onEasterEggTriggerClick={handleBreakoutEntryTriggerClick} />
            )}
          </VisibleBootPage>
          <VisibleBootPage when={page === 'api-relay'}>
            <ApiKeyFunPage />
          </VisibleBootPage>
          <VisibleBootPage when={page === 'overview'}>
            <AccountsPage onNavigate={setPage} />
          </VisibleBootPage>
          <VisibleBootPage when={page === 'gemini-desktop'}>
            <GeminiDesktopPage />
          </VisibleBootPage>
          <VisibleBootPage when={page === 'antigravity-usage'}>
            <AntigravityTokenUsagePage onNavigate={setPage} />
          </VisibleBootPage>
          <VisibleBootPage when={page === 'antigravity-forecast'}>
            <AntigravityQuotaForecastPage onNavigate={setPage} />
          </VisibleBootPage>
          {/* Keep each controller's drafts only after that page has actually been requested. */}
          {mountCodexAccounts && (
            <Suspense fallback={page === 'codex' ? suspenseFallback : null}>
              <div
                className="app-page-keep-alive"
                hidden={page !== 'codex'}
                aria-hidden={page !== 'codex'}
              >
                <CodexAccountsPage active={page === 'codex'} />
                {page === 'codex' ? <BootReadyMarker /> : null}
              </div>
            </Suspense>
          )}
          {mountCodexService && (
            <Suspense fallback={page === 'codex-api-service' ? suspenseFallback : null}>
              <div
                className="app-page-keep-alive"
                hidden={page !== 'codex-api-service'}
                aria-hidden={page !== 'codex-api-service'}
              >
                <CodexApiServicePage active={page === 'codex-api-service'} />
                {page === 'codex-api-service' ? <BootReadyMarker /> : null}
              </div>
            </Suspense>
          )}
          <VisibleBootPage when={page === 'claude'}>
            <ClaudeAccountsPage subPlatform="desktop" />
          </VisibleBootPage>
          <VisibleBootPage when={page === 'claude-cli'}>
            <ClaudeAccountsPage subPlatform="cli" />
          </VisibleBootPage>
          <VisibleBootPage when={page === 'github-copilot'}>
            <GitHubCopilotAccountsPage />
          </VisibleBootPage>
          <VisibleBootPage when={page === 'windsurf'}>
            <WindsurfAccountsPage />
          </VisibleBootPage>
          <VisibleBootPage when={page === 'kiro'}>
            <KiroAccountsPage />
          </VisibleBootPage>
          <VisibleBootPage when={page === 'cursor'}>
            <CursorAccountsPage />
          </VisibleBootPage>
          <VisibleBootPage when={page === 'grok'}>
            <GrokAccountsPage />
          </VisibleBootPage>
          <VisibleBootPage when={page === 'codebuddy'}>
            <CodebuddyAccountsPage />
          </VisibleBootPage>
          <VisibleBootPage when={page === 'codebuddy-cn'}>
            <CodebuddyCnAccountsPage />
          </VisibleBootPage>
          <VisibleBootPage when={page === 'codebuddy-cli'}>
            <CodebuddyCliAccountsPage onOpenT3={openCliInT3} />
          </VisibleBootPage>
          <VisibleBootPage when={page === 'qoder'}>
            <QoderAccountsPage />
          </VisibleBootPage>
          <VisibleBootPage when={page === 'qoder-cn'}>
            <QoderCnAccountsPage />
          </VisibleBootPage>
          <VisibleBootPage when={page === 'zcode'}>
            <ZcodeAccountsPage />
          </VisibleBootPage>
          <VisibleBootPage when={page === 't3code'}>
            <T3codeAccountsPage onNavigate={setPage} cliAccount={cliForT3} onCliHandled={() => setCliForT3(undefined)} />
          </VisibleBootPage>
          <VisibleBootPage when={page === 'orca'}>
            <OrcaAccountsPage onNavigate={setPage} />
          </VisibleBootPage>
          <VisibleBootPage when={page === 'trae'}>
            <TraeAccountsPage platformId="trae" />
          </VisibleBootPage>
          <VisibleBootPage when={page === 'trae-solo'}>
            <TraeAccountsPage platformId="trae_solo" />
          </VisibleBootPage>
          <VisibleBootPage when={page === 'trae-cn'}>
            <TraeAccountsPage platformId="trae_cn" />
          </VisibleBootPage>
          <VisibleBootPage when={page === 'trae-solo-cn'}>
            <TraeAccountsPage platformId="trae_solo_cn" />
          </VisibleBootPage>
          <VisibleBootPage when={page === 'workbuddy_ai'}>
            <WorkbuddyAiAccountsPage />
          </VisibleBootPage>
          <VisibleBootPage when={page === 'workbuddy'}>
            <WorkbuddyAccountsPage onOpenCliLogin={() => setPage('codebuddy-cli')} />
          </VisibleBootPage>
          <VisibleBootPage when={page === 'minimaxcode'}>
            <MinimaxCodeAccountsPage />
          </VisibleBootPage>
          <VisibleBootPage when={page === 'zed'}>
            <ZedAccountsPage />
          </VisibleBootPage>
          <VisibleBootPage when={page === 'instances'}>
            <InstancesPage onNavigate={setPage} />
          </VisibleBootPage>
          <VisibleBootPage when={page === 'wakeup'}>
            <WakeupTasksPage onNavigate={setPage} />
          </VisibleBootPage>
          <VisibleBootPage when={page === 'verification'}>
            <WakeupVerificationPage onNavigate={setPage} />
          </VisibleBootPage>
          <VisibleBootPage when={page === 'proxy-management'} motion>
            <ProxyManagementPage />
          </VisibleBootPage>
          <VisibleBootPage when={page === '2fa'} motion>
            <TwoFactorAuthPage />
          </VisibleBootPage>
          <VisibleBootPage when={page === 'mcp-manager'} motion>
            <ClientExtensionsPage kind="mcp" />
          </VisibleBootPage>
          <VisibleBootPage when={page === 'skills-manager'} motion>
            <ClientExtensionsPage kind="skills" />
          </VisibleBootPage>
          <VisibleBootPage when={page === 'manual'}>
            <ManualPage
              onNavigate={setPage}
              onOpenPlatformLayout={openPlatformLayoutModal}
            />
          </VisibleBootPage>
          <VisibleBootPage when={page === 'settings'}>
            <SettingsPage />
          </VisibleBootPage>
        </Suspense>
      </div>
    </div>
  );
}

function App() {
  const windowLabel = getCurrentWindow().label;
  const floating = windowLabel === 'floating-card' || windowLabel.startsWith('instance-floating-card-');
  return <>
    {floating ? <Suspense fallback={null}><FloatingCardWindow /></Suspense> : <InterfaceLayoutProvider><WorkspaceProvider><MainApp /></WorkspaceProvider></InterfaceLayoutProvider>}
    <CodexPathRecoveryDialog />
  </>;
}

export default App;
import { ClientInitializationStatus } from './components/ClientInitializationStatus';
