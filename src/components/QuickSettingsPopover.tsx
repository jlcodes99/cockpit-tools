import { CodexSwitchRules, type CodexSwitchOrder } from './codex/CodexSwitchRules';
import { CodexConfigMaintenance } from './codex/CodexConfigMaintenance';
import { AntigravityAutoSwitchFamilySettings } from './AntigravityAutoSwitchFamilySettings';
import { GeminiDesktopSettingsPanel } from './gemini/GeminiDesktopSettingsPanel';
import { isPlatformAvailable } from '../types/platform';
import { QoderLaunchPathFields } from './QoderCnLaunchDialog';
import { PlatformLaunchPathField } from './PlatformLaunchPathField';
import { T3codeNativeSettingsPanel } from './t3code/T3codeNativeSettings';
import { OrcaNativeSettingsPanel } from './orca/OrcaNativeSettings';
import { CodexAppEnhancementSettings } from './codex/CodexAppEnhancementSettings';
import { CodexSessionSettings } from './codex/CodexSessionSettings';
import { resolveCodexAccountDisplayName } from "../utils/codexAccountDisplayName";
import { CodexRefreshPlanScopeControl } from './CodexRefreshPlanScopeControl';
import { CodexRequestPayloadSetting } from './codex/CodexRequestPayloadSetting';
import { CodexQuotaRecoverySettings } from './codex/CodexQuotaRecoverySettings';
import { CodexQuotaHistorySettings } from './codex/CodexQuotaHistorySettings';
import { CodexProxyDirectHosts } from './codex/CodexProxyDirectHosts';
import { getPlatformProxyId, PlatformProxySettings } from './PlatformProxySettings';
import { SingleSelectDropdown } from './SingleSelectDropdown';
import { AntigravityCommonSettingsVisibility, AntigravityDesktopSettingsFields, readAntigravityDesktopSettings, type AntigravityDesktopSettings } from './antigravity/AntigravityDesktopSettings';
import { AntigravitySshSyncSettingsControl } from './antigravity/AntigravitySshSyncSettingsControl';
import { MenuBarLeftClickSetting } from './MenuBarLeftClickSetting';
import { useState, useEffect, useRef, useCallback, useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import { createPortal } from 'react-dom';
import { confirm as confirmDialog, open } from '@tauri-apps/plugin-dialog';
import { invoke } from '@tauri-apps/api/core';
import { dirname } from '@tauri-apps/api/path';
import {
  Settings,
  RefreshCw,
  FolderOpen,
  Gauge,
  Terminal,
  Zap,
  X,
  Wallet,
} from 'lucide-react';
import { useEscClose } from '../hooks/useEscClose';
import { AntigravityClientTabs } from './AntigravityClientIcon';
import { antigravityAppPathTarget, DEFAULT_ANTIGRAVITY_RUNTIME_TARGET, type AntigravityRuntimeTarget } from '../utils/antigravityRuntimeTarget';
import * as accountService from '../services/accountService';
import * as codexService from '../services/codexService';
import { getAccountGroups, type AccountGroup } from '../services/accountGroupService';
import {
  getCodexAccountGroups,
  type CodexAccountGroup,
} from '../services/codexAccountGroupService';
import {
  AutoSwitchAccountScopeSelector,
  type AutoSwitchAccountScopeMode,
  type AutoSwitchScopeAccount,
} from './AutoSwitchAccountScopeSelector';
import {
  buildAccountTierCounts,
  buildAccountTierFilterOptions,
} from '../utils/accountFilters';
import { getAntigravityTierBadge, getSubscriptionTier } from '../utils/account';
import { CodexAccountPlanBadge } from './codex/CodexAccountPlanBadge';
import {
  getCodexPlanBadgeStyle,
  isCodexAdditionalQuotaVisibleByDefault,
  isCodexCodeReviewQuotaVisibleByDefault,
  persistCodexAdditionalQuotaVisible,
  persistCodexCodeReviewQuotaVisible,
  persistCodexPlanBadgeStyle,
  type CodexPlanBadgeStyle,
} from '../utils/codexPreferences';
import {
  FEATURE_UNLOCK_CHANGED_EVENT,
  type FeatureUnlockChangedDetail,
  isAntigravitySeamlessSwitchFeatureUnlocked,
} from '../utils/featureUnlocks';
import {
  buildDefaultCurrentAccountRefreshMinutesMap,
  type CurrentAccountRefreshMinutesMap,
  type CurrentAccountRefreshPlatform,
  CURRENT_ACCOUNT_REFRESH_PREFERENCES_CHANGED_EVENT,
  loadCurrentAccountRefreshMinutesMap,
  resolveCurrentAccountRefreshDescription,
  saveCurrentAccountRefreshMinutesMap,
  refreshLimit,
} from '../utils/currentAccountRefresh';
import { setClaudeQuotaDisplayRemainingEnabled } from '../utils/claudeQuotaDisplayPreference';
import {
  isAntigravityRefreshOptionAllowed,
  normalizeAntigravityRefreshMinutes,
} from '../utils/antigravityRefreshInterval';
import {
  hasActiveWakeupQuotaReset,
  loadAntigravityWakeupState,
  WAKEUP_TASKS_UPDATED,
} from '../services/antigravityWakeupStateService';
import type { Account } from '../types/account';
import type {
  CodexAccount,
  CodexAutomaticSessionRepair,
  CodexExperimentalModelDefinition,
  CodexQuickConfig,
} from '../types/codex';
import { getDisplayGroups, type DisplayGroup } from '../services/groupService';
import { useRemoteConfigStore } from '../stores/useRemoteConfigStore';
import { usePlatformRuntimeSupport } from '../hooks/usePlatformRuntimeSupport';
import { useAntigravityQuotaCapsuleSyncStatus } from '../hooks/useAntigravityQuotaCapsuleSyncStatus';
import { AntigravityMenuBarQuotaSelect } from './AntigravityMenuBarQuotaSelect';
import {
  readAccountsOverviewFilterPersistenceEnabled,
  resolveAccountsOverviewScopeFromQuickSettingsType,
  setAccountsOverviewFilterPersistenceEnabled,
} from '../utils/accountsOverviewFilterPersistence';
import { CodexSshSyncSettingsControl } from './codex/CodexSshSyncSettingsControl';
import { CodexContextManagementControl } from './codex/CodexContextManagementControl';
import { getCodexExperimentalModelErrorMessage } from '../utils/codexExperimentalModel';
import { CodexExperimentalModelEditor } from './codex/CodexExperimentalModelEditor';
import './QuickSettingsPopover.css';

/** GeneralConfig from backend */
interface GeneralConfig extends AntigravityDesktopSettings {
  language: string;
  theme: string;
  ui_scale: number;
  auto_refresh_minutes: number;
  codex_auto_refresh_minutes: number;
  codex_auto_refresh_plan_types?: string[];
  claude_auto_refresh_minutes: number;
  codex_sync_wsl: boolean;
  codex_app_ui_injection_enabled?: boolean;
  codex_oauth_app_version?: string;
  codex_wsl_config_dir: string;
  ghcp_auto_refresh_minutes: number;
  windsurf_auto_refresh_minutes: number;
  kiro_auto_refresh_minutes: number;
  cursor_auto_refresh_minutes: number;
  grok_auto_refresh_minutes: number;
  grok_sync_official_auth_on_switch: boolean;
  grok_opencode_sync_on_switch?: boolean;
  grok_opencode_auth_overwrite_on_switch?: boolean;
  codebuddy_auto_refresh_minutes: number;
  codebuddy_cn_auto_refresh_minutes: number;
  qoder_auto_refresh_minutes: number;
  qoder_cn_auto_refresh_minutes: number;
  zcode_auto_refresh_minutes: number;
  t3code_auto_refresh_minutes: number;
  t3code_app_ui_injection_enabled?: boolean;
  trae_auto_refresh_minutes: number;
  trae_solo_auto_refresh_minutes: number;
  trae_cn_auto_refresh_minutes: number;
  trae_solo_cn_auto_refresh_minutes: number;
  workbuddy_auto_refresh_minutes: number;
  minimax_code_auto_refresh_minutes: number;
  zed_auto_refresh_minutes: number;
  close_behavior: string;
  minimize_behavior?: 'dock_and_tray' | 'tray_only';
  hide_dock_icon?: boolean;
  show_tray_icon?: boolean;
  tray_icon_style?: 'template' | 'color';
  menu_bar_left_click_opens_main_window?: boolean;
  menu_bar_antigravity_metric?: string;
  opencode_app_path: string;
  antigravity_app_path: string;
  antigravity_legacy_app_path: string;
  codex_app_path: string;
  claude_app_path: string;
  claude_app_scan_roots: string;
  codex_specified_app_path: string;
  vscode_app_path: string;
  windsurf_app_path: string;
  kiro_app_path: string;
  cursor_app_path: string;
  codebuddy_app_path: string;
  codebuddy_share_sessions_on_switch: boolean;
  codebuddy_cn_app_path: string;
  codebuddy_cn_share_sessions_on_switch: boolean;
  qoder_app_path: string;
  qoder_cn_app_path: string;
  zcode_app_path: string;
  t3code_app_path: string;
  orca_app_path: string;
  trae_app_path: string;
  trae_solo_app_path: string;
  trae_cn_app_path: string;
  trae_solo_cn_app_path: string;
  trae_share_sessions_on_switch: boolean;
  trae_solo_share_sessions_on_switch: boolean;
  trae_cn_share_sessions_on_switch: boolean;
  trae_solo_cn_share_sessions_on_switch: boolean;
  trae_app_scan_roots: string;
  trae_solo_app_scan_roots: string;
  trae_cn_app_scan_roots: string;
  trae_solo_cn_app_scan_roots: string;
  workbuddy_app_path: string;
  workbuddy_share_sessions_on_switch: boolean;
  workbuddy_ai_share_sessions_on_switch: boolean;
  minimax_code_app_path: string;
  zed_app_path: string;
  opencode_sync_on_switch: boolean;
  opencode_auth_overwrite_on_switch: boolean;
  ghcp_opencode_sync_on_switch: boolean;
  ghcp_opencode_auth_overwrite_on_switch: boolean;
  ghcp_launch_on_switch: boolean;
  openclaw_auth_overwrite_on_switch: boolean;
  hermes_auth_overwrite_on_switch?: boolean;
  codex_launch_on_switch: boolean;
  codex_cli_auto_refresh_on_switch?: boolean;
  codex_automatic_session_repair?: CodexAutomaticSessionRepair;
  codex_auto_restore_takeover_on_launch: boolean;
  antigravity_launch_on_switch: boolean;
  codex_restart_specified_app_on_switch: boolean;
  codex_local_access_entry_visible: boolean;
  codex_hide_relay_quota?: boolean;
  antigravity_dual_switch_no_restart_enabled: boolean;
  antigravity_powertools_auto_sync?: boolean;
  auto_switch_claude_enabled?: boolean;
  auto_switch_claude_threshold?: number | null;
  auto_switch_antigravity_enabled?: boolean;
  auto_switch_antigravity_threshold?: number | null;
  auto_switch_enabled: boolean;
  auto_switch_weekly_reset_first?: boolean;
  auto_switch_threshold: number;
  auto_switch_credits_enabled: boolean;
  auto_switch_credits_threshold: number;
  auto_switch_window_thresholds_enabled?: boolean;
  auto_switch_five_hour_threshold?: number;
  auto_switch_weekly_threshold?: number;
  auto_switch_scope_mode: string;
  auto_switch_selected_group_ids: string[];
  auto_switch_account_scope_mode?: string;
  auto_switch_selected_account_ids?: string[];
  codex_auto_switch_enabled: boolean;
  codex_auto_switch_while_running?: boolean;
  codex_auto_switch_order?: CodexSwitchOrder;
  codex_auto_switch_primary_threshold: number;
  codex_auto_switch_secondary_threshold: number;
  codex_auto_switch_account_scope_mode?: string;
  codex_auto_switch_selected_account_ids?: string[];
  quota_alert_enabled: boolean;
  quota_alert_threshold: number;
  codex_quota_alert_enabled: boolean;
  codex_quota_alert_threshold: number;
  codex_quota_alert_primary_threshold: number;
  codex_quota_alert_secondary_threshold: number;
  ghcp_quota_alert_enabled: boolean;
  ghcp_quota_alert_threshold: number;
  windsurf_quota_alert_enabled: boolean;
  windsurf_quota_alert_threshold: number;
  kiro_quota_alert_enabled: boolean;
  kiro_quota_alert_threshold: number;
  cursor_quota_alert_enabled: boolean;
  cursor_quota_alert_threshold: number;
  grok_quota_alert_enabled: boolean;
  grok_quota_alert_threshold: number;
  claude_quota_alert_enabled: boolean;
  claude_quota_alert_threshold: number;
  claude_quota_display_remaining?: boolean;
  claude_share_code_sessions_on_switch?: boolean;
  codebuddy_quota_alert_enabled: boolean;
  codebuddy_quota_alert_threshold: number;
  codebuddy_cn_quota_alert_enabled: boolean;
  codebuddy_cn_quota_alert_threshold: number;
  qoder_quota_alert_enabled: boolean;
  qoder_quota_alert_threshold: number;
  qoder_cn_quota_alert_enabled: boolean;
  qoder_cn_quota_alert_threshold: number;
  trae_quota_alert_enabled: boolean;
  trae_quota_alert_threshold: number;
  trae_solo_quota_alert_enabled: boolean;
  trae_solo_quota_alert_threshold: number;
  trae_cn_quota_alert_enabled: boolean;
  trae_cn_quota_alert_threshold: number;
  trae_solo_cn_quota_alert_enabled: boolean;
  trae_solo_cn_quota_alert_threshold: number;
  workbuddy_quota_alert_enabled: boolean;
  workbuddy_quota_alert_threshold: number;
  minimax_code_quota_alert_enabled: boolean;
  minimax_code_quota_alert_threshold: number;
  zed_quota_alert_enabled: boolean;
  zed_quota_alert_threshold: number;
}

export type QuickSettingsType = StandardQuickSettingsType | 'gemini_desktop';

type StandardQuickSettingsType =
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
  | 'zcode'
  | 't3code'
  | 'orca'
  | 'trae'
  | 'trae_solo'
  | 'trae_cn'
  | 'trae_solo_cn'
  | 'workbuddy'
  | 'workbuddy_ai'
  | 'minimaxcode'
  | 'zed';

type AppPathTarget =
  | 'antigravity'
  | 'antigravity_legacy'
  | 'codex'
  | 'claude'
  | 'vscode'
  | 'windsurf'
  | 'kiro'
  | 'cursor'
  | 'codebuddy'
  | 'codebuddy_cn'
  | 'qoder'
  | 'qoder_cn'
  | 'zcode'
  | 't3code'
  | 'orca'
  | 'trae'
  | 'trae_solo'
  | 'trae_cn'
  | 'trae_solo_cn'
  | 'workbuddy'
  | 'minimaxcode'
  | 'zed';

type QuotaAlertEnabledKey =
  | 'quota_alert_enabled'
  | 'codex_quota_alert_enabled'
  | 'claude_quota_alert_enabled'
  | 'ghcp_quota_alert_enabled'
  | 'windsurf_quota_alert_enabled'
  | 'kiro_quota_alert_enabled'
  | 'cursor_quota_alert_enabled'
  | 'grok_quota_alert_enabled'
  | 'codebuddy_quota_alert_enabled'
  | 'codebuddy_cn_quota_alert_enabled'
  | 'qoder_quota_alert_enabled'
  | 'qoder_cn_quota_alert_enabled'
  | 'trae_quota_alert_enabled'
  | 'trae_solo_quota_alert_enabled'
  | 'trae_cn_quota_alert_enabled'
  | 'trae_solo_cn_quota_alert_enabled'
  | 'workbuddy_quota_alert_enabled'
  | 'minimax_code_quota_alert_enabled'
  | 'zed_quota_alert_enabled';
type QuotaAlertThresholdKey =
  | 'quota_alert_threshold'
  | 'codex_quota_alert_threshold'
  | 'claude_quota_alert_threshold'
  | 'ghcp_quota_alert_threshold'
  | 'windsurf_quota_alert_threshold'
  | 'kiro_quota_alert_threshold'
  | 'cursor_quota_alert_threshold'
  | 'grok_quota_alert_threshold'
  | 'codebuddy_quota_alert_threshold'
  | 'codebuddy_cn_quota_alert_threshold'
  | 'qoder_quota_alert_threshold'
  | 'qoder_cn_quota_alert_threshold'
  | 'trae_quota_alert_threshold'
  | 'trae_solo_quota_alert_threshold'
  | 'trae_cn_quota_alert_threshold'
  | 'trae_solo_cn_quota_alert_threshold'
  | 'workbuddy_quota_alert_threshold'
  | 'minimax_code_quota_alert_threshold'
  | 'zed_quota_alert_threshold';
type CodexWindowThresholdKey =
  | 'codex_auto_switch_primary_threshold'
  | 'codex_auto_switch_secondary_threshold'
  | 'codex_quota_alert_primary_threshold'
  | 'codex_quota_alert_secondary_threshold'
  | 'auto_switch_five_hour_threshold'
  | 'auto_switch_weekly_threshold';

type AppLaunchCandidate = {
  target_type: string;
  label: string;
  target: string;
  source: string;
  supports_multi_instance: boolean;
};

const getAppPathKeyForTarget = (target: AppPathTarget): keyof GeneralConfig => {
  switch (target) {
    case 'antigravity':
      return 'antigravity_app_path';
    case 'antigravity_legacy':
      return 'antigravity_legacy_app_path';
    case 'codex':
      return 'codex_app_path';
    case 'claude':
      return 'claude_app_path';
    case 'vscode':
      return 'vscode_app_path';
    case 'windsurf':
      return 'windsurf_app_path';
    case 'kiro':
      return 'kiro_app_path';
    case 'cursor':
      return 'cursor_app_path';
    case 'codebuddy':
      return 'codebuddy_app_path';
    case 'codebuddy_cn':
      return 'codebuddy_cn_app_path';
    case 'qoder':
      return 'qoder_app_path';
    case 'qoder_cn':
      return 'qoder_cn_app_path';
    case 'zcode':
      return 'zcode_app_path';
    case 't3code':
      return 't3code_app_path';
    case 'orca':
      return 'orca_app_path';
    case 'trae':
      return 'trae_app_path';
    case 'trae_solo':
      return 'trae_solo_app_path';
    case 'trae_cn':
      return 'trae_cn_app_path';
    case 'trae_solo_cn':
      return 'trae_solo_cn_app_path';
    case 'workbuddy':
      return 'workbuddy_app_path';
    case 'minimaxcode':
      return 'minimax_code_app_path';
    case 'zed':
      return 'zed_app_path';
  }
};

interface QuickSettingsPopoverProps {
  type: QuickSettingsType;
  antigravityRuntimeTarget?: AntigravityRuntimeTarget;
}

const AUTO_SWITCH_SCOPE_ALL_ACCOUNTS: AutoSwitchAccountScopeMode = 'all_accounts';
const AUTO_SWITCH_SCOPE_SELECTED_ACCOUNTS: AutoSwitchAccountScopeMode = 'selected_accounts';
const CURRENT_ACCOUNT_REFRESH_PRESETS = ['1', '2', '5', '10', '15'];
const getCurrentAccountRefreshPlatformForType = (
  platformType: StandardQuickSettingsType,
): CurrentAccountRefreshPlatform | null => {
  switch (platformType) {
    case 'antigravity':
      return 'antigravity';
    case 'codex':
      return 'codex';
    case 'claude':
      return 'claude';
    case 'github_copilot':
      return 'ghcp';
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
    case 'zcode':
      return 'zcode';
    case 't3code':
      return 't3code';
    case 'orca':
      return null;
    case 'trae':
      return 'trae';
    case 'trae_solo':
      return 'trae_solo';
    case 'trae_cn':
      return 'trae_cn';
    case 'trae_solo_cn':
      return 'trae_solo_cn';
    case 'workbuddy':
      return 'workbuddy';
    case 'workbuddy_ai':
      return null;
    case 'minimaxcode':
      return 'minimaxcode';
    case 'zed':
      return 'zed';
  }
};

const normalizeAutoSwitchAccountScopeMode = (
  value?: string | null,
): AutoSwitchAccountScopeMode =>
  value === AUTO_SWITCH_SCOPE_SELECTED_ACCOUNTS
    ? AUTO_SWITCH_SCOPE_SELECTED_ACCOUNTS
    : AUTO_SWITCH_SCOPE_ALL_ACCOUNTS;

export function QuickSettingsPopover(props: QuickSettingsPopoverProps) {
  if (props.type === 'gemini_desktop') return isPlatformAvailable('gemini_desktop') ? <GeminiQuickSettings /> : null;
  return <StandardQuickSettingsPopover {...props} type={props.type} />;
}

function GeminiQuickSettings() {
  const { t } = useTranslation();
  const [isOpen, setIsOpen] = useState(false);
  const close = useCallback(() => setIsOpen(false), []);
  useEscClose(isOpen, close);
  const title = `${t('nav.gemini')} ${t('nav.settings')}`;
  return (
    <div className="quick-settings-wrapper">
      <button className="btn btn-secondary icon-only" type="button" onClick={() => setIsOpen(true)}
        title={title} aria-label={title} aria-haspopup="dialog" aria-expanded={isOpen}>
        <Settings size={14} />
      </button>
      {isOpen && createPortal(
        <div className="qs-overlay">
          <div className="qs-modal qs-modal--gemini_desktop" role="dialog" aria-modal="true" aria-label={title}>
            <div className="qs-header">
              <span className="qs-title">{title}</span>
              <button className="qs-close" type="button" onClick={close} aria-label={t('common.close')}>
                <X size={16} />
              </button>
            </div>
            <div className="qs-body">
              <GeminiDesktopSettingsPanel variant="quick" />
            </div>
          </div>
        </div>, document.body)}
    </div>
  );
}

function StandardQuickSettingsPopover({
  type,
  antigravityRuntimeTarget = DEFAULT_ANTIGRAVITY_RUNTIME_TARGET,
}: Omit<QuickSettingsPopoverProps, 'type'> & { type: StandardQuickSettingsType }) {
  const { t } = useTranslation();
  const isWindows = usePlatformRuntimeSupport('windows-only');
  const isMacOS = usePlatformRuntimeSupport('macos-only');
  const remoteCodexOAuthAppVersion = useRemoteConfigStore(
    (state) => state.state.codexOAuthAppVersion,
  );
  const overviewFilterScope = useMemo(
    () => resolveAccountsOverviewScopeFromQuickSettingsType(type),
    [type],
  );
  const [overviewFilterPersistenceEnabled, setOverviewFilterPersistenceEnabledState] =
    useState<boolean>(() =>
      readAccountsOverviewFilterPersistenceEnabled(overviewFilterScope),
    );
  const [isOpen, setIsOpen] = useState(false);
  const [config, setConfig] = useState<GeneralConfig | null>(null);
  const [pathClient, setPathClient] = useState<AntigravityRuntimeTarget>();
  const antigravityPathTarget = pathClient ?? antigravityRuntimeTarget;
  const [pathDetecting, setPathDetecting] = useState(false);
  const [appLaunchCandidates, setAppLaunchCandidates] = useState<AppLaunchCandidate[]>([]);
  useEffect(() => {
    if (!isOpen) setPathClient(undefined);
  }, [isOpen]);
  const [openingCodexConfig, setOpeningCodexConfig] = useState<'file' | 'folder' | null>(null);
  const [codexModelManagementConfig, setCodexModelManagementConfig] =
    useState<CodexQuickConfig | null>(null);
  const [codexModelManagementLoading, setCodexModelManagementLoading] = useState(false);
  const [codexModelManagementSaving, setCodexModelManagementSaving] = useState(false);
  const [codexModelManagementError, setCodexModelManagementError] = useState<string | null>(null);
  const [codexModelManagementNotice, setCodexModelManagementNotice] = useState<string | null>(null);
  const [codexModelManagementModels, setCodexModelManagementModels] = useState<
    CodexExperimentalModelDefinition[]
  >([]);
  const [codexModelManagementDefaultModelId, setCodexModelManagementDefaultModelId] =
    useState<string | null>(null);
  const [codexModelManagementModelsError, setCodexModelManagementModelsError] =
    useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [refreshEditing, setRefreshEditing] = useState(false);
  const [resetWakeup, setResetWakeup] = useState<boolean | null>(null);
  const [currentAccountRefreshEditing, setCurrentAccountRefreshEditing] = useState(false);
  const [thresholdEditing, setThresholdEditing] = useState(false);
  const [creditsThresholdEditing, setCreditsThresholdEditing] = useState(false);
  const [quotaAlertThresholdEditing, setQuotaAlertThresholdEditing] = useState(false);
  const [customRefresh, setCustomRefresh] = useState('');
  const [currentAccountCustomRefresh, setCurrentAccountCustomRefresh] = useState('');
  const [customThreshold, setCustomThreshold] = useState('');
  const [customCreditsThreshold, setCustomCreditsThreshold] = useState('');
  const [quotaAlertCustomThreshold, setQuotaAlertCustomThreshold] = useState('');
  const [codexAutoSwitchPrimaryCustomThreshold, setCodexAutoSwitchPrimaryCustomThreshold] = useState('');
  const [codexAutoSwitchSecondaryCustomThreshold, setCodexAutoSwitchSecondaryCustomThreshold] = useState('');
  const [codexQuotaAlertPrimaryCustomThreshold, setCodexQuotaAlertPrimaryCustomThreshold] = useState('');
  const [codexQuotaAlertSecondaryCustomThreshold, setCodexQuotaAlertSecondaryCustomThreshold] = useState('');
  const [agFiveHourCustomThreshold, setAgFiveHourCustomThreshold] = useState('');
  const [agWeeklyCustomThreshold, setAgWeeklyCustomThreshold] = useState('');
  const [autoSwitchDisplayGroups, setAutoSwitchDisplayGroups] = useState<DisplayGroup[]>([]);
  const [antigravityAccounts, setAntigravityAccounts] = useState<Account[]>([]);
  const [antigravityAccountGroups, setAntigravityAccountGroups] = useState<AccountGroup[]>([]);
  const [codexAccounts, setCodexAccounts] = useState<CodexAccount[]>([]);
  const [codexAccountGroups, setCodexAccountGroups] = useState<CodexAccountGroup[]>([]);
  const [codexShowCodeReviewQuota, setCodexShowCodeReviewQuota] = useState(
    isCodexCodeReviewQuotaVisibleByDefault,
  );
  const [codexShowAdditionalQuota, setCodexShowAdditionalQuota] = useState(
    isCodexAdditionalQuotaVisibleByDefault,
  );
  const [codexPlanBadgeStyle, setCodexPlanBadgeStyle] = useState<CodexPlanBadgeStyle>(
    getCodexPlanBadgeStyle,
  );
  const [currentAccountRefreshMap, setCurrentAccountRefreshMap] =
    useState<CurrentAccountRefreshMinutesMap>(() => buildDefaultCurrentAccountRefreshMinutesMap());
  const [antigravitySeamlessSwitchUnlocked, setAntigravitySeamlessSwitchUnlocked] = useState(
    isAntigravitySeamlessSwitchFeatureUnlocked,
  );
  const antigravityQuotaCapsuleSyncActive = useAntigravityQuotaCapsuleSyncStatus(
    config !== null && readAntigravityDesktopSettings(config).antigravity_desktop_quota_capsule_enabled,
    antigravityRuntimeTarget,
    isOpen && type === 'antigravity',
  );
  const modalRef = useRef<HTMLDivElement>(null);
  const configRef = useRef<GeneralConfig | null>(null);
  const configSaveQueueRef = useRef<Promise<void>>(Promise.resolve());
  const configSaveVersionRef = useRef(0);
  const configLoadVersionRef = useRef(0);
  const refreshPresets = ['-1', '2', '5', '10', '15'];
  const thresholdPresets = ['0', '20', '40', '60'];
  const creditsThresholdPresets = ['0', '5', '10', '20'];
  const antigravityScopeTypeOptions = useMemo(
    () => buildAccountTierFilterOptions(t, buildAccountTierCounts(antigravityAccounts, {})),
    [antigravityAccounts, t],
  );
  const antigravityScopeAccounts = useMemo<AutoSwitchScopeAccount[]>(
    () =>
      antigravityAccounts.map((account) => {
        const disabledReason = account.disabled_reason || '';
        const typeValue =
          disabledReason === 'verification_required'
            ? 'VERIFICATION_REQUIRED'
            : disabledReason === 'tos_violation'
              ? 'TOS_VIOLATION'
              : getSubscriptionTier(account.quota);
        const badge = getAntigravityTierBadge(account.quota);
        return {
          id: account.id,
          label: account.email,
          badge: <span className={`tier-badge ${badge.className}`} title={badge.rawTier || badge.label}>{badge.label}</span>,
          searchableText: account.email,
          tags: account.tags || [],
          type: typeValue,
        };
      }),
    [antigravityAccounts],
  );
  const antigravityScopeGroups = useMemo(
    () =>
      antigravityAccountGroups.map((group) => ({
        id: group.id,
        name: group.name,
        accountIds: group.accountIds || [],
      })),
    [antigravityAccountGroups],
  );
  const codexScopeAccounts = useMemo<AutoSwitchScopeAccount[]>(
    () =>
      codexAccounts.map((account) => ({
        id: account.id,
        label: resolveCodexAccountDisplayName(account, t("common.apiKeyAccount")),
        badge: <CodexAccountPlanBadge account={account} />,
        searchableText: [resolveCodexAccountDisplayName(account, t("common.apiKeyAccount")), account.email, account.api_base_url].join(" "),
        tags: account.tags || [],
      })),
    [codexAccounts, t],
  );
  const codexScopeGroups = useMemo(
    () =>
      codexAccountGroups.map((group) => ({
        id: group.id,
        name: group.name,
        accountIds: group.accountIds || [],
      })),
    [codexAccountGroups],
  );
  const loadCodexModelManagement = useCallback(async () => {
    if (type !== 'codex') return;
    setCodexModelManagementLoading(true);
    setCodexModelManagementError(null);
    setCodexModelManagementNotice(null);
    try {
      const loaded = await codexService.getCodexQuickConfig();
      setCodexModelManagementConfig(loaded);
      setCodexModelManagementModels(loaded.experimental_model_catalog_models);
      setCodexModelManagementDefaultModelId(
        loaded.experimental_model_catalog_default_model_id ?? null,
      );
      setCodexModelManagementModelsError(null);
    } catch (loadError) {
      setCodexModelManagementError(
        t('quickSettings.codex.quickConfig.loadFailed', {
          error: String(loadError),
        }),
      );
    } finally {
      setCodexModelManagementLoading(false);
    }
  }, [t, type]);

  const toggleCodexModelManagement = useCallback(async () => {
    if (!codexModelManagementConfig || codexModelManagementSaving) return;
    const enabled = !codexModelManagementConfig.experimental_model_catalog_enabled;
    if (enabled) {
      const confirmed = await confirmDialog(
        t('codex.modelManagement.enableConfirmDescription'),
        {
          title: t('codex.modelManagement.enableConfirmTitle'),
          okLabel: t('codex.modelManagement.enable'),
          cancelLabel: t('common.cancel'),
          kind: 'warning',
        },
      );
      if (!confirmed) return;
    }
    setCodexModelManagementSaving(true);
    setCodexModelManagementError(null);
    setCodexModelManagementNotice(null);
    try {
      const saved = await codexService.saveCodexModelCatalog(
        enabled,
        codexModelManagementModels,
        codexModelManagementDefaultModelId,
      );
      setCodexModelManagementConfig(saved);
      setCodexModelManagementModels(saved.experimental_model_catalog_models);
      setCodexModelManagementDefaultModelId(
        saved.experimental_model_catalog_default_model_id ?? null,
      );
      setCodexModelManagementModelsError(null);
      setCodexModelManagementNotice(t('quickSettings.codex.quickConfig.saveSuccess'));
      window.dispatchEvent(new Event('config-updated'));
    } catch (saveError) {
      setCodexModelManagementError(
        getCodexExperimentalModelErrorMessage(t, saveError) ??
          t('quickSettings.codex.quickConfig.saveFailed', {
            error: String(saveError),
          }),
      );
    } finally {
      setCodexModelManagementSaving(false);
    }
  }, [
    codexModelManagementConfig,
    codexModelManagementDefaultModelId,
    codexModelManagementModels,
    codexModelManagementSaving,
    t,
  ]);

  const saveCodexManagedModels = useCallback(async () => {
    if (
      !codexModelManagementConfig?.experimental_model_catalog_enabled ||
      codexModelManagementSaving
    ) {
      return;
    }
    if (codexModelManagementModelsError) {
      setCodexModelManagementError(codexModelManagementModelsError);
      return;
    }
    setCodexModelManagementSaving(true);
    setCodexModelManagementError(null);
    setCodexModelManagementNotice(null);
    try {
      const saved = await codexService.saveCodexModelCatalog(
        true,
        codexModelManagementModels,
        codexModelManagementDefaultModelId,
      );
      setCodexModelManagementConfig(saved);
      setCodexModelManagementModels(saved.experimental_model_catalog_models);
      setCodexModelManagementDefaultModelId(
        saved.experimental_model_catalog_default_model_id ?? null,
      );
      setCodexModelManagementNotice(t('quickSettings.codex.quickConfig.saveSuccess'));
      window.dispatchEvent(new Event('config-updated'));
    } catch (saveError) {
      setCodexModelManagementError(
        getCodexExperimentalModelErrorMessage(t, saveError) ??
          t('quickSettings.codex.quickConfig.saveFailed', {
            error: String(saveError),
          }),
      );
    } finally {
      setCodexModelManagementSaving(false);
    }
  }, [
    codexModelManagementConfig,
    codexModelManagementDefaultModelId,
    codexModelManagementModels,
    codexModelManagementModelsError,
    codexModelManagementSaving,
    t,
  ]);

  const handleOverviewFilterPersistenceToggle = useCallback(
    (checked: boolean) => {
      setOverviewFilterPersistenceEnabledState(checked);
      setAccountsOverviewFilterPersistenceEnabled(overviewFilterScope, checked);
    },
    [overviewFilterScope],
  );

  // Load config when modal opens
  useEffect(() => {
    if (isOpen) {
      loadConfig();
      if (type === 'codex') void loadCodexModelManagement();
      setCodexShowCodeReviewQuota(isCodexCodeReviewQuotaVisibleByDefault());
      setAntigravitySeamlessSwitchUnlocked(isAntigravitySeamlessSwitchFeatureUnlocked());
      setOverviewFilterPersistenceEnabledState(
        readAccountsOverviewFilterPersistenceEnabled(overviewFilterScope),
      );
    } else {
      configLoadVersionRef.current += 1;
      configRef.current = null;
      setConfig(null);
    }
  }, [isOpen, loadCodexModelManagement, overviewFilterScope, type]);

  useEffect(() => {
    if (!isOpen || type !== 'antigravity') {
      setResetWakeup(null);
      return;
    }
    let revision = 0;
    let lastKnown = false;
    const checkResetWakeup = () => {
      const current = ++revision;
      // A wakeup update invalidates the previous answer immediately. Keep
      // the control locked until the new state has been read so a transition
      // from inactive to active cannot save an interval the scheduler will
      // normalize behind the user's back.
      setResetWakeup(null);
      void loadAntigravityWakeupState().then((state) => {
        if (current !== revision) return;
        const active = hasActiveWakeupQuotaReset(state);
        lastKnown = active;
        setResetWakeup(active);
        if (active) setRefreshEditing(false);
      }).catch((error) => {
        if (current !== revision) return;
        setResetWakeup(lastKnown);
        console.error('[QuickSettings] 检测配额重置任务失败:', error);
      });
    };
    checkResetWakeup();
    window.addEventListener(WAKEUP_TASKS_UPDATED, checkResetWakeup);
    return () => {
      revision++;
      window.removeEventListener(WAKEUP_TASKS_UPDATED, checkResetWakeup);
    };
  }, [isOpen, type]);

  useEffect(() => {
    const handleFeatureUnlockChanged = (event: Event) => {
      const detail = (event as CustomEvent<FeatureUnlockChangedDetail>).detail;
      if (!detail || detail.feature !== 'antigravity.seamless_switch') {
        return;
      }
      setAntigravitySeamlessSwitchUnlocked(Boolean(detail.unlocked));
    };

    window.addEventListener(FEATURE_UNLOCK_CHANGED_EVENT, handleFeatureUnlockChanged as EventListener);
    return () => {
      window.removeEventListener(
        FEATURE_UNLOCK_CHANGED_EVENT,
        handleFeatureUnlockChanged as EventListener,
      );
    };
  }, []);

  useEscClose(isOpen, () => setIsOpen(false));

  // 外部触发：按平台类型打开设置弹框
  useEffect(() => {
    const handleExternalOpen = (event: Event) => {
      const customEvent = event as CustomEvent<{ type?: QuickSettingsType }>;
      if (customEvent.detail?.type !== type) {
        return;
      }
      setIsOpen(true);
    };

    window.addEventListener('quick-settings:open', handleExternalOpen as EventListener);
    return () => {
      window.removeEventListener('quick-settings:open', handleExternalOpen as EventListener);
    };
  }, [type]);

  const loadConfig = async () => {
    const loadVersion = configLoadVersionRef.current + 1;
    configLoadVersionRef.current = loadVersion;
    try {
      while (true) {
        const pendingSaves = configSaveQueueRef.current;
        await pendingSaves;
        if (pendingSaves === configSaveQueueRef.current) {
          break;
        }
      }
      if (loadVersion !== configLoadVersionRef.current) {
        return;
      }
      const saveVersionAtStart = configSaveVersionRef.current;
      setError(null);
      const antigravityScopeDataPromise =
        type === 'antigravity'
          ? Promise.all([
              accountService.listAccounts(),
              getAccountGroups(),
            ]).catch(() => [[] as Account[], [] as AccountGroup[]] as const)
          : Promise.resolve([[] as Account[], [] as AccountGroup[]] as const);
      const codexScopeDataPromise =
        type === 'codex'
          ? Promise.all([
              codexService.listCodexAccounts(),
              getCodexAccountGroups(),
            ]).catch(() => [[] as CodexAccount[], [] as CodexAccountGroup[]] as const)
          : Promise.resolve([[] as CodexAccount[], [] as CodexAccountGroup[]] as const);

      const [cfg, groups, antigravityScopeData, codexScopeData] = await Promise.all([
        invoke<GeneralConfig>('get_general_config'),
        type === 'workbuddy_ai' ? [] : getDisplayGroups().catch(() => [] as DisplayGroup[]),
        antigravityScopeDataPromise,
        codexScopeDataPromise,
      ]);
      const [nextAntigravityAccounts, nextAntigravityGroups] = antigravityScopeData;
      const [nextCodexAccounts, nextCodexGroups] = codexScopeData;
      if (
        loadVersion !== configLoadVersionRef.current ||
        saveVersionAtStart !== configSaveVersionRef.current
      ) {
        return;
      }
      configRef.current = cfg;
      setConfig(cfg);
      setClaudeQuotaDisplayRemainingEnabled(
        Boolean(cfg.claude_quota_display_remaining),
      );
      setAutoSwitchDisplayGroups(groups);
      setAntigravityAccounts(nextAntigravityAccounts || []);
      setAntigravityAccountGroups(nextAntigravityGroups || []);
      setCodexAccounts(nextCodexAccounts || []);
      setCodexAccountGroups(nextCodexGroups || []);
      // 非预设值通过下拉中的动态选项展示，不默认进入输入态
      setRefreshEditing(false);
      setCurrentAccountRefreshEditing(false);
      setThresholdEditing(false);
      setQuotaAlertThresholdEditing(false);
      setCustomRefresh('');
      setCurrentAccountCustomRefresh('');
      setCustomThreshold('');
      setQuotaAlertCustomThreshold('');
      setCurrentAccountRefreshMap(loadCurrentAccountRefreshMinutesMap());
      setCodexAutoSwitchPrimaryCustomThreshold(String(cfg.codex_auto_switch_primary_threshold));
      setCodexAutoSwitchSecondaryCustomThreshold(String(cfg.codex_auto_switch_secondary_threshold));
      setCodexQuotaAlertPrimaryCustomThreshold(String(cfg.codex_quota_alert_primary_threshold));
      setCodexQuotaAlertSecondaryCustomThreshold(String(cfg.codex_quota_alert_secondary_threshold));
      setAgFiveHourCustomThreshold(String(cfg.auto_switch_five_hour_threshold ?? 5));
      setAgWeeklyCustomThreshold(String(cfg.auto_switch_weekly_threshold ?? 5));
      setAppLaunchCandidates([]);
    } catch (err) {
      if (loadVersion !== configLoadVersionRef.current) {
        return;
      }
      console.error('Failed to load config:', err);
      setError(t('quickSettings.error.loadFailed', {
        error: String(err),
        defaultValue: '加载配置失败：{{error}}',
      }));
    }
  };

  useEffect(() => {
    if (!isOpen || (type !== 'codex' && type !== 'antigravity' && type !== 'workbuddy_ai')) return;
    const reload = (event: Event) => {
      if ((event as CustomEvent).detail === configSaveQueueRef) return;
      void loadConfig();
    };
    window.addEventListener('config-updated', reload);
    return () => window.removeEventListener('config-updated', reload);
  }, [isOpen, type]);

  const getRefreshKeyForType = (t: QuickSettingsType): keyof GeneralConfig => {
    switch (t) {
      case 'antigravity': return 'auto_refresh_minutes';
      case 'codex': return 'codex_auto_refresh_minutes';
      case 'claude': return 'claude_auto_refresh_minutes';
      case 'github_copilot': return 'ghcp_auto_refresh_minutes';
      case 'windsurf': return 'windsurf_auto_refresh_minutes';
      case 'kiro': return 'kiro_auto_refresh_minutes';
      case 'cursor': return 'cursor_auto_refresh_minutes';
      case 'grok': return 'grok_auto_refresh_minutes';
      case 'codebuddy': return 'codebuddy_auto_refresh_minutes';
      case 'codebuddy_cn': return 'codebuddy_cn_auto_refresh_minutes';
      case 'qoder': return 'qoder_auto_refresh_minutes';
      case 'qoder_cn': return 'qoder_cn_auto_refresh_minutes';
      case 'zcode': return 'zcode_auto_refresh_minutes';
      case 't3code': return 't3code_auto_refresh_minutes';
      case 'trae': return 'trae_auto_refresh_minutes';
      case 'trae_solo': return 'trae_solo_auto_refresh_minutes';
      case 'trae_cn': return 'trae_cn_auto_refresh_minutes';
      case 'trae_solo_cn': return 'trae_solo_cn_auto_refresh_minutes';
      case 'workbuddy': return 'workbuddy_auto_refresh_minutes';
      case 'minimaxcode': return 'minimax_code_auto_refresh_minutes';
      case 'zed': return 'zed_auto_refresh_minutes';
      default: return 'auto_refresh_minutes';
    }
  };

  const saveConfig = useCallback(
    async (updates: Partial<GeneralConfig>) => {
      const current = configRef.current;
      if (!current) return;
      const optimisticConfig = { ...current, ...updates };
      configRef.current = optimisticConfig;
      setConfig(optimisticConfig);
      setError(null);
      const saveVersion = configSaveVersionRef.current + 1;
      configSaveVersionRef.current = saveVersion;

      const operation = configSaveQueueRef.current.then(async () => {
        const latest = await invoke<GeneralConfig>('get_general_config');
        const merged = { ...latest, ...updates };
        await invoke('patch_general_config', { updates });
        if (saveVersion === configSaveVersionRef.current) {
          configRef.current = merged;
          setConfig(merged);
        }
        window.dispatchEvent(new CustomEvent('config-updated', { detail: configSaveQueueRef }));
      }).catch((err) => {
        console.error('Failed to save config:', err);
        setError(t('quickSettings.error.saveFailed', {
          error: String(err),
          defaultValue: '保存配置失败：{{error}}',
        }));
        if (saveVersion === configSaveVersionRef.current) {
          void loadConfig();
        }
      });

      configSaveQueueRef.current = operation;
      await operation;
    },
    [t]
  );

  const handlePickAppPath = async (target: AppPathTarget) => {
    try {
      const selected = await open({ multiple: false, directory: false });
      const path = Array.isArray(selected) ? selected[0] : selected;
      if (!path || !config) return;

      setAppLaunchCandidates([]);
      saveConfig({ [getAppPathKeyForTarget(target)]: path });
    } catch (err) {
      console.error('Failed to pick path:', err);
      setError(t('quickSettings.error.pickPathFailed', {
        error: String(err),
        defaultValue: '选择路径失败：{{error}}',
      }));
    }
  };

  const handleResetAppPath = async (target: AppPathTarget) => {
    if (pathDetecting) return;
    if (isWindows) {
      setPathDetecting(true);
      setError(null);
      try {
        const candidates = await invoke<AppLaunchCandidate[]>('scan_app_launch_targets', {
          app: target,
        });
        setAppLaunchCandidates(candidates);
        if (candidates.length === 0) {
          setError(
            t('appPath.missing.scanEmpty'),
          );
        }
      } catch (err) {
        console.error('Failed to scan app launch targets:', err);
        setError(t('quickSettings.error.resetPathFailed', {
          error: String(err),
          defaultValue: '重置路径失败：{{error}}',
        }));
      } finally {
        setPathDetecting(false);
      }
      return;
    }
    setPathDetecting(true);
    setError(null);
    try {
      const detected = await invoke<string | null>('detect_app_path', { app: target, force: true });
      setAppLaunchCandidates([]);
      saveConfig({ [getAppPathKeyForTarget(target)]: detected || '' });
    } catch (err) {
      console.error('Failed to reset path:', err);
      setError(t('quickSettings.error.resetPathFailed', {
        error: String(err),
        defaultValue: '重置路径失败：{{error}}',
      }));
    } finally {
      setPathDetecting(false);
    }
  };

  const handleSelectAppLaunchCandidate = (target: AppPathTarget, candidate: AppLaunchCandidate) => {
    setError(null);
    saveConfig({ [getAppPathKeyForTarget(target)]: candidate.target });
  };

  const handlePickCodexSpecifiedAppPath = async () => {
    try {
      const selected = await open({ multiple: false, directory: false });
      const path = Array.isArray(selected) ? selected[0] : selected;
      if (!path) return;
      saveConfig({ codex_specified_app_path: path });
    } catch (err) {
      console.error('Failed to pick codex specified app path:', err);
      setError(t('quickSettings.error.pickPathFailed', {
        error: String(err),
        defaultValue: '选择路径失败：{{error}}',
      }));
    }
  };

  const handleOpenCodexConfig = async (target: 'file' | 'folder') => {
    if (openingCodexConfig) return;
    setOpeningCodexConfig(target);
    try {
      if (target === 'folder') {
        const path = await dirname(await codexService.getCodexConfigTomlPath());
        await invoke('open_local_path', { path });
      } else {
        await codexService.openCodexConfigToml();
      }
    } catch (err) {
      const error = String(err);
      setError(target === 'folder'
        ? t('error.fileCorrupted.openFolderFailed', { error })
        : t('quickSettings.error.openCodexConfigFailed', { error }));
    } finally {
      setOpeningCodexConfig(null);
    }
  };

  const getTitle = () => {
    if (type === 'workbuddy_ai') return t('settings.general.workbuddyAiSettingsTitle');
    const platformLabel = (() => {
      switch (type) {
        case 'antigravity':
          return 'Antigravity';
        case 'codex':
          return 'Codex';
        case 'claude':
          return 'Claude';
        case 'github_copilot':
          return 'GitHub Copilot';
        case 'windsurf':
          return 'Devin';
        case 'kiro':
          return 'Kiro';
        case 'cursor':
          return 'Cursor';
        case 'grok':
          return 'Grok CLI';
        case 'codebuddy':
          return 'CodeBuddy';
        case 'codebuddy_cn':
          return 'CodeBuddy CN';
        case 'qoder':
          return 'Qoder';
        case 'qoder_cn':
          return 'Qoder CN';
        case 'zcode':
          return 'ZCode';
        case 't3code':
          return 'T3 Code';
        case 'orca':
          return 'Orca';
        case 'trae':
          return 'Trae';
        case 'trae_solo':
          return t('nav.traeSolo');
        case 'trae_cn':
          return 'Trae CN';
        case 'trae_solo_cn':
          return t('nav.traeSoloCn');
        case 'workbuddy':
          return 'WorkBuddy';
        case 'minimaxcode':
          return 'MiniMax Code';
        case 'zed':
          return 'Zed';
      }
    })();
    return `${platformLabel} ${t('nav.settings', '设置')}`;
  };

  const getSessionSharingPlatformLabel = () => {
    switch (type) {
      case 'codebuddy_cn':
        return 'CodeBuddy CN';
      case 'trae':
        return 'Trae';
      case 'trae_solo':
        return t('nav.traeSolo');
      case 'trae_cn':
        return 'Trae CN';
      case 'trae_solo_cn':
        return t('nav.traeSoloCn');
      default:
        return '';
    }
  };

  const getSessionSharingEnabled = () => {
    if (!config) return false;
    // Trae-series session sharing is disabled this release.
    if (type === 'codebuddy_cn') {
      return config.codebuddy_cn_share_sessions_on_switch ?? false;
    }
    return false;
  };

  const saveSessionSharingEnabled = (enabled: boolean) => {
    if (type === 'codebuddy_cn') {
      saveConfig({ codebuddy_cn_share_sessions_on_switch: enabled });
    }
  };

  const getRefreshKey = (): keyof GeneralConfig => {
    return getRefreshKeyForType(type);
  };

  const getQuotaAlertEnabledKeyForType = (t: QuickSettingsType): QuotaAlertEnabledKey => {
    switch (t) {
      case 'codex':
        return 'codex_quota_alert_enabled';
      case 'claude':
        return 'claude_quota_alert_enabled';
      case 'github_copilot':
        return 'ghcp_quota_alert_enabled';
      case 'windsurf':
        return 'windsurf_quota_alert_enabled';
      case 'kiro':
        return 'kiro_quota_alert_enabled';
      case 'cursor':
        return 'cursor_quota_alert_enabled';
      case 'grok':
        return 'grok_quota_alert_enabled';
      case 'codebuddy':
        return 'codebuddy_quota_alert_enabled';
      case 'codebuddy_cn':
        return 'codebuddy_cn_quota_alert_enabled';
      case 'qoder':
        return 'qoder_quota_alert_enabled';
      case 'qoder_cn':
        return 'qoder_cn_quota_alert_enabled';
      case 'trae':
        return 'trae_quota_alert_enabled';
      case 'trae_solo':
        return 'trae_solo_quota_alert_enabled';
      case 'trae_cn':
        return 'trae_cn_quota_alert_enabled';
      case 'trae_solo_cn':
        return 'trae_solo_cn_quota_alert_enabled';
      case 'workbuddy':
        return 'workbuddy_quota_alert_enabled';
      case 'minimaxcode':
        return 'minimax_code_quota_alert_enabled';
      case 'zed':
        return 'zed_quota_alert_enabled';
      default:
        return 'quota_alert_enabled';
    }
  };

  const getQuotaAlertThresholdKeyForType = (t: QuickSettingsType): QuotaAlertThresholdKey => {
    switch (t) {
      case 'codex':
        return 'codex_quota_alert_threshold';
      case 'claude':
        return 'claude_quota_alert_threshold';
      case 'github_copilot':
        return 'ghcp_quota_alert_threshold';
      case 'windsurf':
        return 'windsurf_quota_alert_threshold';
      case 'kiro':
        return 'kiro_quota_alert_threshold';
      case 'cursor':
        return 'cursor_quota_alert_threshold';
      case 'grok':
        return 'grok_quota_alert_threshold';
      case 'codebuddy':
        return 'codebuddy_quota_alert_threshold';
      case 'codebuddy_cn':
        return 'codebuddy_cn_quota_alert_threshold';
      case 'qoder':
        return 'qoder_quota_alert_threshold';
      case 'qoder_cn':
        return 'qoder_cn_quota_alert_threshold';
      case 'trae':
        return 'trae_quota_alert_threshold';
      case 'trae_solo':
        return 'trae_solo_quota_alert_threshold';
      case 'trae_cn':
        return 'trae_cn_quota_alert_threshold';
      case 'trae_solo_cn':
        return 'trae_solo_cn_quota_alert_threshold';
      case 'workbuddy':
        return 'workbuddy_quota_alert_threshold';
      case 'minimaxcode':
        return 'minimax_code_quota_alert_threshold';
      case 'zed':
        return 'zed_quota_alert_threshold';
      default:
        return 'quota_alert_threshold';
    }
  };

  const getRefreshLabel = () => {
    switch (type) {
      case 'antigravity':
        return t('quickSettings.refreshInterval', '配额自动刷新');
      case 'codex':
        return t('quickSettings.codexRefreshInterval', '配额自动刷新');
      case 'claude':
        return t('quickSettings.claudeRefreshInterval', '配额自动刷新');
      case 'github_copilot':
        return t('quickSettings.ghcpRefreshInterval', '配额自动刷新');
      case 'windsurf':
        return t('quickSettings.windsurfRefreshInterval', '配额自动刷新');
      case 'kiro':
        return t('quickSettings.kiroRefreshInterval', '配额自动刷新');
      case 'cursor':
        return t('quickSettings.cursorRefreshInterval', '配额自动刷新');
      case 'grok':
        return t('quickSettings.refreshInterval', '配额自动刷新');
      case 'codebuddy':
        return t('quickSettings.refreshInterval', '配额自动刷新');
      case 'codebuddy_cn':
        return t('quickSettings.refreshInterval', '配额自动刷新');
      case 'qoder':
      case 'qoder_cn':
        return t('quickSettings.refreshInterval', '配额自动刷新');
      case 'zcode':
      case 't3code':
      case 'orca':
        return t('quickSettings.refreshInterval', '配额自动刷新');
      case 'trae':
      case 'trae_solo':
      case 'trae_cn':
      case 'trae_solo_cn':
        return t('quickSettings.refreshInterval', '配额自动刷新');
      case 'workbuddy':
        return t('quickSettings.refreshInterval', '配额自动刷新');
      case 'minimaxcode':
        return t('quickSettings.refreshInterval', '配额自动刷新');
      case 'zed':
        return t('quickSettings.refreshInterval', '配额自动刷新');
    }
  };

  const antigravityLaunchOnSwitch = config?.antigravity_launch_on_switch ?? true;

  const getAppPath = (): string => {
    if (!config) return '';
    switch (type) {
      case 'antigravity':
        return antigravityPathTarget === 'antigravity'
          ? config.antigravity_legacy_app_path
          : config.antigravity_app_path;
      case 'codex':
        return config.codex_app_path;
      case 'claude':
        return config.claude_app_path;
      case 'github_copilot':
        return config.vscode_app_path;
      case 'windsurf':
        return config.windsurf_app_path;
      case 'kiro':
        return config.kiro_app_path;
      case 'cursor':
        return config.cursor_app_path;
      case 'grok':
        return '';
      case 'codebuddy':
        return config.codebuddy_app_path;
      case 'codebuddy_cn':
        return config.codebuddy_cn_app_path;
      case 'qoder':
        return config.qoder_app_path;
      case 'qoder_cn':
        return config.qoder_cn_app_path;
      case 'zcode':
        return config.zcode_app_path || '';
      case 't3code':
        return config.t3code_app_path || '';
      case 'orca':
        return config.orca_app_path || '';
      case 'trae':
        return config.trae_app_path;
      case 'trae_solo':
        return config.trae_solo_app_path;
      case 'trae_cn':
        return config.trae_cn_app_path;
      case 'trae_solo_cn':
        return config.trae_solo_cn_app_path;
      case 'workbuddy':
        return config.workbuddy_app_path;
      case 'minimaxcode':
        return config.minimax_code_app_path;
      case 'zed':
        return config.zed_app_path;
      default:
        return '';
    }
  };

  const getAppPathLabel = () => {
    switch (type) {
      case 'antigravity':
        return t('antigravityLaunch.pathLabel');
      case 'codex':
        return t('quickSettings.codex.appPath', '启动路径');
      case 'claude':
        return t('quickSettings.claude.appPath', 'Claude 启动路径');
      case 'github_copilot':
        return t('quickSettings.githubCopilot.appPath', 'VS Code 路径');
      case 'windsurf':
        return t('quickSettings.windsurf.appPath', 'Devin 路径');
      case 'kiro':
        return t('quickSettings.kiro.appPath', 'Kiro 路径');
      case 'cursor':
        return t('quickSettings.cursor.appPath', 'Cursor 路径');
      case 'grok':
        return t('quickSettings.grok.appPath', 'Grok CLI 路径');
      case 'codebuddy':
        return t('quickSettings.codebuddy.appPath', 'CodeBuddy 路径');
      case 'codebuddy_cn':
        return t('quickSettings.codebuddyCn.appPath', 'CodeBuddy CN 路径');
      case 'qoder':
        return t('appPath.missing.pathLabel', { app: t('qoder.clientTarget.ide') });
      case 'qoder_cn':
        return t('settings.general.qoderCnAppPath', 'Qoder CN 启动路径');
      case 'zcode':
        return t('quickSettings.zcode.appPath', 'ZCode 启动路径');
      case 't3code':
        return t('settings.general.t3codeAppPath');
      case 'orca':
        return t('settings.general.orcaAppPath');
      case 'trae':
        return t('quickSettings.trae.appPath', 'Trae 路径');
      case 'trae_solo':
        return t('quickSettings.traeSolo.appPath', 'TraeWork 路径');
      case 'trae_cn':
        return t('quickSettings.traeCn.appPath', 'Trae CN 路径');
      case 'trae_solo_cn':
        return t('quickSettings.traeSoloCn.appPath', 'TraeWork CN 路径');
      case 'workbuddy':
        return t('settings.general.workbuddyAppPath');
      case 'minimaxcode':
        return t('quickSettings.minimaxCode.appPath', 'MiniMax Code 路径');
      case 'zed':
        return t('quickSettings.zed.appPath', 'Zed 路径');
    }
  };

  const getAppTarget = (): AppPathTarget | undefined => {
    switch (type) {
      case 'antigravity':
        return antigravityAppPathTarget(antigravityPathTarget);
      case 'codex':
        return 'codex';
      case 'claude':
        return 'claude';
      case 'github_copilot':
        return 'vscode';
      case 'windsurf':
        return 'windsurf';
      case 'kiro':
        return 'kiro';
      case 'cursor':
        return 'cursor';
      case 'grok':
      case 'workbuddy_ai':
        return undefined;
      case 'codebuddy':
        return 'codebuddy';
      case 'codebuddy_cn':
        return 'codebuddy_cn';
      case 'qoder':
        return 'qoder';
      case 'qoder_cn':
        return 'qoder_cn';
      case 'zcode':
        return 'zcode';
      case 't3code':
        return 't3code';
      case 'orca':
        return 'orca';
      case 'trae':
        return 'trae';
      case 'trae_solo':
        return 'trae_solo';
      case 'trae_cn':
        return 'trae_cn';
      case 'trae_solo_cn':
        return 'trae_solo_cn';
      case 'workbuddy':
        return 'workbuddy';
      case 'minimaxcode':
        return 'minimaxcode';
      case 'zed':
        return 'zed';
    }
  };

  const appTarget = getAppTarget();

  const workbuddySessionSharing = type === 'workbuddy_ai'
    ? {
      key: 'workbuddy_ai_share_sessions_on_switch',
      label: 'settings.general.workbuddyAiShareSessionsOnSwitch',
      description: 'settings.general.workbuddyAiShareSessionsOnSwitchDesc',
      defaultEnabled: true,
    } as const
    : {
      key: 'workbuddy_share_sessions_on_switch',
      label: 'settings.general.workbuddyShareSessionsOnSwitch',
      description: 'settings.general.workbuddyShareSessionsOnSwitchDesc',
      defaultEnabled: false,
    } as const;

  const checkingWakeup = type === 'antigravity' && resetWakeup === null;
  const hasActiveResetWakeup = type === 'antigravity' && resetWakeup === true;
  const refreshValue = normalizeAntigravityRefreshMinutes(
    config ? (config[getRefreshKey()] as number) : 10,
    hasActiveResetWakeup,
  );
  const isPreset = refreshPresets.includes(String(refreshValue));
  const showRefreshInput = refreshEditing;
  const currentAccountRefreshPlatform = getCurrentAccountRefreshPlatformForType(type);
  const currentAccountRefreshValue = currentAccountRefreshPlatform
    ? (currentAccountRefreshMap[currentAccountRefreshPlatform] ?? 1)
    : 1;
  const isCurrentAccountRefreshAllowed = refreshValue > 0;
  const currentAccountRefreshDisplayValue = isCurrentAccountRefreshAllowed
    ? String(currentAccountRefreshValue)
    : '-1';
  const isCurrentAccountRefreshPreset = CURRENT_ACCOUNT_REFRESH_PRESETS.includes(
    String(currentAccountRefreshValue),
  );
  const showCurrentAccountRefreshInput = currentAccountRefreshEditing && isCurrentAccountRefreshAllowed;

  const isThresholdPreset = config ? thresholdPresets.includes(String(config.auto_switch_threshold)) : true;
  const showThresholdInput = thresholdEditing;
  const creditsAutoSwitchEnabled = config?.auto_switch_credits_enabled ?? false;
  const creditsAutoSwitchThresholdValue = config ? Number(config.auto_switch_credits_threshold) : 5;
  const isCreditsThresholdPreset = creditsThresholdPresets.includes(
    String(creditsAutoSwitchThresholdValue),
  );
  const showCreditsThresholdInput = creditsThresholdEditing;
  const autoSwitchScopeMode = config?.auto_switch_scope_mode === 'selected_groups'
    ? 'selected_groups'
    : 'any_group';
  const autoSwitchSelectedGroupIds = config?.auto_switch_selected_group_ids ?? [];
  const validAutoSwitchGroupIdSet = new Set(autoSwitchDisplayGroups.map((group) => group.id));
  const normalizedAutoSwitchSelectedGroupIds = autoSwitchSelectedGroupIds.filter((groupId) =>
    validAutoSwitchGroupIdSet.has(groupId)
  );
  const quotaAlertEnabledKey = getQuotaAlertEnabledKeyForType(type);
  const quotaAlertThresholdKey = getQuotaAlertThresholdKeyForType(type);
  const quotaAlertEnabledValue = config ? Boolean(config[quotaAlertEnabledKey]) : false;
  const quotaAlertThresholdValue = config ? Number(config[quotaAlertThresholdKey]) : 20;
  const isQuotaAlertThresholdPreset = thresholdPresets.includes(String(quotaAlertThresholdValue));
  const showQuotaAlertThresholdInput = quotaAlertThresholdEditing;
  const codexAutoSwitchPrimaryThresholdValue = config
    ? Number(config.codex_auto_switch_primary_threshold)
    : 20;
  const codexAutoSwitchSecondaryThresholdValue = config
    ? Number(config.codex_auto_switch_secondary_threshold)
    : 20;
  const agWindowThresholdsEnabled = config?.auto_switch_window_thresholds_enabled ?? false;
  const agFiveHourThresholdValue = Number(config?.auto_switch_five_hour_threshold ?? 5);
  const agWeeklyThresholdValue = Number(config?.auto_switch_weekly_threshold ?? 5);
  const codexQuotaAlertPrimaryThresholdValue = config
    ? Number(config.codex_quota_alert_primary_threshold)
    : 20;
  const codexQuotaAlertSecondaryThresholdValue = config
    ? Number(config.codex_quota_alert_secondary_threshold)
    : 20;
  const autoSwitchAccountScopeMode = normalizeAutoSwitchAccountScopeMode(
    config?.auto_switch_account_scope_mode,
  );
  const autoSwitchSelectedAccountIds = config?.auto_switch_selected_account_ids ?? [];
  const codexAutoSwitchAccountScopeMode = normalizeAutoSwitchAccountScopeMode(
    config?.codex_auto_switch_account_scope_mode,
  );
  const codexAutoSwitchSelectedAccountIds = config?.codex_auto_switch_selected_account_ids ?? [];

  // Drop stale selected-ID lists when scope is "all accounts" (runtime already ignores them).
  useEffect(() => {
    if (!config) return;
    if (
      type === 'codex' &&
      codexAutoSwitchAccountScopeMode === AUTO_SWITCH_SCOPE_ALL_ACCOUNTS &&
      codexAutoSwitchSelectedAccountIds.length > 0
    ) {
      void saveConfig({ codex_auto_switch_selected_account_ids: [] });
      return;
    }
    if (
      type === 'antigravity' &&
      autoSwitchAccountScopeMode === AUTO_SWITCH_SCOPE_ALL_ACCOUNTS &&
      autoSwitchSelectedAccountIds.length > 0
    ) {
      void saveConfig({ auto_switch_selected_account_ids: [] });
    }
  }, [
    autoSwitchAccountScopeMode,
    autoSwitchSelectedAccountIds.length,
    codexAutoSwitchAccountScopeMode,
    codexAutoSwitchSelectedAccountIds.length,
    config,
    saveConfig,
    type,
  ]);

  const handleRefreshSelectChange = (val: string) => {
    if (checkingWakeup || !isAntigravityRefreshOptionAllowed(val, hasActiveResetWakeup)) {
      return;
    }
    if (val === 'custom') {
      setCustomRefresh(String(refreshValue > 0 ? refreshValue : 1));
      setRefreshEditing(true);
    } else {
      setCustomRefresh('');
      setRefreshEditing(false);
      saveConfig({ [getRefreshKey()]: parseInt(val, 10) });
    }
  };

  const handleCustomRefreshApply = () => {
    if (checkingWakeup || hasActiveResetWakeup) return;
    const parsed = parseInt(customRefresh, 10);
    if (!isNaN(parsed) && parsed >= 1) {
      saveConfig({ [getRefreshKey()]: type === 'workbuddy' ? Math.min(parsed, refreshLimit(type)) : parsed });
      setCustomRefresh('');
      setRefreshEditing(false);
      return;
    }
    setCustomRefresh('');
    setRefreshEditing(false);
  };

  useEffect(() => {
    const reload = () => setCurrentAccountRefreshMap(loadCurrentAccountRefreshMinutesMap());
    window.addEventListener(CURRENT_ACCOUNT_REFRESH_PREFERENCES_CHANGED_EVENT, reload);
    reload();
    return () => window.removeEventListener(CURRENT_ACCOUNT_REFRESH_PREFERENCES_CHANGED_EVENT, reload);
  }, []);

  const saveCurrentAccountRefresh = (minutes: number) => {
    if (!currentAccountRefreshPlatform) return;
    saveCurrentAccountRefreshMinutesMap({
      ...loadCurrentAccountRefreshMinutesMap(),
      [currentAccountRefreshPlatform]: minutes,
    });
  };

  const handleCurrentAccountRefreshSelectChange = (value: string) => {
    if (!isCurrentAccountRefreshAllowed) {
      setCurrentAccountCustomRefresh('');
      setCurrentAccountRefreshEditing(false);
      return;
    }
    if (value === 'custom') {
      setCurrentAccountCustomRefresh(String(currentAccountRefreshValue || 1));
      setCurrentAccountRefreshEditing(true);
      return;
    }
    const parsed = parseInt(value, 10);
    if (!isNaN(parsed) && parsed >= 1) {
      saveCurrentAccountRefresh(Math.min(parsed, refreshLimit(currentAccountRefreshPlatform)));
    }
    setCurrentAccountCustomRefresh('');
    setCurrentAccountRefreshEditing(false);
  };

  const handleCurrentAccountCustomRefreshApply = () => {
    if (!isCurrentAccountRefreshAllowed) {
      setCurrentAccountCustomRefresh('');
      setCurrentAccountRefreshEditing(false);
      return;
    }
    const parsed = parseInt(currentAccountCustomRefresh, 10);
    if (!isNaN(parsed) && parsed >= 1) {
      saveCurrentAccountRefresh(parsed);
      setCurrentAccountCustomRefresh('');
      setCurrentAccountRefreshEditing(false);
      return;
    }
    setCurrentAccountCustomRefresh('');
    setCurrentAccountRefreshEditing(false);
  };

  const handleThresholdSelectChange = (val: string) => {
    if (val === 'custom') {
      setCustomThreshold(String(config?.auto_switch_threshold ?? 20));
      setThresholdEditing(true);
    } else {
      setCustomThreshold('');
      setThresholdEditing(false);
      saveConfig({ auto_switch_threshold: parseInt(val, 10) });
    }
  };

  const handleCustomThresholdApply = () => {
    const parsed = parseInt(customThreshold, 10);
    if (!isNaN(parsed) && parsed >= 0 && parsed <= 100) {
      saveConfig({ auto_switch_threshold: parsed });
      setCustomThreshold('');
      setThresholdEditing(false);
      return;
    }
    setCustomThreshold('');
    setThresholdEditing(false);
  };

  const handleCreditsThresholdSelectChange = (val: string) => {
    if (val === 'custom') {
      setCustomCreditsThreshold(String(creditsAutoSwitchThresholdValue));
      setCreditsThresholdEditing(true);
      return;
    }
    setCustomCreditsThreshold('');
    setCreditsThresholdEditing(false);
    saveConfig({ auto_switch_credits_threshold: parseInt(val, 10) });
  };

  const handleCustomCreditsThresholdApply = () => {
    const parsed = parseInt(customCreditsThreshold, 10);
    if (!isNaN(parsed) && parsed >= 0) {
      saveConfig({ auto_switch_credits_threshold: parsed });
      setCustomCreditsThreshold('');
      setCreditsThresholdEditing(false);
      return;
    }
    setCustomCreditsThreshold('');
    setCreditsThresholdEditing(false);
  };

  const handleAutoSwitchScopeModeChange = (value: string) => {
    if (value !== 'selected_groups') {
      saveConfig({ auto_switch_scope_mode: 'any_group' });
      return;
    }
    const nextSelected = normalizedAutoSwitchSelectedGroupIds.length > 0
      ? normalizedAutoSwitchSelectedGroupIds
      : autoSwitchDisplayGroups.map((group) => group.id);
    saveConfig({
      auto_switch_scope_mode: 'selected_groups',
      auto_switch_selected_group_ids: nextSelected,
    });
  };

  const handleAutoSwitchGroupToggle = (groupId: string) => {
    const selected = new Set(normalizedAutoSwitchSelectedGroupIds);
    if (selected.has(groupId)) {
      if (selected.size === 1) {
        return;
      }
      selected.delete(groupId);
    } else {
      selected.add(groupId);
    }
    saveConfig({ auto_switch_selected_group_ids: [...selected] });
  };

  const handleQuotaAlertThresholdSelectChange = (val: string) => {
    if (val === 'custom') {
      setQuotaAlertCustomThreshold(String(quotaAlertThresholdValue));
      setQuotaAlertThresholdEditing(true);
    } else {
      setQuotaAlertCustomThreshold('');
      setQuotaAlertThresholdEditing(false);
      saveConfig({ [quotaAlertThresholdKey]: parseInt(val, 10) } as Partial<GeneralConfig>);
    }
  };

  const handleQuotaAlertCustomThresholdApply = () => {
    const parsed = parseInt(quotaAlertCustomThreshold, 10);
    if (!isNaN(parsed) && parsed >= 0 && parsed <= 100) {
      saveConfig({ [quotaAlertThresholdKey]: parsed } as Partial<GeneralConfig>);
      setQuotaAlertCustomThreshold('');
      setQuotaAlertThresholdEditing(false);
      return;
    }
    setQuotaAlertCustomThreshold('');
    setQuotaAlertThresholdEditing(false);
  };

  const handleCodexWindowThresholdInputChange = (
    rawValue: string,
    setCustomValue: (value: string) => void,
  ) => {
    setCustomValue(rawValue.replace(/[^\d]/g, '').slice(0, 3));
  };

  const handleCodexWindowCustomThresholdApply = (
    customValue: string,
    setCustomValue: (value: string) => void,
    key: CodexWindowThresholdKey,
    fallbackValue: number,
  ) => {
    const parsed = parseInt(customValue, 10);
    if (!isNaN(parsed) && parsed >= 0 && parsed <= 100) {
      saveConfig({ [key]: parsed } as Partial<GeneralConfig>);
      setCustomValue(String(parsed));
      return;
    }
    setCustomValue(String(fallbackValue));
  };

  /** 共用的配额预警 enable + threshold 控件 */
  const renderQuotaAlertControls = () => {
    const isCodexAlert = type === 'codex';
    const isGrokAlert = type === 'grok';
    return (
      <>
        <div className="qs-row" style={{ marginTop: type === 'antigravity' ? 10 : 0 }}>
          <div className="qs-row-label">
            <span>{t('quickSettings.quotaAlert.enable', '超额预警')}</span>
          </div>
          <div className="qs-row-control">
            <label className="qs-switch">
              <input
                type="checkbox"
                checked={quotaAlertEnabledValue}
                onChange={(e) =>
                  saveConfig({ [quotaAlertEnabledKey]: e.target.checked } as Partial<GeneralConfig>)
                }
              />
              <span className="qs-switch-slider"></span>
            </label>
          </div>
        </div>

        {quotaAlertEnabledValue && (
          <div className="qs-field-group" style={{ animation: 'qsFadeUp 0.2s ease both' }}>
            {isCodexAlert ? (
              <>
                <div className="qs-row">
                  <div className="qs-row-label">
                    <span>
                      {t('codex.thresholds.shortCycle')} {t('quickSettings.quotaAlert.threshold', '预警阈值')}
                    </span>
                  </div>
                  <div className="qs-row-control">
                    <div className="qs-inline-input">
                      <input
                        type="number"
                        min={0}
                        max={100}
                        className="qs-select qs-select--input-mode qs-select--with-unit"
                        value={codexQuotaAlertPrimaryCustomThreshold}
                        placeholder={t('quickSettings.inputPercent', '输入百分比')}
                        onChange={(e) =>
                          handleCodexWindowThresholdInputChange(
                            e.target.value,
                            setCodexQuotaAlertPrimaryCustomThreshold,
                          )
                        }
                        onBlur={() =>
                          handleCodexWindowCustomThresholdApply(
                            codexQuotaAlertPrimaryCustomThreshold,
                            setCodexQuotaAlertPrimaryCustomThreshold,
                            'codex_quota_alert_primary_threshold',
                            codexQuotaAlertPrimaryThresholdValue,
                          )
                        }
                        onKeyDown={(e) => {
                          if (e.key === 'Enter') {
                            e.preventDefault();
                            handleCodexWindowCustomThresholdApply(
                              codexQuotaAlertPrimaryCustomThreshold,
                              setCodexQuotaAlertPrimaryCustomThreshold,
                              'codex_quota_alert_primary_threshold',
                              codexQuotaAlertPrimaryThresholdValue,
                            );
                          }
                        }}
                      />
                      <span className="qs-input-unit">%</span>
                    </div>
                  </div>
                </div>

                <div className="qs-hint" style={{ marginTop: 0, marginBottom: 4 }}>
                  {t('quickSettings.codexWindow.orDivider')}
                </div>

                <div className="qs-row">
                  <div className="qs-row-label">
                    <span>
                      {t('codex.thresholds.weekly')} {t('quickSettings.quotaAlert.threshold', '预警阈值')}
                    </span>
                  </div>
                  <div className="qs-row-control">
                    <div className="qs-inline-input">
                      <input
                        type="number"
                        min={0}
                        max={100}
                        className="qs-select qs-select--input-mode qs-select--with-unit"
                        value={codexQuotaAlertSecondaryCustomThreshold}
                        placeholder={t('quickSettings.inputPercent', '输入百分比')}
                        onChange={(e) =>
                          handleCodexWindowThresholdInputChange(
                            e.target.value,
                            setCodexQuotaAlertSecondaryCustomThreshold,
                          )
                        }
                        onBlur={() =>
                          handleCodexWindowCustomThresholdApply(
                            codexQuotaAlertSecondaryCustomThreshold,
                            setCodexQuotaAlertSecondaryCustomThreshold,
                            'codex_quota_alert_secondary_threshold',
                            codexQuotaAlertSecondaryThresholdValue,
                          )
                        }
                        onKeyDown={(e) => {
                          if (e.key === 'Enter') {
                            e.preventDefault();
                            handleCodexWindowCustomThresholdApply(
                              codexQuotaAlertSecondaryCustomThreshold,
                              setCodexQuotaAlertSecondaryCustomThreshold,
                              'codex_quota_alert_secondary_threshold',
                              codexQuotaAlertSecondaryThresholdValue,
                            );
                          }
                        }}
                      />
                      <span className="qs-input-unit">%</span>
                    </div>
                  </div>
                </div>
              </>
            ) : (
              <div className="qs-row">
                <div className="qs-row-label">
                  <span>{t('quickSettings.quotaAlert.threshold', '预警阈值')}</span>
                </div>
                <div className="qs-row-control">
                  {showQuotaAlertThresholdInput ? (
                    <div className="qs-inline-input">
                      <input
                        type="number"
                        min={0}
                        max={100}
                        className="qs-select qs-select--input-mode qs-select--with-unit"
                        value={quotaAlertCustomThreshold}
                        placeholder={t('quickSettings.inputPercent', '输入百分比')}
                        onChange={(e) => setQuotaAlertCustomThreshold(e.target.value.replace(/[^\d]/g, ''))}
                        onBlur={handleQuotaAlertCustomThresholdApply}
                        onKeyDown={(e) => {
                          if (e.key === 'Enter') {
                            e.preventDefault();
                            handleQuotaAlertCustomThresholdApply();
                          }
                        }}
                      />
                      <span className="qs-input-unit">%</span>
                    </div>
                  ) : (
                    <SingleSelectDropdown
                      className="qs-dropdown"
                      value={String(quotaAlertThresholdValue)}
                      ariaLabel={t('quickSettings.quotaAlert.threshold', '预警阈值')}
                      options={[
                        ...(!isQuotaAlertThresholdPreset
                          ? [{ value: String(quotaAlertThresholdValue), label: `${quotaAlertThresholdValue}%` }]
                          : []),
                        { value: '0', label: '0%' },
                        { value: '20', label: '20%' },
                        { value: '40', label: '40%' },
                        { value: '60', label: '60%' },
                        { value: 'custom', label: t('quickSettings.customInput', '自定义') },
                      ]}
                      onChange={handleQuotaAlertThresholdSelectChange}
                    />
                  )}
                </div>
              </div>
            )}
            <div className="qs-hint" style={{ marginTop: 6 }}>
              {isGrokAlert
                ? t(
                    'grok.quotaAlert.hint',
                    '当当前账号任意配额项低于阈值时，发送原生通知并在页面提示快捷切号。',
                  )
                : t(
                    'quickSettings.quotaAlert.hint',
                    '当当前账号任意模型配额低于阈值时，发送原生通知并在页面提示快捷切号。',
                  )}
              {isCodexAlert && (
                <>
                  <div>
                    {t('codex.thresholds.windowHint')}
                  </div>
                  <div>
                    {t('codex.thresholds.rule', {
                      shortCycle: codexQuotaAlertPrimaryThresholdValue,
                      weekly: codexQuotaAlertSecondaryThresholdValue,
                    })}
                  </div>
                </>
              )}
            </div>
          </div>
        )}
      </>
    );
  };

  const handleCodexCodeReviewQuotaToggle = (checked: boolean) => {
    setCodexShowCodeReviewQuota(checked);
    persistCodexCodeReviewQuotaVisible(checked);
  };

  const handleCodexAdditionalQuotaToggle = (checked: boolean) => {
    setCodexShowAdditionalQuota(checked);
    persistCodexAdditionalQuotaVisible(checked);
  };

  const handleCodexPlanBadgeStyleChange = (style: CodexPlanBadgeStyle) => {
    setCodexPlanBadgeStyle(style);
    persistCodexPlanBadgeStyle(style);
  };

  const proxyPlatform = getPlatformProxyId(type);
  const overlayContent = isOpen ? (
    <div className="qs-overlay">
      <div className={`qs-modal qs-modal--${type}`} ref={modalRef}>
        <div className="qs-header">
          <span className="qs-title">{getTitle()}</span>
          <button className="qs-close" onClick={() => setIsOpen(false)} aria-label={t('common.close')}>
            <X size={16} />
          </button>
        </div>

        {/* 错误提示 */}
        {error && (
          <div className="qs-error">
            {error}
            <button className="qs-error-close" onClick={() => setError(null)} aria-label={t('common.close')}>
              <X size={12} />
            </button>
          </div>
        )}

        {!config && !error && (
          <div className="qs-loading" role="status" aria-live="polite">
            <span className="loading-spinner" aria-hidden="true" />
            <span>{t('common.loading', '加载中...')}</span>
          </div>
        )}

        {config && (
          <div className="qs-body">
            {proxyPlatform && (
              <div className="qs-section">
                <div className="qs-section-header">
                  <span>{t('proxyManagement.platformProxy')}</span>
                </div>
                <PlatformProxySettings key={proxyPlatform} platform={proxyPlatform} />
              </div>
            )}
            {type === 'grok' && (
              <div className="qs-section">
                <div className="qs-row">
                  <div className="qs-row-label">
                    <span>
                      {t(
                        'quickSettings.grok.syncOfficialAuthOnSwitch',
                        '切号同步官方登录',
                      )}
                    </span>
                  </div>
                  <div className="qs-row-control">
                    <label className="qs-switch">
                      <input
                        type="checkbox"
                        checked={config.grok_sync_official_auth_on_switch}
                        onChange={(event) =>
                          saveConfig({
                            grok_sync_official_auth_on_switch: event.target.checked,
                          })
                        }
                      />
                      <span className="qs-switch-slider"></span>
                    </label>
                  </div>
                </div>
                <div className="qs-hint">
                  {t(
                    'quickSettings.grok.syncOfficialAuthOnSwitchDesc',
                    '开启后，默认实例切换 OAuth 账号会写入官方 ~/.grok/auth.json；关闭时使用独立 GROK_HOME。API Key 和多开实例不改写官方登录。',
                  )}
                </div>
                <div className="qs-row" style={{ marginTop: 8 }}>
                  <div className="qs-row-label">
                    <span>
                      {t(
                        'settings.general.grokOpencodeAuthOverwrite',
                        '切换 Grok 时覆盖 OpenCode 登录信息',
                      )}
                    </span>
                  </div>
                  <div className="qs-row-control">
                    <label className="qs-switch">
                      <input
                        type="checkbox"
                        checked={Boolean(config.grok_opencode_auth_overwrite_on_switch)}
                        onChange={(event) =>
                          saveConfig(
                            event.target.checked
                              ? { grok_opencode_auth_overwrite_on_switch: true }
                              : {
                                  grok_opencode_auth_overwrite_on_switch: false,
                                  grok_opencode_sync_on_switch: false,
                                },
                          )
                        }
                      />
                      <span className="qs-switch-slider"></span>
                    </label>
                  </div>
                </div>
                <div className="qs-row">
                  <div className="qs-row-label">
                    <span>
                      {t(
                        'settings.general.grokOpencodeRestart',
                        '切换 Grok 时自动重启 OpenCode',
                      )}
                    </span>
                  </div>
                  <div className="qs-row-control">
                    <label className="qs-switch">
                      <input
                        type="checkbox"
                        checked={Boolean(config.grok_opencode_sync_on_switch)}
                        disabled={!config.grok_opencode_auth_overwrite_on_switch}
                        onChange={(event) =>
                          saveConfig({ grok_opencode_sync_on_switch: event.target.checked })
                        }
                      />
                      <span className="qs-switch-slider"></span>
                    </label>
                  </div>
                </div>
              </div>
            )}
            {type === 'codex' && config && (
              <div className="qs-section">
                <CodexRefreshPlanScopeControl value={config.codex_auto_refresh_plan_types}
                  onChange={(value) => void saveConfig({ codex_auto_refresh_plan_types: value })} />
                <CodexRequestPayloadSetting />
                <CodexProxyDirectHosts />
                <CodexAppEnhancementSettings variant="quick" onError={setError} />
              </div>
            )}
            {type === 'codex' && (
              <div className="qs-section">
                <div className="qs-row">
                  <div className="qs-row-label">
                    <FolderOpen size={15} />
                    <span>
                      {t(
                        'settings.general.codexLocalAccessEntryVisible',
                        '显示 API 服务入口',
                      )}
                    </span>
                  </div>
                  <div className="qs-row-control">
                    <label className="qs-switch">
                      <input
                        type="checkbox"
                        checked={config.codex_local_access_entry_visible}
                        onChange={(e) =>
                          saveConfig({ codex_local_access_entry_visible: e.target.checked })
                        }
                      />
                      <span className="qs-switch-slider"></span>
                    </label>
                  </div>
                </div>
                <div className="qs-hint">
                  {t(
                    'settings.general.codexLocalAccessEntryVisibleDesc',
                    '仅控制 Codex 总览中的 API 服务入口显示，不会停止本地 API 服务；关闭后可在这里重新打开。',
                  )}
                </div>
                <div className="qs-row" style={{ marginTop: 8 }}>
                  <div className="qs-row-label">
                    <Gauge size={15} />
                    <span>
                      {t('settings.general.codexAppUiInjection')}
                    </span>
                  </div>
                  <div className="qs-row-control">
                    <label className="qs-switch">
                      <input
                        type="checkbox"
                        checked={Boolean(config.codex_app_ui_injection_enabled)}
                        onChange={(event) =>
                          saveConfig({
                            codex_app_ui_injection_enabled: event.target.checked,
                          })
                        }
                      />
                      <span className="qs-switch-slider"></span>
                    </label>
                  </div>
                </div>
                <div className="qs-hint">
                  {t('settings.general.codexAppUiInjectionDesc')}
                </div>
                <div className="qs-row" style={{ marginTop: 8 }}>
                  <div className="qs-row-label">
                    <span>{t('settings.general.codexOAuthAppVersion', 'OAuth 客户端版本')}</span>
                  </div>
                  <div className="qs-row-control">
                    <input
                      type="text"
                      className="qs-path-input"
                      value={config.codex_oauth_app_version || ''}
                      placeholder={t('settings.general.codexOAuthAppVersionPlaceholder', {
                        defaultValue: '留空使用 {{version}}',
                        version: remoteCodexOAuthAppVersion || '26.820.60940',
                      })}
                      onChange={(event) =>
                        saveConfig({ codex_oauth_app_version: event.target.value })
                      }
                    />
                  </div>
                </div>
                <div className="qs-hint">
                  {t('settings.general.codexOAuthAppVersionDesc', {
                    defaultValue: '留空跟随远端默认值 {{version}}；填写后仅覆盖 OAuth 授权链接中的版本字段。',
                    version: remoteCodexOAuthAppVersion || '26.820.60940',
                  })}
                </div>
                <div className="qs-codex-experimental-model">
                  <div className="qs-row qs-row--top">
                    <div className="qs-row-label">
                      <Zap size={15} />
                      <span>{t('codex.modelManagement.title')}</span>
                    </div>
                    <div className="qs-row-control">
                      <button
                        type="button"
                        className={`btn btn-sm ${
                          codexModelManagementConfig?.experimental_model_catalog_enabled
                            ? 'btn-outline'
                            : 'btn-primary'
                        }`}
                        onClick={() => void toggleCodexModelManagement()}
                        disabled={
                          codexModelManagementLoading ||
                          codexModelManagementSaving ||
                          !codexModelManagementConfig ||
                          (!codexModelManagementConfig.experimental_model_catalog_enabled &&
                            !codexModelManagementConfig.experimental_model_catalog_available)
                        }
                      >
                        {codexModelManagementSaving
                          ? t('common.saving')
                          : codexModelManagementConfig?.experimental_model_catalog_enabled
                            ? t('codex.modelManagement.disable')
                            : t('codex.modelManagement.enable')}
                      </button>
                    </div>
                  </div>
                  <div className="qs-hint">
                    {codexModelManagementConfig?.experimental_model_catalog_enabled
                      ? t('codex.modelManagement.enabledDescription')
                      : t('codex.modelManagement.disabledDescription')}
                  </div>
                  {!codexModelManagementConfig?.experimental_model_catalog_enabled &&
                    codexModelManagementConfig?.experimental_model_catalog_unavailable_reason ===
                      'catalog_conflict' && (
                      <div className="qs-codex-quick-status error">
                        {t('codex.experimentalModelCatalog.unavailable.catalogConflict')}
                      </div>
                    )}
                  {codexModelManagementConfig?.experimental_model_catalog_enabled && (
                    <>
                      <CodexExperimentalModelEditor
                        models={codexModelManagementModels}
                        defaultModelId={codexModelManagementDefaultModelId}
                        mode="summary"
                        onChange={(models) => {
                          setCodexModelManagementModels(models);
                          setCodexModelManagementError(null);
                          setCodexModelManagementNotice(null);
                        }}
                        onDefaultModelChange={(modelId) => {
                          setCodexModelManagementDefaultModelId(modelId);
                          setCodexModelManagementError(null);
                          setCodexModelManagementNotice(null);
                        }}
                        onValidationChange={setCodexModelManagementModelsError}
                        disabled={codexModelManagementSaving}
                      />
                      <div className="qs-codex-model-management-actions">
                        <button
                          type="button"
                          className="btn btn-primary btn-sm"
                          onClick={() => void saveCodexManagedModels()}
                          disabled={
                            codexModelManagementSaving ||
                            Boolean(codexModelManagementModelsError)
                          }
                        >
                          {codexModelManagementSaving
                            ? t('common.saving')
                            : t('common.save')}
                        </button>
                      </div>
                    </>
                  )}
                  {codexModelManagementError && (
                    <div className="qs-codex-quick-status error">
                      {codexModelManagementError}
                    </div>
                  )}
                  {codexModelManagementNotice && (
                    <div className="qs-codex-quick-status success">
                      {codexModelManagementNotice}
                    </div>
                  )}
                </div>
                {isWindows && (
                  <>
                    <div className="qs-row" style={{ marginTop: 8 }}>
                      <div className="qs-row-label">
                        <Terminal size={15} />
                        <span>{t('settings.general.codexSyncWsl', '同步 Codex 到 WSL')}</span>
                      </div>
                      <div className="qs-row-control">
                        <label className="qs-switch">
                          <input
                            type="checkbox"
                            checked={config.codex_sync_wsl}
                            onChange={(e) =>
                              saveConfig({ codex_sync_wsl: e.target.checked })
                            }
                          />
                          <span className="qs-switch-slider"></span>
                        </label>
                      </div>
                    </div>
                    <div className="qs-hint">
                      {t(
                        'settings.general.codexSyncWslDesc',
                        '切换默认 Codex 账号后，同时写入 WSL 的 Codex 配置目录。',
                      )}
                    </div>
                    {config.codex_sync_wsl && (
                      <div className="qs-path-control" style={{ marginTop: 8 }}>
                        <input
                          type="text"
                          className="qs-path-input"
                          value={config.codex_wsl_config_dir}
                          placeholder={t(
                            'settings.general.codexWslConfigDirPlaceholder',
                            '\\\\wsl.localhost\\Ubuntu-24.04\\home\\user\\.codex',
                          )}
                          onChange={(e) =>
                            saveConfig({ codex_wsl_config_dir: e.target.value })
                          }
                        />
                      </div>
                    )}
                  </>
                )}
                <CodexSshSyncSettingsControl variant="quick" />
                <CodexContextManagementControl variant="quick" active={isOpen && type === 'codex'} />
                <div className="qs-row" style={{ marginTop: 8 }}>
                  <div className="qs-row-label">
                    <Wallet size={15} />
                    <span>
                      {t(
                        'settings.general.codexHideRelayQuota',
                        '余额开关',
                      )}
                    </span>
                  </div>
                  <div className="qs-row-control">
                    <label className="qs-switch">
                      <input
                        type="checkbox"
                        checked={!config.codex_hide_relay_quota}
                        onChange={(e) =>
                          saveConfig({
                            codex_hide_relay_quota: !e.target.checked,
                          })
                        }
                      />
                      <span className="qs-switch-slider"></span>
                    </label>
                  </div>
                </div>
                <div className="qs-hint">
                  {t(
                    'settings.general.codexHideRelayQuotaDesc',
                    '关闭后，隐藏 Codex 中转站余额，并停止自动和手动余额查询。',
                  )}
                </div>
              </div>
            )}

            {type === 't3code' && (
              <div className="qs-section">
                <div className="qs-section-header">
                  <Settings size={15} />
                  <span>{t('t3code.nativeSettings.sectionTitle')}</span>
                </div>
                <T3codeNativeSettingsPanel compact />
              </div>
            )}
            {type === 'orca' && (
              <div className="qs-section">
                <div className="qs-section-header">
                  <Settings size={15} />
                  <span>{t('orca.nativeSettings.sectionTitle')}</span>
                </div>
                <OrcaNativeSettingsPanel compact />
              </div>
            )}
            {type !== 't3code' && type !== 'orca' && type !== 'workbuddy_ai' && <>
            {/* ─── Refresh Interval ─── */}
            <div className="qs-section">
              <div className="qs-section-header">
                <RefreshCw size={15} />
                <span>{getRefreshLabel()}</span>
              </div>
              <div className="qs-field-group">
                {showRefreshInput ? (
                  <div className="qs-inline-input">
                    <input
                      type="number"
                      min={1}
                      max={refreshLimit(type)}
                      className="qs-select qs-select--input-mode qs-select--with-unit"
                      value={customRefresh}
                      placeholder={t('quickSettings.inputMinutes', '输入分钟数')}
                      onChange={(e) => setCustomRefresh(e.target.value.replace(/[^\d]/g, ''))}
                      onBlur={handleCustomRefreshApply}
                      onKeyDown={(e) => {
                        if (e.key === 'Enter') {
                          e.preventDefault();
                          handleCustomRefreshApply();
                        }
                      }}
                    />
                    <span className="qs-input-unit">{t('settings.general.minutes')}</span>
                  </div>
                ) : (
                  <SingleSelectDropdown
                    className="qs-dropdown"
                    value={String(refreshValue)}
                    ariaLabel={getRefreshLabel()}
                    disabled={checkingWakeup}
                    options={[
                      ...(!isPreset
                        ? [{ value: String(refreshValue), label: `${refreshValue} ${t('settings.general.minutes')}` }]
                        : []),
                      { value: '-1', label: t('settings.general.autoRefreshDisabled') },
                      { value: '2', label: `2 ${t('settings.general.minutes')}` },
                      { value: '5', label: `5 ${t('settings.general.minutes')}` },
                      { value: '10', label: `10 ${t('settings.general.minutes')}` },
                      { value: '15', label: `15 ${t('settings.general.minutes')}` },
                      { value: 'custom', label: t('quickSettings.customInput', '自定义') },
                    ].map((option) => ({
                      ...option,
                      disabled: !isAntigravityRefreshOptionAllowed(option.value, hasActiveResetWakeup),
                    }))}
                    onChange={handleRefreshSelectChange}
                  />
                )}
                {type === 'antigravity' && (
                  <div className="qs-hint">{t('settings.general.antigravityAutoRefreshDesc')}</div>
                )}
                {hasActiveResetWakeup && (
                  <div className="qs-hint">{t('wakeup.format.quotaReset')} · {t('wakeup.statusEnabled')}</div>
                )}
              </div>
            </div>

            <div className="qs-section">
              <div className="qs-section-header">
                <RefreshCw size={15} />
                <span>{t('settings.general.currentAccountRefreshTitle')}</span>
              </div>
              <div className="qs-field-group">
                {showCurrentAccountRefreshInput ? (
                  <div className="qs-inline-input">
                    <input
                      type="number"
                      min={1}
                      max={refreshLimit(type)}
                      className="qs-select qs-select--input-mode qs-select--with-unit"
                      value={currentAccountCustomRefresh}
                      placeholder={t('quickSettings.inputMinutes', '输入分钟数')}
                      onChange={(e) =>
                        setCurrentAccountCustomRefresh(e.target.value.replace(/[^\d]/g, ''))
                      }
                      onBlur={handleCurrentAccountCustomRefreshApply}
                      onKeyDown={(e) => {
                        if (e.key === 'Enter') {
                          e.preventDefault();
                          handleCurrentAccountCustomRefreshApply();
                        }
                      }}
                    />
                    <span className="qs-input-unit">{t('settings.general.minutes')}</span>
                  </div>
                ) : (
                  <SingleSelectDropdown
                    className="qs-dropdown"
                    value={currentAccountRefreshDisplayValue}
                    disabled={!isCurrentAccountRefreshAllowed}
                    ariaLabel={t('settings.general.currentAccountRefreshTitle')}
                    options={[
                      ...(!isCurrentAccountRefreshAllowed
                        ? [{ value: '-1', label: t('settings.general.autoRefreshDisabled') }]
                        : []),
                      ...(!isCurrentAccountRefreshPreset
                        ? [{ value: String(currentAccountRefreshValue), label: `${currentAccountRefreshValue} ${t('settings.general.minutes')}` }]
                        : []),
                      { value: '1', label: `1 ${t('settings.general.minutes')}` },
                      { value: '2', label: `2 ${t('settings.general.minutes')}` },
                      { value: '5', label: `5 ${t('settings.general.minutes')}` },
                      { value: '10', label: `10 ${t('settings.general.minutes')}` },
                      { value: '15', label: `15 ${t('settings.general.minutes')}` },
                      { value: 'custom', label: t('quickSettings.customInput', '自定义') },
                    ]}
                    onChange={handleCurrentAccountRefreshSelectChange}
                  />
                )}
                <div className="qs-hint" style={{ marginTop: 6 }}>
                  {t(resolveCurrentAccountRefreshDescription({
                    platform: currentAccountRefreshPlatform,
                    autoRefreshAvailable: isCurrentAccountRefreshAllowed,
                    quotaCapsuleSyncActive: antigravityQuotaCapsuleSyncActive,
                  }))}
                </div>
              </div>
            </div>

            <div className="qs-section">
              <div className="qs-section-header">
                <Settings size={15} />
                <span>{t('quickSettings.filterPersistence.title', '筛选记忆')}</span>
              </div>
              <div className="qs-row">
                <div className="qs-row-label">
                  <span>
                    {t(
                      'quickSettings.filterPersistence.enable',
                      '记住账号总览筛选（不含搜索）',
                    )}
                  </span>
                </div>
                <div className="qs-row-control">
                  <label className="qs-switch">
                    <input
                      type="checkbox"
                      checked={overviewFilterPersistenceEnabled}
                      onChange={(event) =>
                        handleOverviewFilterPersistenceToggle(event.target.checked)
                      }
                    />
                    <span className="qs-switch-slider"></span>
                  </label>
                </div>
              </div>
              <div className="qs-hint">
                {t(
                  'quickSettings.filterPersistence.hint',
                  '默认关闭。开启后会按平台记住筛选、标签和排序。',
                )}
              </div>
            </div>

            </>}

            {type === 'antigravity' && config && (
              <div className="qs-section">
                <div className="qs-row">
                  <div className="qs-row-label">
                    <span>
                      {t(
                        'settings.general.antigravityLaunchOnSwitch',
                        '切换时启动 Antigravity',
                      )}
                    </span>
                  </div>
                  <div className="qs-row-control">
                    <label className="qs-switch">
                      <input
                        type="checkbox"
                        checked={antigravityLaunchOnSwitch}
                        onChange={(event) =>
                          saveConfig({
                            antigravity_launch_on_switch: event.target.checked,
                          })
                        }
                      />
                      <span className="qs-switch-slider"></span>
                    </label>
                  </div>
                </div>
                <div className="qs-hint">
                  {t(
                    'antigravityLaunch.quickSwitchSetting',
                  )}
                </div>
                <AntigravitySshSyncSettingsControl variant="quick" />
                <AntigravityCommonSettingsVisibility variant="quick" />
                <AntigravityDesktopSettingsFields
                  settings={readAntigravityDesktopSettings(config)}
                  variant="quick"
                  onChange={updates => void saveConfig(updates)}
                />
                <div className="qs-hint">{t('antigravityLaunch.desktopSettingsHint')}</div>
              </div>
            )}

            {/* ─── App Path ─── */}
            {appTarget && (
              <div className="qs-section">
                {type !== 'codebuddy' && type !== 'codebuddy_cn' && type !== 'qoder' && type !== 'qoder_cn' && (
                  <div className="qs-section-header">
                    <FolderOpen size={15} />
                    <span>{getAppPathLabel()}</span>
                  </div>
                )}
                {type === 'codex' && config && (
                  <>
                    <div className="qs-row">
                      <div className="qs-row-label">
                        <span>
                          {t(
                            'settings.general.codexLaunchOnSwitch',
                            '切换 Codex 时自动启动 Codex App',
                          )}
                        </span>
                      </div>
                      <div className="qs-row-control">
                        <label className="qs-switch">
                          <input
                            type="checkbox"
                            checked={config.codex_launch_on_switch}
                            onChange={(event) =>
                              saveConfig({
                                codex_launch_on_switch: event.target.checked,
                              })
                            }
                          />
                          <span className="qs-switch-slider"></span>
                        </label>
                      </div>
                    </div>
                    <div className="qs-hint">
                      {t(
                        'settings.general.codexLaunchOnSwitchDesc',
                        '切换账号后自动启动或重启 Codex App',
                      )}
                    </div>
                    <CodexSessionSettings
                      variant="quick-settings"
                      isMacOS={isMacOS}
                      cliAutoRefresh={config.codex_cli_auto_refresh_on_switch}
                      sessionRepair={config.codex_automatic_session_repair}
                      onCliAutoRefreshChange={(enabled) => saveConfig({ codex_cli_auto_refresh_on_switch: enabled })}
                      onSessionRepairChange={(mode) => saveConfig({ codex_automatic_session_repair: mode })}
                    />
                    <div className="qs-row">
                      <div className="qs-row-label"><span>{t('settings.general.codexAutoRestoreTakeoverOnLaunch')}</span></div>
                      <div className="qs-row-control">
                        <label className="qs-switch">
                          <input type="checkbox" checked={config.codex_auto_restore_takeover_on_launch}
                            onChange={(event) => saveConfig({ codex_auto_restore_takeover_on_launch: event.target.checked })} />
                          <span className="qs-switch-slider"></span>
                        </label>
                      </div>
                    </div>
                    <div className="qs-hint">{t('settings.general.codexAutoRestoreTakeoverOnLaunchDesc')}</div>
                  </>
                )}
                {type === 'antigravity' && (
                  <AntigravityClientTabs
                    selected={antigravityPathTarget}
                    label={getAppPathLabel()}
                    disabled={pathDetecting}
                    onSelect={(target) => {
                      setPathClient(target);
                      setAppLaunchCandidates([]);
                      setError(null);
                    }}
                  />
                )}
                {type === 'antigravity' ? (
                  <>
                    <PlatformLaunchPathField key={antigravityPathTarget} target={antigravityAppPathTarget(antigravityPathTarget)} />
                    <PlatformLaunchPathField target="antigravity_cli" />
                  </>
                ) : type === 'codebuddy' || type === 'codebuddy_cn' ? (
                  <>
                    <PlatformLaunchPathField key={type} target={type} />
                    <PlatformLaunchPathField target="codebuddy_cli" />
                  </>
                ) : type === 'qoder' || type === 'qoder_cn' ? (
                  <QoderLaunchPathFields region={type === 'qoder_cn' ? 'cn' : 'global'} />
                ) : config && (
	                <div className="qs-path-control">
                  <input
                    type="text"
                    className="qs-path-input"
                    value={getAppPath()}
                    placeholder={
                      type === 'claude'
                        ? t(
                            'quickSettings.claude.appTargetPlaceholder',
                            'Claude.exe 路径或 shell:AppsFolder\\...',
                          )
                        : t('settings.general.codexAppPathPlaceholder', '默认路径')
                    }
                    onChange={(e) => {
                      setAppLaunchCandidates([]);
                      saveConfig({ [getAppPathKeyForTarget(appTarget)]: e.target.value });
                    }}
                  />
                  <div className="qs-path-actions">
                    {type === 'zcode' && (
                      <button
                        className="qs-btn"
                        onClick={() => {
                          setAppLaunchCandidates([]);
                          saveConfig({ zcode_app_path: '' });
                        }}
                        disabled={pathDetecting || !getAppPath().trim()}
                        title={t('common.clear', '清除')}
                      >
                        {t('common.clear', '清除')}
                      </button>
                    )}
                    {type === 't3code' && (
                      <button
                        className="qs-btn"
                        onClick={() => {
                          setAppLaunchCandidates([]);
                          saveConfig({ t3code_app_path: '' });
                        }}
                        disabled={pathDetecting || !getAppPath().trim()}
                        title={t('common.clear', '清除')}
                      >
                        {t('common.clear', '清除')}
                      </button>
                    )}
                    {type === 'orca' && (
                      <button
                        className="qs-btn"
                        onClick={() => {
                          setAppLaunchCandidates([]);
                          saveConfig({ orca_app_path: '' });
                        }}
                        disabled={pathDetecting || !getAppPath().trim()}
                        title={t('common.clear', '清除')}
                      >
                        {t('common.clear', '清除')}
                      </button>
                    )}
                    <button
                      className="qs-btn"
                      onClick={() => handlePickAppPath(appTarget)}
                      disabled={pathDetecting}
                      title={t('settings.general.codexPathSelect', '选择')}
                    >
                      {t('settings.general.codexPathSelect', '选择')}
                    </button>
                    <button
                      className="qs-btn"
                      onClick={() => handleResetAppPath(appTarget)}
                      disabled={pathDetecting}
                      title={
                        pathDetecting
                          ? t('common.loading', '加载中...')
                          : isWindows
                            ? t('appPath.missing.scanApps', '检测运行中应用')
                            : t('settings.general.codexPathReset', '恢复默认')
                      }
                    >
                      {isWindows ? (
                        pathDetecting
                          ? t('common.loading', '加载中...')
                          : t('appPath.missing.scanApps', '检测运行中应用')
                      ) : (
                        <RefreshCw size={12} className={pathDetecting ? 'spin' : undefined} />
                      )}
                    </button>
	                  </div>
	                </div>
                )}

                {type === 'claude' && <PlatformLaunchPathField target="claude_cli" />}

	                {isWindows && config && (
                  <>
                    {appLaunchCandidates.length > 0 && (
                      <div className="qs-claude-candidate-list">
                        {appLaunchCandidates.map((candidate) => (
                          <button
                            key={`${candidate.target_type}:${candidate.target}`}
                            type="button"
                            className={`qs-claude-candidate-item${
                              getAppPath().trim() === candidate.target ? ' selected' : ''
                            }`}
                            onClick={() => handleSelectAppLaunchCandidate(appTarget, candidate)}
                          >
                            <div className="qs-claude-candidate-main">
                              <span>{candidate.label || getTitle()}</span>
                              <span className="qs-claude-candidate-badge">
                                {candidate.target_type === 'windows_app'
                                  ? t('appPath.missing.windowsApp', 'Microsoft Store')
                                  : 'EXE'}
                              </span>
                            </div>
                            <div className="qs-claude-candidate-target">{candidate.target}</div>
                            {!candidate.supports_multi_instance ? (
                              <div className="qs-claude-candidate-note">
                                {t(
                                  'appPath.missing.defaultOnly',
                                  '仅适用于默认桌面端；应用多开请选择真实 Claude.exe',
                                )}
                              </div>
                            ) : null}
                          </button>
                        ))}
                      </div>
                    )}
                  </>
                )}

                {type === 'codex' && (
                  <div className="qs-codex-quick-settings">
                    <div className="qs-row" style={{ marginTop: 8 }}>
                      <div className="qs-row-label">
                        <Zap size={15} />
                        <span>
                          {t(
                            'settings.general.codexRestartSpecifiedAppOnSwitch',
                            '切换 Codex 时重启指定应用',
                          )}
                        </span>
                      </div>
                      <div className="qs-row-control">
                        <label className="qs-switch">
                          <input
                            type="checkbox"
                            checked={config.codex_restart_specified_app_on_switch}
                            onChange={(e) =>
                              saveConfig({ codex_restart_specified_app_on_switch: e.target.checked })
                            }
                          />
                          <span className="qs-switch-slider"></span>
                        </label>
                      </div>
                    </div>

                    {config.codex_restart_specified_app_on_switch && (
                      <div className="qs-path-control">
                        <input
                          type="text"
                          className="qs-path-input"
                          value={config.codex_specified_app_path}
                          placeholder={t(
                            'settings.general.codexSpecifiedAppPathPlaceholder',
                            '例如 /Applications/Host.app',
                          )}
                          onChange={(e) =>
                            saveConfig({ codex_specified_app_path: e.target.value })
                          }
                        />
                        <div className="qs-path-actions">
                          <button
                            className="qs-btn"
                            onClick={() => void handlePickCodexSpecifiedAppPath()}
                            title={t('settings.general.codexPathSelect', '选择')}
                          >
                            {t('settings.general.codexPathSelect', '选择')}
                          </button>
                          <button
                            className="qs-btn"
                            onClick={() => saveConfig({ codex_specified_app_path: '' })}
                            title={t('settings.general.codexPathReset', '恢复默认')}
                          >
                            <RefreshCw size={12} />
                          </button>
                        </div>
                      </div>
                    )}
                  </div>
                )}
              </div>
            )}

            {type === 'claude' && (isMacOS || isWindows) && (
              <div className="qs-section">
                <div className="qs-row qs-row--top">
                  <div className="qs-row-label">
                    <Zap size={15} />
                    <span>{t('settings.general.claudeShareCodeSessionsOnSwitch')}</span>
                  </div>
                  <div className="qs-row-control">
                    <label className="qs-switch">
                      <input
                        type="checkbox"
                        aria-label={t('settings.general.claudeShareCodeSessionsOnSwitch')}
                        checked={config.claude_share_code_sessions_on_switch ?? false}
                        onChange={(event) =>
                          saveConfig({
                            claude_share_code_sessions_on_switch: event.target.checked,
                          })
                        }
                      />
                      <span className="qs-switch-slider"></span>
                    </label>
                  </div>
                </div>
                <div className="qs-hint">
                  {t('settings.general.claudeShareCodeSessionsOnSwitchDesc')}
                </div>
              </div>
            )}

            {type === 'codebuddy' && (
              <div className="qs-section">
                <div className="qs-row qs-row--top">
                  <div className="qs-row-label">
                    <Zap size={15} />
                    <span>{t('settings.general.codebuddyShareSessionsOnSwitch')}</span>
                  </div>
                  <div className="qs-row-control">
                    <label className="qs-switch">
                      <input
                        type="checkbox"
                        checked={config.codebuddy_share_sessions_on_switch ?? false}
                        onChange={(event) =>
                          saveConfig({
                            codebuddy_share_sessions_on_switch: event.target.checked,
                          })
                        }
                      />
                      <span className="qs-switch-slider"></span>
                    </label>
                  </div>
                </div>
                <div className="qs-hint">
                  {t('settings.general.codebuddyShareSessionsOnSwitchDesc')}
                </div>
              </div>
            )}

            {type === 'codebuddy_cn' && (
              <div className="qs-section">
                <div className="qs-row qs-row--top">
                  <div className="qs-row-label">
                    <Zap size={15} />
                    <span>
                      {t('common.sessionSharing.title', {
                        platform: getSessionSharingPlatformLabel(),
                      })}
                    </span>
                  </div>
                  <div className="qs-row-control">
                    <label className="qs-switch">
                      <input
                        type="checkbox"
                        checked={getSessionSharingEnabled()}
                        onChange={(event) => saveSessionSharingEnabled(event.target.checked)}
                      />
                      <span className="qs-switch-slider"></span>
                    </label>
                  </div>
                </div>
                <div className="qs-hint">
                  {t('common.sessionSharing.fullDesc', {
                    platform: getSessionSharingPlatformLabel(),
                  })}
                </div>
              </div>
            )}

            {(type === 'workbuddy' || type === 'workbuddy_ai') && (
              <div className="qs-section">
                <div className="qs-row qs-row--top">
                  <div className="qs-row-label">
                    <Zap size={15} />
                    <span
                      title={t(workbuddySessionSharing.label)}
                      style={{ minWidth: 0, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}
                    >
                      {t(workbuddySessionSharing.label)}
                    </span>
                  </div>
                  <div className="qs-row-control">
                    <label className="qs-switch">
                      <input
                        type="checkbox"
                        aria-label={t(workbuddySessionSharing.label)}
                        checked={config[workbuddySessionSharing.key] ?? workbuddySessionSharing.defaultEnabled}
                        onChange={(event) =>
                          saveConfig({
                            [workbuddySessionSharing.key]: event.target.checked,
                          })
                        }
                      />
                      <span className="qs-switch-slider"></span>
                    </label>
                  </div>
                </div>
                <div className="qs-hint">
                  {t(workbuddySessionSharing.description)}
                </div>
              </div>
            )}


            {/* ─── Codex: opencode sync ─── */}
            {type === 'codex' && (
              <div className="qs-section">
                <div className="qs-row">
                  <div className="qs-row-label">
                    <FolderOpen size={15} />
                    <span>{t('quickSettings.codex.configToml', 'Codex config.toml')}</span>
                  </div>
                  <div className="qs-row-control">
                    <button
                      className="qs-btn"
                      onClick={() => void handleOpenCodexConfig('file')}
                      disabled={openingCodexConfig !== null}
                    >
                      {openingCodexConfig === 'file'
                        ? t('common.loading', '加载中...')
                        : t('quickSettings.codex.openConfigToml', '打开文件')}
                    </button>
                    <button
                      className="qs-btn"
                      onClick={() => void handleOpenCodexConfig('folder')}
                      disabled={openingCodexConfig !== null}
                    >
                      {openingCodexConfig === 'folder'
                        ? t('common.loading')
                        : t('instances.actions.openFolder')}
                    </button>
                  </div>
                </div>
                <div className="qs-hint" style={{ marginTop: -2, marginBottom: 2 }}>
                  {t('quickSettings.codex.openConfigHint', '快速打开当前使用的 Codex config.toml 文件。')}
                </div>

                <CodexConfigMaintenance onChanged={loadCodexModelManagement} />
                <div className="qs-row">
                  <div className="qs-row-label">
                    <Zap size={15} />
                    <span>
                      {t(
                        'settings.general.openclawAuthOverwrite',
                        '切换 Codex 时覆盖 OpenClaw 登录信息'
                      )}
                    </span>
                  </div>
                  <div className="qs-row-control">
                    <label className="qs-switch">
                      <input
                        type="checkbox"
                        checked={config.openclaw_auth_overwrite_on_switch}
                        onChange={(e) =>
                          saveConfig({ openclaw_auth_overwrite_on_switch: e.target.checked })
                        }
                      />
                      <span className="qs-switch-slider"></span>
                    </label>
                  </div>
                </div>

                <div className="qs-row">
                  <div className="qs-row-label">
                    <Zap size={15} />
                    <span>
                      {t(
                        'settings.general.hermesAuthOverwrite',
                        '切换 Codex 时同步 Hermes'
                      )}
                    </span>
                  </div>
                  <div className="qs-row-control">
                    <label className="qs-switch">
                      <input
                        type="checkbox"
                        checked={Boolean(config.hermes_auth_overwrite_on_switch)}
                        onChange={(e) =>
                          saveConfig({ hermes_auth_overwrite_on_switch: e.target.checked })
                        }
                      />
                      <span className="qs-switch-slider"></span>
                    </label>
                  </div>
                </div>

                <div className="qs-row">
                  <div className="qs-row-label">
                    <Zap size={15} />
                    <span>
                      {t(
                        'settings.general.opencodeAuthOverwrite',
                        '切换 Codex 时覆盖 OpenCode 登录信息'
                      )}
                    </span>
                  </div>
                  <div className="qs-row-control">
                    <label className="qs-switch">
                      <input
                        type="checkbox"
                        checked={config.opencode_auth_overwrite_on_switch}
                        onChange={(e) =>
                          saveConfig(
                            e.target.checked
                              ? { opencode_auth_overwrite_on_switch: true }
                              : {
                                  opencode_auth_overwrite_on_switch: false,
                                  opencode_sync_on_switch: false,
                                }
                          )
                        }
                      />
                      <span className="qs-switch-slider"></span>
                    </label>
                  </div>
                </div>

                <div className="qs-row">
                  <div className="qs-row-label">
                    <Zap size={15} />
                    <span>{t('settings.general.opencodeRestart', '切换时自动重启 OpenCode')}</span>
                  </div>
                  <div className="qs-row-control">
                    <label className="qs-switch">
                      <input
                        type="checkbox"
                        checked={config.opencode_sync_on_switch}
                        disabled={!config.opencode_auth_overwrite_on_switch}
                        onChange={(e) => saveConfig({ opencode_sync_on_switch: e.target.checked })}
                      />
                      <span className="qs-switch-slider"></span>
                    </label>
                  </div>
                </div>

                <div className="qs-row">
                  <div className="qs-row-label">
                    <Zap size={15} />
                    <span>{t('codex.list.showCodeReviewQuota', '显示 Code Review 配额')}</span>
                  </div>
                  <div className="qs-row-control">
                    <label className="qs-switch">
                      <input
                        type="checkbox"
                        checked={codexShowCodeReviewQuota}
                        onChange={(e) => handleCodexCodeReviewQuotaToggle(e.target.checked)}
                      />
                      <span className="qs-switch-slider"></span>
                    </label>
                  </div>
                </div>

                <div className="qs-row">
                  <div className="qs-row-label">
                    <Zap size={15} />
                    <span>{t('codex.list.showAdditionalQuota', '显示模型专属配额')}</span>
                  </div>
                  <div className="qs-row-control">
                    <label className="qs-switch">
                      <input
                        type="checkbox"
                        checked={codexShowAdditionalQuota}
                        onChange={(e) => handleCodexAdditionalQuotaToggle(e.target.checked)}
                      />
                      <span className="qs-switch-slider"></span>
                    </label>
                  </div>
                </div>

                <div className="qs-row">
                  <div className="qs-row-label">
                    <Zap size={15} />
                    <span>{t('codex.list.planBadgeStyle', '套餐徽章样式')}</span>
                  </div>
                  <div className="qs-row-control">
                    <SingleSelectDropdown
                      className="qs-dropdown"
                      value={codexPlanBadgeStyle}
                      ariaLabel={t('codex.list.planBadgeStyle', '套餐徽章样式')}
                      options={[
                        { value: 'default', label: t('codex.list.planBadgeStyleDefault', '默认') },
                        { value: 'outline', label: t('codex.list.planBadgeStyleOutline', '描边') },
                        { value: 'soft', label: t('codex.list.planBadgeStyleSoft', '柔和') },
                        { value: 'mono', label: t('codex.list.planBadgeStyleMono', '单色') },
                      ]}
                      onChange={(value) => handleCodexPlanBadgeStyleChange(value as CodexPlanBadgeStyle)}
                    />
                  </div>
                </div>

                <div
                  className="qs-field-group"
                  style={{ marginTop: 6, paddingTop: 8, borderTop: '1px solid var(--border-light)' }}
                >
                  <div className="qs-row">
                    <div className="qs-row-label">
                      <Zap size={15} />
                      <span>{t('quickSettings.autoSwitch.enable', '启用自动切号')}</span>
                    </div>
                    <div className="qs-row-control">
                      <label className="qs-switch">
                        <input
                          type="checkbox"
                          checked={config.codex_auto_switch_enabled}
                          onChange={(e) => saveConfig({ codex_auto_switch_enabled: e.target.checked })}
                        />
                        <span className="qs-switch-slider"></span>
                      </label>
                    </div>
                  </div>

                  <CodexSwitchRules value={config.codex_auto_switch_order}
                    onChange={order => void saveConfig({ codex_auto_switch_order: order })} />
                  {config.codex_auto_switch_enabled && (
                    <div className="qs-field-group" style={{ animation: 'qsFadeUp 0.2s ease both' }}>
                      <div className="qs-row">
                        <div className="qs-row-label">
                          <span>{t('codex.activeSwitch.enable')}</span>
                        </div>
                        <div className="qs-row-control">
                          <label className="qs-switch">
                            <input
                              type="checkbox"
                              aria-label={t('codex.activeSwitch.enable')}
                              checked={config.codex_auto_switch_while_running ?? false}
                              onChange={(e) => saveConfig({ codex_auto_switch_while_running: e.target.checked })}
                            />
                            <span className="qs-switch-slider"></span>
                          </label>
                        </div>
                      </div>
                      <div className="qs-hint">
                        {t(config.codex_launch_on_switch ? 'codex.activeSwitch.hint' : 'codex.activeSwitch.needsRestart')}
                      </div>
                      <div className="qs-row">
                        <div className="qs-row-label">
                          <span>
                            {t('codex.thresholds.shortCycle')} {t('quickSettings.autoSwitch.threshold', '切号阈值')}
                          </span>
                        </div>
                        <div className="qs-row-control">
                          <div className="qs-inline-input">
                            <input
                              type="number"
                              min={0}
                              max={100}
                              className="qs-select qs-select--input-mode qs-select--with-unit"
                              value={codexAutoSwitchPrimaryCustomThreshold}
                              placeholder={t('quickSettings.inputPercent', '输入百分比')}
                              onChange={(e) =>
                                handleCodexWindowThresholdInputChange(
                                  e.target.value,
                                  setCodexAutoSwitchPrimaryCustomThreshold,
                                )
                              }
                              onBlur={() =>
                                handleCodexWindowCustomThresholdApply(
                                  codexAutoSwitchPrimaryCustomThreshold,
                                  setCodexAutoSwitchPrimaryCustomThreshold,
                                  'codex_auto_switch_primary_threshold',
                                  codexAutoSwitchPrimaryThresholdValue,
                                )
                              }
                              onKeyDown={(e) => {
                                if (e.key === 'Enter') {
                                  e.preventDefault();
                                  handleCodexWindowCustomThresholdApply(
                                    codexAutoSwitchPrimaryCustomThreshold,
                                    setCodexAutoSwitchPrimaryCustomThreshold,
                                    'codex_auto_switch_primary_threshold',
                                    codexAutoSwitchPrimaryThresholdValue,
                                  );
                                }
                              }}
                            />
                            <span className="qs-input-unit">%</span>
                          </div>
                        </div>
                      </div>

                      <div className="qs-hint" style={{ marginTop: 0, marginBottom: 4 }}>
                        {t('quickSettings.codexWindow.orDivider')}
                      </div>

                      <div className="qs-row">
                        <div className="qs-row-label">
                          <span>
                            {t('codex.thresholds.weekly')} {t('quickSettings.autoSwitch.threshold', '切号阈值')}
                          </span>
                        </div>
                        <div className="qs-row-control">
                          <div className="qs-inline-input">
                            <input
                              type="number"
                              min={0}
                              max={100}
                              className="qs-select qs-select--input-mode qs-select--with-unit"
                              value={codexAutoSwitchSecondaryCustomThreshold}
                              placeholder={t('quickSettings.inputPercent', '输入百分比')}
                              onChange={(e) =>
                                handleCodexWindowThresholdInputChange(
                                  e.target.value,
                                  setCodexAutoSwitchSecondaryCustomThreshold,
                                )
                              }
                              onBlur={() =>
                                handleCodexWindowCustomThresholdApply(
                                  codexAutoSwitchSecondaryCustomThreshold,
                                  setCodexAutoSwitchSecondaryCustomThreshold,
                                  'codex_auto_switch_secondary_threshold',
                                  codexAutoSwitchSecondaryThresholdValue,
                                )
                              }
                              onKeyDown={(e) => {
                                if (e.key === 'Enter') {
                                  e.preventDefault();
                                  handleCodexWindowCustomThresholdApply(
                                    codexAutoSwitchSecondaryCustomThreshold,
                                    setCodexAutoSwitchSecondaryCustomThreshold,
                                    'codex_auto_switch_secondary_threshold',
                                    codexAutoSwitchSecondaryThresholdValue,
                                  );
                                }
                              }}
                            />
                            <span className="qs-input-unit">%</span>
                          </div>
                        </div>
                      </div>

                      <div className="qs-row qs-row--top">
                        <div className="qs-row-label">
                          <span>{t('settings.general.codexAutoSwitchAccountScope', 'Codex 自动切号账号范围')}</span>
                        </div>
                        <div className="qs-row-control qs-row-control--fill">
                          <AutoSwitchAccountScopeSelector
                            mode={codexAutoSwitchAccountScopeMode}
                            onModeChange={(mode) => {
                              // all_accounts ignores selected IDs at runtime; clear
                              // the list so config does not keep a stale subset.
                              if (mode === AUTO_SWITCH_SCOPE_ALL_ACCOUNTS) {
                                saveConfig({
                                  codex_auto_switch_account_scope_mode: mode,
                                  codex_auto_switch_selected_account_ids: [],
                                });
                                return;
                              }
                              saveConfig({ codex_auto_switch_account_scope_mode: mode });
                            }}
                            selectedAccountIds={codexAutoSwitchSelectedAccountIds}
                            onSelectedAccountIdsChange={(ids) =>
                              saveConfig({ codex_auto_switch_selected_account_ids: ids })
                            }
                            accounts={codexScopeAccounts}
                            groups={codexScopeGroups}
                            useDialog
                          />
                        </div>
                      </div>

                      <div className="qs-hint">
                        <div>
                          {t('codex.thresholds.windowHint')}
                        </div>
	                        <div>
                          {t('codex.thresholds.rule', {
                            shortCycle: codexAutoSwitchPrimaryThresholdValue,
                            weekly: codexAutoSwitchSecondaryThresholdValue,
                          })}
	                        </div>
		                </div>
	                    </div>
		                )}
	              </div>
	            </div>
	          )}

            {/* ─── GitHub Copilot: opencode sync ─── */}
            {type === 'github_copilot' && (
              <div className="qs-section">
                <div className="qs-row">
                  <div className="qs-row-label">
                    <Zap size={15} />
                    <span>
                      {t(
                        'settings.general.ghcpLaunchOnSwitch',
                        '切换 GitHub Copilot 时自动启动 GitHub Copilot'
                      )}
                    </span>
                  </div>
                  <div className="qs-row-control">
                    <label className="qs-switch">
                      <input
                        type="checkbox"
                        checked={config.ghcp_launch_on_switch}
                        onChange={(e) => saveConfig({ ghcp_launch_on_switch: e.target.checked })}
                      />
                      <span className="qs-switch-slider"></span>
                    </label>
                  </div>
                </div>

                <div className="qs-row">
                  <div className="qs-row-label">
                    <Zap size={15} />
                    <span>
                      {t(
                        'settings.general.ghcpOpencodeAuthOverwrite',
                        '切换 GitHub Copilot 时覆盖 OpenCode 登录信息'
                      )}
                    </span>
                  </div>
                  <div className="qs-row-control">
                    <label className="qs-switch">
                      <input
                        type="checkbox"
                        checked={config.ghcp_opencode_auth_overwrite_on_switch}
                        onChange={(e) =>
                          saveConfig(
                            e.target.checked
                              ? { ghcp_opencode_auth_overwrite_on_switch: true }
                              : {
                                  ghcp_opencode_auth_overwrite_on_switch: false,
                                  ghcp_opencode_sync_on_switch: false,
                                }
                          )
                        }
                      />
                      <span className="qs-switch-slider"></span>
                    </label>
                  </div>
                </div>

                <div className="qs-row">
                  <div className="qs-row-label">
                    <Zap size={15} />
                    <span>
                      {t(
                        'settings.general.ghcpOpencodeRestart',
                        '切换 GitHub Copilot 时自动重启 OpenCode'
                      )}
                    </span>
                  </div>
                  <div className="qs-row-control">
                    <label className="qs-switch">
                      <input
                        type="checkbox"
                        checked={config.ghcp_opencode_sync_on_switch}
                        disabled={!config.ghcp_opencode_auth_overwrite_on_switch}
                        onChange={(e) =>
                          saveConfig({ ghcp_opencode_sync_on_switch: e.target.checked })
                        }
                      />
                      <span className="qs-switch-slider"></span>
                    </label>
                  </div>
                </div>
              </div>
            )}

            {/* ─── Antigravity: Auto-switch ─── */}
            {type === 'antigravity' && (
              <div className="qs-section qs-section--highlight">
                <div className="qs-section-header">
                  <Zap size={15} />
                  <span>{t('quickSettings.autoSwitch.title', '自动切号')}</span>
                </div>

                {antigravitySeamlessSwitchUnlocked && (
                  <>
                    <div className="qs-row">
                      <div className="qs-row-label">
                        <span>
                          {t('settings.general.antigravityDualSwitchNoRestart')}
                        </span>
                      </div>
                      <div className="qs-row-control">
                        <label className="qs-switch">
                          <input
                            type="checkbox"
                            checked={config.antigravity_dual_switch_no_restart_enabled}
                            onChange={(e) =>
                              saveConfig({
                                antigravity_dual_switch_no_restart_enabled: e.target.checked,
                              })
                            }
                          />
                          <span className="qs-switch-slider"></span>
                        </label>
                      </div>
                    </div>

                    <div className="qs-hint">
                      {t('settings.general.antigravityDualSwitchNoRestartDesc')}
                    </div>
                  </>
                )}

                <div className="qs-row">
                  <div className="qs-row-label">
                    <span>{t('quickSettings.autoSwitch.enable', '启用自动切号')}</span>
                  </div>
                  <div className="qs-row-control">
                    <label className="qs-switch">
                      <input
                        type="checkbox"
                        checked={config.auto_switch_enabled}
                        onChange={(e) => saveConfig({ auto_switch_enabled: e.target.checked })}
                      />
                      <span className="qs-switch-slider"></span>
                    </label>
                  </div>
                </div>

                {config.auto_switch_enabled && (
                  <div className="qs-field-group" style={{ animation: 'qsFadeUp 0.2s ease both' }}>
                    <div className="qs-row">
                      <div className="qs-row-label"><span>{t('common.weeklyResetSoonFirst')}</span></div>
                      <div className="qs-row-control"><label className="qs-switch">
                        <input type="checkbox" aria-label={t('common.weeklyResetSoonFirst')}
                          checked={config.auto_switch_weekly_reset_first ?? false}
                          onChange={(e) => saveConfig({ auto_switch_weekly_reset_first: e.target.checked })} />
                        <span className="qs-switch-slider" />
                      </label></div>
                    </div>
                    <div className="qs-row">
                      <div className="qs-row-label">
                        <span>{t('quickSettings.autoSwitch.threshold', '切号阈值')}</span>
                      </div>
                      <div className="qs-row-control">
                        {showThresholdInput ? (
                          <div className="qs-inline-input">
                            <input
                              type="number"
                              min={0}
                              max={100}
                              className="qs-select qs-select--input-mode qs-select--with-unit"
                              value={customThreshold}
                              placeholder={t('quickSettings.inputPercent', '输入百分比')}
                              onChange={(e) => setCustomThreshold(e.target.value.replace(/[^\d]/g, ''))}
                              onBlur={handleCustomThresholdApply}
                              onKeyDown={(e) => {
                                if (e.key === 'Enter') {
                                  e.preventDefault();
                                  handleCustomThresholdApply();
                                }
                              }}
                            />
                            <span className="qs-input-unit">%</span>
                          </div>
                        ) : (
                          <SingleSelectDropdown
                            className="qs-dropdown"
                            value={String(config.auto_switch_threshold)}
                            ariaLabel={t('quickSettings.autoSwitch.threshold', '切号阈值')}
                            options={[
                              ...(!isThresholdPreset
                                ? [{ value: String(config.auto_switch_threshold), label: `${config.auto_switch_threshold}%` }]
                                : []),
                              { value: '0', label: '0%' },
                              { value: '20', label: '20%' },
                              { value: '40', label: '40%' },
                              { value: '60', label: '60%' },
                              { value: 'custom', label: t('quickSettings.customInput', '自定义') },
                            ]}
                            onChange={handleThresholdSelectChange}
                          />
                        )}
                      </div>
                    </div>

                    <div className="qs-row">
                      <div className="qs-row-label">
                        <span>
                          {t('quickSettings.autoSwitch.windowThresholdsEnable', '按 5h / 周额度分别设阈值')}
                        </span>
                      </div>
                      <div className="qs-row-control">
                        <label className="qs-switch">
                          <input
                            type="checkbox"
                            checked={agWindowThresholdsEnabled}
                            onChange={(e) =>
                              saveConfig({ auto_switch_window_thresholds_enabled: e.target.checked })
                            }
                          />
                          <span className="qs-switch-slider"></span>
                        </label>
                      </div>
                    </div>

                    {agWindowThresholdsEnabled && (
                      <>
                        {(
                          [
                            [
                              'auto_switch_five_hour_threshold',
                              t('quickSettings.autoSwitch.fiveHourThreshold', '5h 额度切号阈值'),
                              agFiveHourCustomThreshold,
                              setAgFiveHourCustomThreshold,
                              agFiveHourThresholdValue,
                            ],
                            [
                              'auto_switch_weekly_threshold',
                              t('quickSettings.autoSwitch.weeklyThreshold', '周额度切号阈值'),
                              agWeeklyCustomThreshold,
                              setAgWeeklyCustomThreshold,
                              agWeeklyThresholdValue,
                            ],
                          ] as const
                        ).map(([key, label, value, setValue, fallback]) => (
                          <div className="qs-row" key={key}>
                            <div className="qs-row-label">
                              <span>{label}</span>
                            </div>
                            <div className="qs-row-control">
                              <div className="qs-inline-input">
                                <input
                                  type="number"
                                  min={0}
                                  max={100}
                                  className="qs-select qs-select--input-mode qs-select--with-unit"
                                  value={value}
                                  placeholder={t('quickSettings.inputPercent', '输入百分比')}
                                  onChange={(e) =>
                                    handleCodexWindowThresholdInputChange(e.target.value, setValue)
                                  }
                                  onBlur={() =>
                                    handleCodexWindowCustomThresholdApply(value, setValue, key, fallback)
                                  }
                                  onKeyDown={(e) => {
                                    if (e.key === 'Enter') {
                                      e.preventDefault();
                                      handleCodexWindowCustomThresholdApply(value, setValue, key, fallback);
                                    }
                                  }}
                                />
                                <span className="qs-input-unit">%</span>
                              </div>
                            </div>
                          </div>
                        ))}
                        <div className="qs-hint" style={{ marginTop: 0 }}>
                          {t(
                            'quickSettings.autoSwitch.windowThresholdsHint',
                            '5h 或周额度任一低于各自阈值即切号（满足任一条件即触发）；上方「切号阈值」仅用于模型级额度。'
                          )}
                        </div>
                      </>
                    )}

                    <AntigravityAutoSwitchFamilySettings
                      variant="quick-settings" config={config} onChange={saveConfig} />

                    <div className="qs-row">
                      <div className="qs-row-label">
                        <span>{t('quickSettings.autoSwitch.creditsEnable', '监控 Credits')}</span>
                      </div>
                      <div className="qs-row-control">
                        <label className="qs-switch">
                          <input
                            type="checkbox"
                            checked={creditsAutoSwitchEnabled}
                            onChange={(e) =>
                              saveConfig({ auto_switch_credits_enabled: e.target.checked })
                            }
                          />
                          <span className="qs-switch-slider"></span>
                        </label>
                      </div>
                    </div>

                    {creditsAutoSwitchEnabled && (
                      <div className="qs-row">
                        <div className="qs-row-label">
                          <span>{t('quickSettings.autoSwitch.creditsThreshold', 'Credits 阈值')}</span>
                        </div>
                        <div className="qs-row-control">
                          {showCreditsThresholdInput ? (
                            <div className="qs-inline-input">
                              <input
                                type="number"
                                min={0}
                                className="qs-select qs-select--input-mode"
                                value={customCreditsThreshold}
                                placeholder={t('quickSettings.inputCredits', '输入 Credits')}
                                onChange={(e) =>
                                  setCustomCreditsThreshold(e.target.value.replace(/[^\d]/g, ''))
                                }
                                onBlur={handleCustomCreditsThresholdApply}
                                onKeyDown={(e) => {
                                  if (e.key === 'Enter') {
                                    e.preventDefault();
                                    handleCustomCreditsThresholdApply();
                                  }
                                }}
                              />
                            </div>
                          ) : (
                            <SingleSelectDropdown
                              className="qs-dropdown"
                              value={String(creditsAutoSwitchThresholdValue)}
                              ariaLabel={t('quickSettings.autoSwitch.creditsThreshold', 'Credits 阈值')}
                              options={[
                                ...(!isCreditsThresholdPreset
                                  ? [{ value: String(creditsAutoSwitchThresholdValue), label: String(creditsAutoSwitchThresholdValue) }]
                                  : []),
                                { value: '0', label: '0' },
                                { value: '5', label: '5' },
                                { value: '10', label: '10' },
                                { value: '20', label: '20' },
                                { value: 'custom', label: t('quickSettings.customInput', '自定义') },
                              ]}
                              onChange={handleCreditsThresholdSelectChange}
                            />
                          )}
                        </div>
                      </div>
                    )}

                    <div className="qs-row">
                      <div className="qs-row-label">
                        <span>{t('quickSettings.autoSwitch.triggerModel', '触发模型')}</span>
                      </div>
                      <div className="qs-row-control">
                        <SingleSelectDropdown
                          className="qs-dropdown"
                          value={autoSwitchScopeMode}
                          ariaLabel={t('quickSettings.autoSwitch.triggerModel', '触发模型')}
                          options={[
                            { value: 'any_group', label: t('quickSettings.autoSwitch.scopeAnyGroup', '任一模型分组') },
                            { value: 'selected_groups', label: t('quickSettings.autoSwitch.scopeSelectedGroups', '指定模型分组') },
                          ]}
                          onChange={handleAutoSwitchScopeModeChange}
                        />
                      </div>
                    </div>

                    {autoSwitchScopeMode === 'selected_groups' && (
                      <div className="qs-row qs-row--top">
                        <div className="qs-row-label">
                          <span>{t('quickSettings.autoSwitch.selectedGroups', '指定分组')}</span>
                        </div>
                        <div className="qs-row-control qs-row-control--fill">
                          {autoSwitchDisplayGroups.length === 0 ? (
                            <div className="qs-hint qs-hint--compact">
                              {t('quickSettings.autoSwitch.selectedGroupsEmpty', '暂无可选分组')}
                            </div>
                          ) : (
                            <div className="qs-check-group-inline">
                              {autoSwitchDisplayGroups.map((group) => {
                                const checked = normalizedAutoSwitchSelectedGroupIds.includes(group.id);
                                return (
                                  <label
                                    key={group.id}
                                    className="qs-check-item"
                                  >
                                    <input
                                      type="checkbox"
                                      checked={checked}
                                      onChange={() => handleAutoSwitchGroupToggle(group.id)}
                                    />
                                    <span>{group.name}</span>
                                  </label>
                                );
                              })}
                            </div>
                          )}
                        </div>
                      </div>
                    )}

                    <div className="qs-row qs-row--top">
                      <div className="qs-row-label">
                        <span>{t('settings.general.autoSwitchAccountScope', '自动切号账号范围')}</span>
                      </div>
                      <div className="qs-row-control qs-row-control--fill">
                        <AutoSwitchAccountScopeSelector
                          mode={autoSwitchAccountScopeMode}
                          onModeChange={(mode) => {
                            if (mode === AUTO_SWITCH_SCOPE_ALL_ACCOUNTS) {
                              saveConfig({
                                auto_switch_account_scope_mode: mode,
                                auto_switch_selected_account_ids: [],
                              });
                              return;
                            }
                            saveConfig({ auto_switch_account_scope_mode: mode });
                          }}
                          selectedAccountIds={autoSwitchSelectedAccountIds}
                          onSelectedAccountIdsChange={(ids) =>
                            saveConfig({ auto_switch_selected_account_ids: ids })
                          }
                          accounts={antigravityScopeAccounts}
                          groups={antigravityScopeGroups}
                          typeOptions={antigravityScopeTypeOptions}
                          useDialog
                        />
                      </div>
                    </div>
                  </div>
                )}

                <div className="qs-hint">
                  {t(
                    'quickSettings.autoSwitch.hint',
                    '此开关同时适用于 Antigravity 桌面端和 Antigravity IDE。监控的模型分组剩余额度小于等于阈值时可触发自动切号。开启 Credits 监控后，剩余 Credits 小于等于其阈值时也可触发。'
                  )}
                </div>

                {isMacOS && config && (
                  <div className="qs-row">
                    <div className="qs-row-label">
                      <span>{t('settings.general.menuBarAntigravityMetric')}</span>
                    </div>
                    <div className="qs-row-control qs-row-control--fill">
                      <AntigravityMenuBarQuotaSelect
                        accounts={antigravityAccounts}
                        value={config.menu_bar_antigravity_metric ?? ''}
                        onChange={(value) => void saveConfig({ menu_bar_antigravity_metric: value })}
                      />
                    </div>
                  </div>
                )}
                {renderQuotaAlertControls()}
              </div>
            )}

            {type === 't3code' && (
              <div className="qs-section">
                <div className="qs-section-header">
                  <Zap size={15} />
                  <span>{t('settings.general.t3codeAppUiInjection')}</span>
                </div>
                <div className="qs-row">
                  <div className="qs-row-label">
                    <span>{t('common.enabled')}</span>
                  </div>
                  <div className="qs-row-control">
                    <label className="qs-switch">
                      <input
                        type="checkbox"
                        checked={Boolean(config.t3code_app_ui_injection_enabled ?? true)}
                        onChange={(e) =>
                          saveConfig({ t3code_app_ui_injection_enabled: e.target.checked })
                        }
                      />
                      <span className="qs-switch-slider" />
                    </label>
                  </div>
                </div>
                <div className="qs-hint">
                  {t('settings.general.t3codeAppUiInjectionDesc')}
                </div>
              </div>
            )}
            {type !== 'antigravity' && type !== 'zcode' && type !== 't3code' && type !== 'orca' && type !== 'workbuddy_ai' && (
              <div className="qs-section qs-section--highlight">
                <div className="qs-section-header">
                  <Zap size={15} />
                  <span>{t('quickSettings.quotaAlert.enable', '超额预警')}</span>
                </div>
                {renderQuotaAlertControls()}
              </div>
            )}

            {type === 'codex' && (
              <div className="qs-section">
                <div className="qs-section-header">
                  <Settings size={15} />
                  <span>{t('codex.quotaHistory.title')}</span>
                </div>
                <CodexQuotaRecoverySettings variant="quick-settings" />
                <CodexQuotaHistorySettings variant="quick-settings" />
              </div>
            )}

            {type === 'claude' && config && (
              <div className="qs-section">
                <div className="qs-section-header">
                  <Zap size={15} />
                  <span>
                    {t(
                      'settings.general.claudeQuotaDisplayRemaining',
                      'Claude 额度显示剩余%',
                    )}
                  </span>
                </div>
                <div className="qs-row">
                  <div className="qs-row-label">
                    <span>
                      {t(
                        'settings.general.claudeQuotaDisplayRemaining',
                        'Claude 额度显示剩余%',
                      )}
                    </span>
                  </div>
                  <div className="qs-row-control">
                    <label className="qs-switch">
                      <input
                        type="checkbox"
                        checked={Boolean(config.claude_quota_display_remaining)}
                        onChange={(e) => {
                          const enabled = e.target.checked;
                          setClaudeQuotaDisplayRemainingEnabled(enabled);
                          void saveConfig({
                            claude_quota_display_remaining: enabled,
                          });
                        }}
                      />
                      <span className="qs-switch-slider"></span>
                    </label>
                  </div>
                </div>
                <div className="qs-hint">
                  {t(
                    'settings.general.claudeQuotaDisplayRemainingDesc',
                    '默认显示已用百分比；开启后改为显示剩余百分比。自动切号与预警仍按已用比例计算。',
                  )}
                </div>
              </div>
            )}
            {isMacOS && (
              <MenuBarLeftClickSetting
                variant="quick-settings"
                opensMainWindow={config.menu_bar_left_click_opens_main_window ?? false}
                disabled={config.show_tray_icon === false}
                onChange={(value) => void saveConfig({ menu_bar_left_click_opens_main_window: value })}
              />
            )}
          </div>
        )}
      </div>
    </div>
  ) : null;

  return (
    <div className="quick-settings-wrapper">
      <button
        className={`btn btn-secondary icon-only ${isOpen ? 'active' : ''}`}
        onClick={() => setIsOpen(!isOpen)}
        title={getTitle()}
        aria-label={getTitle()}
      >
        <Settings size={14} />
      </button>
      {overlayContent && createPortal(overlayContent, document.body)}
    </div>
  );
}
