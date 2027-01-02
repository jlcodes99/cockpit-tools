import { hydrateDurableUiSettings } from '../utils/durableUiSettings';
import {
  hasActiveWakeupQuotaReset,
  loadAntigravityWakeupState,
  WAKEUP_TASKS_UPDATED,
} from '../services/antigravityWakeupStateService';
import { createCodexAutomaticQuotaRefreshPredicate } from '../utils/codexAutoRefreshPlanScope';
import { normalizeAntigravityRefreshMinutes } from '../utils/antigravityRefreshInterval';
import { listenSafely as listen, subscribeTauriEvent } from "../utils/tauriEventListener";
import { useCallback, useEffect, useRef, type MutableRefObject } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { TauriEvent, type UnlistenFn } from "@tauri-apps/api/event";
import { reconcileAntigravityActiveAccount } from '../services/accountService';
import { useAccountStore } from '../stores/useAccountStore';
import { useGeminiAccountStore } from '../stores/useGeminiAccountStore';
import { GEMINI_DEFAULT_REFRESH_MINUTES, refreshAllGeminiDesktopAccounts, type GeminiRefreshConfig } from '../services/geminiDesktopService';
import { isPlatformDisabled } from '../stores/usePlatformLayoutStore';
import { isPlatformAvailable } from '../types/platform';
import { useCodexAccountStore } from '../stores/useCodexAccountStore';
import { useClaudeAccountStore } from '../stores/useClaudeAccountStore';
import { useGitHubCopilotAccountStore } from '../stores/useGitHubCopilotAccountStore';
import { useWindsurfAccountStore } from '../stores/useWindsurfAccountStore';
import { useKiroAccountStore } from '../stores/useKiroAccountStore';
import { useCursorAccountStore } from '../stores/useCursorAccountStore';
import { useGrokAccountStore } from '../stores/useGrokAccountStore';
import { useCodebuddyAccountStore } from '../stores/useCodebuddyAccountStore';
import { useCodebuddyCnAccountStore } from '../stores/useCodebuddyCnAccountStore';
import { useWorkbuddyAccountStore } from '../stores/useWorkbuddyAccountStore';
import { useWorkbuddyAiAccountStore } from '../stores/useWorkbuddyAiAccountStore';
import { useMinimaxCodeAccountStore } from '../stores/useMinimaxCodeAccountStore';
import { useQoderAccountStore } from '../stores/useQoderAccountStore';
import { useQoderCnAccountStore } from '../stores/useQoderCnAccountStore';
import { useZcodeAccountStore } from '../stores/useZcodeAccountStore';
import { useT3codeAccountStore } from '../stores/useT3codeAccountStore';
import { useTraeAccountStore } from '../stores/useTraeAccountStore';
import { useZedAccountStore } from '../stores/useZedAccountStore';
import { isCodexApiKeyAccount, isCodexNewApiAccount, type CodexAccount } from '../types/codex';
import { getGitHubCopilotAccountDisplayEmail } from '../types/githubCopilot';
import { getWindsurfAccountDisplayEmail } from '../types/windsurf';
import { getKiroAccountDisplayEmail } from '../types/kiro';
import { getCursorAccountDisplayEmail } from '../types/cursor';
import { getGrokAccountDisplayEmail } from '../types/grok';
import { getClaudeAccountDisplayEmail } from '../types/claude';
import { getCodebuddyAccountDisplayEmail } from '../types/codebuddy';
import { getWorkbuddyAccountDisplayEmail } from '../types/workbuddy';
import { getMinimaxCodeAccountDisplayEmail } from '../types/minimaxCode';
import { getQoderAccountDisplayEmail } from '../types/qoder';
import { getZcodeAccountDisplayEmail } from '../types/zcode';
import { getT3codeAccountDisplayEmail } from '../types/t3code';
import { getZedAccountDisplayEmail } from '../types/zed';
import * as traeService from '../services/traeService';
import {
  CURRENT_ACCOUNT_REFRESH_PREFERENCES_CHANGED_EVENT,
  loadAccountRefreshOverrides,
  loadCurrentAccountRefreshMinutesMap,
  getAccountRefreshMinutes,
  type CurrentAccountRefreshPlatform,
} from '../utils/currentAccountRefresh';
import {
  createAutoRefreshScheduler,
  refreshPlatformId,
  type AutoRefreshSchedulerHandle,
  type AutoRefreshSchedulerTask,
} from '../utils/autoRefreshScheduler';
import {
  ACCOUNTS_CHANGED_EVENT,
  CURRENT_ACCOUNT_CHANGED_EVENT,
  createImportQuotaSync,
  createThrottledFocusReconciler,
  emitCurrentAccountChanged,
  shouldRefreshAntigravityCurrentAccountFresh,
  shouldSyncAntigravityAccountsOnChangedEvent,
  type AccountSyncEventPayload,
} from '../utils/accountSyncEvents';
import { getAntigravityRuntimeTarget } from '../utils/antigravityRuntimeTarget';
import { refreshCodexApiKeyUsageForAccounts } from '../services/codexApiKeyUsageRefreshService';
import * as codexService from '../services/codexService';
import {
  getCodexAccountGroups,
  getCodexCustomQuotaRefreshAccountIdsByMinutes,
  getCodexInheritPlatformQuotaRefreshAccountIds,
  getCodexQuotaRefreshDisabledAccountIds,
  resolveCodexAccountAutoRefreshMinutes,
} from '../services/codexAccountGroupService';

interface GeneralConfig extends GeminiRefreshConfig {
  language: string;
  theme: string;
  auto_refresh_minutes: number;
  codex_auto_refresh_minutes: number;
  codex_auto_refresh_plan_types?: string[];
  claude_auto_refresh_minutes: number;
  codex_sync_wsl: boolean;
  codex_wsl_config_dir: string;
  ghcp_auto_refresh_minutes: number;
  windsurf_auto_refresh_minutes: number;
  kiro_auto_refresh_minutes: number;
  cursor_auto_refresh_minutes: number;
  grok_auto_refresh_minutes: number;
  codebuddy_auto_refresh_minutes: number;
  codebuddy_cn_auto_refresh_minutes: number;
  workbuddy_auto_refresh_minutes: number;
  workbuddy_ai_auto_refresh_minutes: number;
  minimax_code_auto_refresh_minutes: number;
  qoder_auto_refresh_minutes: number;
  qoder_cn_auto_refresh_minutes: number;
  zcode_auto_refresh_minutes: number;
  t3code_auto_refresh_minutes: number;
  trae_auto_refresh_minutes: number;
  trae_solo_auto_refresh_minutes: number;
  trae_cn_auto_refresh_minutes: number;
  trae_solo_cn_auto_refresh_minutes: number;
  zed_auto_refresh_minutes: number;
  auto_switch_enabled: boolean;
  codex_auto_switch_enabled?: boolean;
  codex_quota_alert_enabled?: boolean;
  close_behavior: string;
  opencode_app_path?: string;
  antigravity_app_path?: string;
  codex_app_path?: string;
  vscode_app_path?: string;
  windsurf_app_path?: string;
  kiro_app_path?: string;
  cursor_app_path?: string;
  codebuddy_app_path?: string;
  codebuddy_cn_app_path?: string;
  qoder_app_path?: string;
  zcode_app_path?: string;
  trae_app_path?: string;
  zed_app_path?: string;
  opencode_sync_on_switch?: boolean;
  opencode_auth_overwrite_on_switch?: boolean;
  codex_launch_on_switch?: boolean;
  cursor_quota_alert_enabled?: boolean;
  cursor_quota_alert_threshold?: number;
  grok_quota_alert_enabled?: boolean;
  grok_quota_alert_threshold?: number;
}

interface PlatformRefreshDescriptor {
  key: CurrentAccountRefreshPlatform;
  label: string;
  intervalMinutes: number;
  currentMinutes: number;
  fullRefreshingRef: MutableRefObject<boolean>;
  currentRefreshingRef: MutableRefObject<boolean>;
  runFullRefresh: () => Promise<void>;
  runCurrentRefresh: () => Promise<void>;
}

const STARTUP_AUTO_REFRESH_SETUP_DELAY_MS = 2500;
const AUTO_REFRESH_TICK_MS = 5_000;
const AUTO_REFRESH_MAX_CONCURRENT = 1;
function minutesToMs(minutes: number): number {
  return minutes * 60 * 1000;
}

function buildEnabledPlatformsSummary(
  descriptors: PlatformRefreshDescriptor[],
): string {
  const fullSummary = descriptors
    .filter((descriptor) => descriptor.intervalMinutes > 0)
    .map((descriptor) => `${descriptor.key}=${descriptor.intervalMinutes}`);
  const currentSummary = descriptors
    .filter((descriptor) => descriptor.intervalMinutes > 0)
    .map((descriptor) => `${descriptor.key}:${descriptor.currentMinutes}`);

  const parts = [...fullSummary];
  if (currentSummary.length > 0) {
    parts.push(`current=${currentSummary.join('|')}`);
  }
  return parts.join(', ');
}

function resolveCurrentMinutes(
  platform: CurrentAccountRefreshPlatform,
  email: string | null,
  defaultMap: Record<CurrentAccountRefreshPlatform, number>,
): number {
  return email
    ? getAccountRefreshMinutes(platform, email, defaultMap[platform])
    : defaultMap[platform];
}

type TraeRefreshPlatform = traeService.TraePlatformId;
type OtherRefreshPlatform = Exclude<CurrentAccountRefreshPlatform, TraeRefreshPlatform | 'antigravity'>;

function getCurrentAccountEmails(): Record<OtherRefreshPlatform, string | null> {
  const getProviderEmail = <T extends { id: string; email?: string | null }>(
    store: { getState: () => { currentAccountId: string | null; accounts: T[] } },
    getDisplayEmail: (account: T) => string,
  ): string | null => {
    const state = store.getState();
    const account = state.accounts.find((a) => a.id === state.currentAccountId);
    if (!account) return null;
    return getDisplayEmail(account);
  };
  return {
    codex: useCodexAccountStore.getState().currentAccount?.email ?? null,
    claude: getProviderEmail(useClaudeAccountStore, getClaudeAccountDisplayEmail),
    ghcp: getProviderEmail(useGitHubCopilotAccountStore, getGitHubCopilotAccountDisplayEmail),
    windsurf: getProviderEmail(useWindsurfAccountStore, getWindsurfAccountDisplayEmail),
    kiro: getProviderEmail(useKiroAccountStore, getKiroAccountDisplayEmail),
    cursor: getProviderEmail(useCursorAccountStore, getCursorAccountDisplayEmail),
    grok: getProviderEmail(useGrokAccountStore, getGrokAccountDisplayEmail),
    codebuddy: getProviderEmail(useCodebuddyAccountStore, getCodebuddyAccountDisplayEmail),
    codebuddy_cn: getProviderEmail(useCodebuddyCnAccountStore, getCodebuddyAccountDisplayEmail),
    workbuddy: getProviderEmail(useWorkbuddyAccountStore, getWorkbuddyAccountDisplayEmail),
    workbuddy_ai: getProviderEmail(useWorkbuddyAiAccountStore, getWorkbuddyAccountDisplayEmail),
    minimaxcode: getProviderEmail(useMinimaxCodeAccountStore, getMinimaxCodeAccountDisplayEmail),
    qoder: getProviderEmail(useQoderAccountStore, getQoderAccountDisplayEmail),
    qoder_cn: getProviderEmail(useQoderCnAccountStore, getQoderAccountDisplayEmail),
    zcode: getProviderEmail(useZcodeAccountStore, getZcodeAccountDisplayEmail),
    t3code: getProviderEmail(useT3codeAccountStore, getT3codeAccountDisplayEmail),
    zed: getProviderEmail(useZedAccountStore, getZedAccountDisplayEmail),
  };
}

export function useAutoRefresh() {

  const fetchCodexAccounts = useCodexAccountStore((state) => state.fetchAccounts);
  const fetchCurrentCodexAccount = useCodexAccountStore((state) => state.fetchCurrentAccount);
  const refreshAllClaudeQuotas = useClaudeAccountStore((state) => state.refreshAllTokens);
  const fetchCurrentClaudeAccountId = useClaudeAccountStore((state) => state.fetchCurrentAccountId);
  const refreshClaudeQuota = useClaudeAccountStore((state) => state.refreshToken);
  const refreshAllGhcpTokens = useGitHubCopilotAccountStore((state) => state.refreshAllTokens);
  const fetchCurrentGhcpAccountId = useGitHubCopilotAccountStore((state) => state.fetchCurrentAccountId);
  const refreshGhcpToken = useGitHubCopilotAccountStore((state) => state.refreshToken);
  const refreshAllWindsurfTokens = useWindsurfAccountStore((state) => state.refreshAllTokens);
  const fetchCurrentWindsurfAccountId = useWindsurfAccountStore((state) => state.fetchCurrentAccountId);
  const refreshWindsurfToken = useWindsurfAccountStore((state) => state.refreshToken);
  const refreshAllKiroTokens = useKiroAccountStore((state) => state.refreshAllTokens);
  const fetchCurrentKiroAccountId = useKiroAccountStore((state) => state.fetchCurrentAccountId);
  const refreshKiroToken = useKiroAccountStore((state) => state.refreshToken);
  const refreshAllCursorTokens = useCursorAccountStore((state) => state.refreshAllTokens);
  const fetchCurrentCursorAccountId = useCursorAccountStore((state) => state.fetchCurrentAccountId);
  const refreshCursorToken = useCursorAccountStore((state) => state.refreshToken);
  const refreshAllGrokTokens = useGrokAccountStore((state) => state.refreshAllTokens);
  const fetchCurrentGrokAccountId = useGrokAccountStore((state) => state.fetchCurrentAccountId);
  const refreshGrokToken = useGrokAccountStore((state) => state.refreshToken);
  const refreshAllWorkbuddyTokens = useWorkbuddyAccountStore((state) => state.refreshAllTokens);
  const refreshAllWorkbuddyAiTokens = useWorkbuddyAiAccountStore((state) => state.refreshAllTokens);
  const fetchCurrentWorkbuddyAccountId = useWorkbuddyAccountStore((state) => state.fetchCurrentAccountId);
  const fetchCurrentWorkbuddyAiAccountId = useWorkbuddyAiAccountStore((state) => state.fetchCurrentAccountId);
  const refreshWorkbuddyToken = useWorkbuddyAccountStore((state) => state.refreshToken);
  const refreshWorkbuddyAiToken = useWorkbuddyAiAccountStore((state) => state.refreshToken);
  const refreshAllMinimaxCodeTokens = useMinimaxCodeAccountStore((state) => state.refreshAllTokens);
  const fetchCurrentMinimaxCodeAccountId = useMinimaxCodeAccountStore((state) => state.fetchCurrentAccountId);
  const refreshMinimaxCodeToken = useMinimaxCodeAccountStore((state) => state.refreshToken);
  const refreshAllQoderTokens = useQoderAccountStore((state) => state.refreshAllTokens);
  const fetchCurrentQoderAccountId = useQoderAccountStore((state) => state.fetchCurrentAccountId);
  const refreshQoderToken = useQoderAccountStore((state) => state.refreshToken);
  const refreshAllQoderCnTokens = useQoderCnAccountStore((state) => state.refreshAllTokens);
  const fetchCurrentQoderCnAccountId = useQoderCnAccountStore((state) => state.fetchCurrentAccountId);
  const refreshQoderCnToken = useQoderCnAccountStore((state) => state.refreshToken);
  const refreshAllZcodeTokens = useZcodeAccountStore((state) => state.refreshAllTokens);
  const fetchCurrentZcodeAccountId = useZcodeAccountStore((state) => state.fetchCurrentAccountId);
  const refreshZcodeToken = useZcodeAccountStore((state) => state.refreshToken);
  const refreshAllT3codeTokens = useT3codeAccountStore((state) => state.refreshAllTokens);
  const fetchCurrentT3codeAccountId = useT3codeAccountStore((state) => state.fetchCurrentAccountId);
  const refreshT3codeToken = useT3codeAccountStore((state) => state.refreshToken);
  const fetchTraeAccounts = useTraeAccountStore((state) => state.fetchAccounts);
  const refreshTraeToken = useTraeAccountStore((state) => state.refreshToken);
  const refreshAllZedTokens = useZedAccountStore((state) => state.refreshAllTokens);
  const fetchCurrentZedAccountId = useZedAccountStore((state) => state.fetchCurrentAccountId);
  const refreshZedToken = useZedAccountStore((state) => state.refreshToken);

  const codexRefreshingRef = useRef(false);
  const codexCurrentRefreshingRef = useRef(false);
  const claudeRefreshingRef = useRef(false);
  const claudeCurrentRefreshingRef = useRef(false);
  const ghcpRefreshingRef = useRef(false);
  const ghcpCurrentRefreshingRef = useRef(false);
  const windsurfRefreshingRef = useRef(false);
  const windsurfCurrentRefreshingRef = useRef(false);
  const kiroRefreshingRef = useRef(false);
  const kiroCurrentRefreshingRef = useRef(false);
  const cursorRefreshingRef = useRef(false);
  const cursorCurrentRefreshingRef = useRef(false);
  const grokRefreshingRef = useRef(false);
  const grokCurrentRefreshingRef = useRef(false);
  const codebuddyRefreshingRef = useRef(false);
  const codebuddyCurrentRefreshingRef = useRef(false);
  const codebuddyCnRefreshingRef = useRef(false);
  const codebuddyCnCurrentRefreshingRef = useRef(false);
  const workbuddyRefreshingRef = useRef(false);
  const workbuddyAiRefreshingRef = useRef(false);
  const workbuddyCurrentRefreshingRef = useRef(false);
  const workbuddyAiCurrentRefreshingRef = useRef(false);
  const minimaxcodeRefreshingRef = useRef(false);
  const minimaxcodeCurrentRefreshingRef = useRef(false);
  const qoderRefreshingRef = useRef(false);
  const qoderCurrentRefreshingRef = useRef(false);
  const qoderCnRefreshingRef = useRef(false);
  const qoderCnCurrentRefreshingRef = useRef(false);
  const zcodeRefreshingRef = useRef(false);
  const zcodeCurrentRefreshingRef = useRef(false);
  const t3codeRefreshingRef = useRef(false);
  const t3codeCurrentRefreshingRef = useRef(false);
  const traeRefreshingRef = useRef(false);
  const traeCurrentRefreshingRef = useRef(false);
  const traeSoloRefreshingRef = useRef(false);
  const traeSoloCurrentRefreshingRef = useRef(false);
  const traeCnRefreshingRef = useRef(false);
  const traeCnCurrentRefreshingRef = useRef(false);
  const traeSoloCnRefreshingRef = useRef(false);
  const traeSoloCnCurrentRefreshingRef = useRef(false);
  const zedRefreshingRef = useRef(false);
  const zedCurrentRefreshingRef = useRef(false);

  const schedulerRef = useRef<AutoRefreshSchedulerHandle | null>(null);
  const setupRunningRef = useRef(false);
  const setupPendingRef = useRef(false);
  const destroyedRef = useRef(false);

  const stopScheduler = useCallback(() => {
    schedulerRef.current?.stop();
    schedulerRef.current = null;
  }, []);

  const executeWithGuard = useCallback(
    async (
      refreshingRef: MutableRefObject<boolean>,
      task: () => Promise<void>,
      startMessage: string | null,
      errorMessage: string,
    ) => {
      if (refreshingRef.current) {
        return;
      }

      refreshingRef.current = true;
      try {
        if (startMessage) {
          console.log(startMessage);
        }
        await task();
      } catch (error) {
        console.error(errorMessage, error);
      } finally {
        refreshingRef.current = false;
      }
    },
    [],
  );

  const setupAutoRefresh = useCallback(async () => {
    const setupStartedAt = performance.now();
    console.log('[StartupPerf][AutoRefresh] setupAutoRefresh start');

    if (destroyedRef.current) {
      console.log('[StartupPerf][AutoRefresh] setupAutoRefresh aborted: destroyed flag set');
      return;
    }

    if (setupRunningRef.current) {
      setupPendingRef.current = true;
      console.log('[StartupPerf][AutoRefresh] setupAutoRefresh skipped: previous run still active');
      return;
    }

    setupRunningRef.current = true;

    try {
      do {
        setupPendingRef.current = false;

        try {
          const configInvokeStartedAt = performance.now();
          const config = await invoke<GeneralConfig>('get_general_config');
          console.log(
            `[StartupPerf][AutoRefresh] get_general_config completed in ${(performance.now() - configInvokeStartedAt).toFixed(2)}ms`,
          );

          if (destroyedRef.current) {
            console.log('[StartupPerf][AutoRefresh] setupAutoRefresh aborted after config load: destroyed flag set');
            return;
          }

          try {
            const wakeup = await loadAntigravityWakeupState();
            const normalizedRefreshMinutes = normalizeAntigravityRefreshMinutes(
              config.auto_refresh_minutes,
              hasActiveWakeupQuotaReset(wakeup),
            );
            if (normalizedRefreshMinutes !== config.auto_refresh_minutes) {
              await invoke('save_refresh_interval_config', { autoRefreshMinutes: normalizedRefreshMinutes });
              config.auto_refresh_minutes = normalizedRefreshMinutes;
            }
          } catch (error) {
            console.error('[AutoRefresh] 读取唤醒配置或更新刷新间隔失败:', error);
          }

          await hydrateDurableUiSettings().catch(error => {
            console.warn('[AutoRefresh] 读取刷新偏好失败:', error);
          });
          if (destroyedRef.current) {
            console.log('[StartupPerf][AutoRefresh] setupAutoRefresh aborted before scheduler setup: destroyed flag set');
            return;
          }

          const traePlatforms: TraeRefreshPlatform[] = [];
          if (config.trae_auto_refresh_minutes > 0) traePlatforms.push('trae');
          if (config.trae_solo_auto_refresh_minutes > 0) traePlatforms.push('trae_solo');
          if (config.trae_cn_auto_refresh_minutes > 0) traePlatforms.push('trae_cn');
          if (config.trae_solo_cn_auto_refresh_minutes > 0) traePlatforms.push('trae_solo_cn');
          const traeCurrentAccounts = await traeService.getTraeCurrentAccounts(traePlatforms).catch(error => {
            console.warn('[AutoRefresh] 读取 TRAE 当前账号失败:', error);
            return null;
          });
          if (destroyedRef.current) return;

          const currentRefreshMinutesMap = loadCurrentAccountRefreshMinutesMap();
          const currentAccountEmails = getCurrentAccountEmails();
          // A cold store has no current ID until the official session is read.
          // Resolve overrides in the background, without delaying other schedulers.
          if (config.workbuddy_ai_auto_refresh_minutes > 0 && !isPlatformDisabled('workbuddy_ai')
              && !currentAccountEmails.workbuddy_ai && loadAccountRefreshOverrides().workbuddy_ai) {
            const state = useWorkbuddyAiAccountStore.getState();
            if (!state.loading) {
              if (state.accounts.length) void state.fetchCurrentAccountId();
              else void state.fetchAccounts();
            }
          }
          const resolveTraeCurrentMinutes = (platform: TraeRefreshPlatform): number =>
            traeCurrentAccounts?.[platform] === undefined
              ? 0
              : resolveCurrentMinutes(platform, traeCurrentAccounts[platform]?.email ?? null, currentRefreshMinutesMap);
          const runTraeCurrentRefresh = async (platform: TraeRefreshPlatform) => {
            const account = (await traeService.getTraeCurrentAccounts([platform]))[platform];
            if (account && resolveCurrentMinutes(platform, account.email, currentRefreshMinutesMap) > 0) {
              await refreshTraeToken(account.id);
            }
          };
          const eligibleCodexQuotaAccount = createCodexAutomaticQuotaRefreshPredicate(config.codex_auto_refresh_plan_types);
          const runProviderCurrentRefresh = async (
            fetchCurrentProviderAccountId: () => Promise<string | null>,
            refreshProviderToken: (accountId: string) => Promise<void>,
          ) => {
            const accountId = await fetchCurrentProviderAccountId();
            if (!accountId) {
              return;
            }
            await refreshProviderToken(accountId);
          };
          const runCodebuddyAutomaticRefresh = async (
            platform: 'codebuddy' | 'codebuddy_cn',
            currentOnly: boolean,
          ) => {
            const store = platform === 'codebuddy'
              ? useCodebuddyAccountStore.getState()
              : useCodebuddyCnAccountStore.getState();
            const accountId = currentOnly ? await store.fetchCurrentAccountId() : null;
            if (currentOnly && !accountId) {
              return;
            }
            try {
              await invoke(`refresh_all_${platform}_tokens`, { automatic: true, accountId });
            } finally {
              await store.fetchAccounts();
            }
          };

          // Codex 分组额度策略：继承平台 / 自定义间隔 / 不刷新（最高优先级）
          const codexGroups = await getCodexAccountGroups().catch(() => []);
          const codexCurrentAccountId = useCodexAccountStore.getState().currentAccount?.id;
          const codexCurrentMinutes = resolveCodexAccountAutoRefreshMinutes(
            codexCurrentAccountId ?? '',
            codexGroups,
            resolveCurrentMinutes('codex', currentAccountEmails.codex, currentRefreshMinutesMap),
          );
          const codexCustomRefreshByMinutes =
            await getCodexCustomQuotaRefreshAccountIdsByMinutes().catch(
              () => new Map<number, string[]>(),
            );

          // Provider balances have their own API, but follow the same group schedule.
          const refreshBalances = async (members: CodexAccount[], minutes?: number) => {
            const keys = members.filter(a => !a.frozen && isCodexApiKeyAccount(a) && !isCodexNewApiAccount(a));
            if (!keys.length) return;
            const ids = new Set(minutes === undefined
              ? await getCodexInheritPlatformQuotaRefreshAccountIds(keys.map(a => a.id))
              : (await getCodexCustomQuotaRefreshAccountIdsByMinutes()).get(minutes));
            const selected = keys.filter(a => ids.has(a.id));
            if (selected.length) await refreshCodexApiKeyUsageForAccounts(selected);
          };

          const descriptors: PlatformRefreshDescriptor[] = [
            {
              key: 'codex',
              label: 'Codex',
              intervalMinutes: config.codex_auto_refresh_minutes,
              currentMinutes: codexCurrentMinutes,
              fullRefreshingRef: codexRefreshingRef,
              currentRefreshingRef: codexCurrentRefreshingRef,
              runFullRefresh: async () => {
                try {
                  // 平台间隔只刷「继承平台 + 未分组」；自定义间隔分组由独立任务负责
                  const accounts = useCodexAccountStore.getState().accounts;
                  const refreshableIds = accounts
                    .filter(eligibleCodexQuotaAccount)
                    .map((account) => account.id);
                  const inheritIds =
                    await getCodexInheritPlatformQuotaRefreshAccountIds(refreshableIds);
                  if (inheritIds.length > 0) {
                    await codexService.refreshCodexQuotasBatch(inheritIds, {
                      respectGroupQuotaRefresh: true,
                      background: true,
                    });
                  }
                } finally {
                  await refreshBalances(useCodexAccountStore.getState().accounts).catch((error) => {
                    console.error('[AutoRefresh] Codex API Key usage refresh failed:', error);
                  });
                  await fetchCodexAccounts();
                  await fetchCurrentCodexAccount();
                }
              },
              runCurrentRefresh: async () => {
                if (!useCodexAccountStore.getState().currentAccount?.id) {
                  await fetchCurrentCodexAccount();
                }
                // 首次加载或切号会重建任务，旧任务不能套用之前的刷新间隔。
                const currentId = useCodexAccountStore.getState().currentAccount?.id;
                if (!currentId || currentId !== codexCurrentAccountId) return;
                if (useCodexAccountStore.getState().currentAccount?.frozen) return;
                try {
                  await invoke('refresh_current_codex_quota', { background: true });
                  await fetchCodexAccounts();
                  await fetchCurrentCodexAccount();
                } finally {
                  const currentAccount = useCodexAccountStore.getState().currentAccount;
                  if (currentAccount?.id === currentId && !currentAccount.frozen && isCodexApiKeyAccount(currentAccount)
                    && !(await getCodexQuotaRefreshDisabledAccountIds()).has(currentId)) {
                    await refreshCodexApiKeyUsageForAccounts([currentAccount]).catch((error) => {
                      console.error('[AutoRefresh] Codex API Key usage refresh failed:', error);
                    });
                  }
                }
              },
            },
            {
              key: 'claude',
              label: 'Claude',
              intervalMinutes: config.claude_auto_refresh_minutes,
              currentMinutes: resolveCurrentMinutes('claude', currentAccountEmails.claude, currentRefreshMinutesMap),
              fullRefreshingRef: claudeRefreshingRef,
              currentRefreshingRef: claudeCurrentRefreshingRef,
              runFullRefresh: async () => {
                await refreshAllClaudeQuotas();
              },
              runCurrentRefresh: async () => {
                await runProviderCurrentRefresh(fetchCurrentClaudeAccountId, refreshClaudeQuota);
              },
            },
            {
              key: 'ghcp',
              label: 'GitHub Copilot',
              intervalMinutes: config.ghcp_auto_refresh_minutes,
              currentMinutes: resolveCurrentMinutes('ghcp', currentAccountEmails.ghcp, currentRefreshMinutesMap),
              fullRefreshingRef: ghcpRefreshingRef,
              currentRefreshingRef: ghcpCurrentRefreshingRef,
              runFullRefresh: async () => {
                await refreshAllGhcpTokens();
              },
              runCurrentRefresh: async () => {
                await runProviderCurrentRefresh(fetchCurrentGhcpAccountId, refreshGhcpToken);
              },
            },
            {
              key: 'windsurf',
              label: 'Devin',
              intervalMinutes: config.windsurf_auto_refresh_minutes,
              currentMinutes: resolveCurrentMinutes('windsurf', currentAccountEmails.windsurf, currentRefreshMinutesMap),
              fullRefreshingRef: windsurfRefreshingRef,
              currentRefreshingRef: windsurfCurrentRefreshingRef,
              runFullRefresh: async () => {
                await refreshAllWindsurfTokens();
              },
              runCurrentRefresh: async () => {
                await runProviderCurrentRefresh(
                  fetchCurrentWindsurfAccountId,
                  refreshWindsurfToken,
                );
              },
            },
            {
              key: 'kiro',
              label: 'Kiro',
              intervalMinutes: config.kiro_auto_refresh_minutes,
              currentMinutes: resolveCurrentMinutes('kiro', currentAccountEmails.kiro, currentRefreshMinutesMap),
              fullRefreshingRef: kiroRefreshingRef,
              currentRefreshingRef: kiroCurrentRefreshingRef,
              runFullRefresh: async () => {
                await refreshAllKiroTokens();
              },
              runCurrentRefresh: async () => {
                await runProviderCurrentRefresh(fetchCurrentKiroAccountId, refreshKiroToken);
              },
            },
            {
              key: 'cursor',
              label: 'Grok Build',
              intervalMinutes: config.cursor_auto_refresh_minutes,
              currentMinutes: resolveCurrentMinutes('cursor', currentAccountEmails.cursor, currentRefreshMinutesMap),
              fullRefreshingRef: cursorRefreshingRef,
              currentRefreshingRef: cursorCurrentRefreshingRef,
              runFullRefresh: async () => {
                await refreshAllCursorTokens();
              },
              runCurrentRefresh: async () => {
                await runProviderCurrentRefresh(fetchCurrentCursorAccountId, refreshCursorToken);
              },
            },
            {
              key: 'grok',
              label: 'Grok',
              intervalMinutes: config.grok_auto_refresh_minutes,
              currentMinutes: resolveCurrentMinutes('grok', currentAccountEmails.grok, currentRefreshMinutesMap),
              fullRefreshingRef: grokRefreshingRef,
              currentRefreshingRef: grokCurrentRefreshingRef,
              runFullRefresh: async () => {
                await refreshAllGrokTokens();
              },
              runCurrentRefresh: async () => {
                await runProviderCurrentRefresh(fetchCurrentGrokAccountId, refreshGrokToken);
              },
            },
            {
              key: 'codebuddy',
              label: 'CodeBuddy',
              intervalMinutes: config.codebuddy_auto_refresh_minutes,
              currentMinutes: resolveCurrentMinutes('codebuddy', currentAccountEmails.codebuddy, currentRefreshMinutesMap),
              fullRefreshingRef: codebuddyRefreshingRef,
              currentRefreshingRef: codebuddyCurrentRefreshingRef,
              runFullRefresh: () => runCodebuddyAutomaticRefresh('codebuddy', false),
              runCurrentRefresh: () => runCodebuddyAutomaticRefresh('codebuddy', true),
            },
            {
              key: 'codebuddy_cn',
              label: 'WorkBuddy Code CN',
              intervalMinutes: config.codebuddy_cn_auto_refresh_minutes,
              currentMinutes: resolveCurrentMinutes('codebuddy_cn', currentAccountEmails.codebuddy_cn, currentRefreshMinutesMap),
              fullRefreshingRef: codebuddyCnRefreshingRef,
              currentRefreshingRef: codebuddyCnCurrentRefreshingRef,
              runFullRefresh: () => runCodebuddyAutomaticRefresh('codebuddy_cn', false),
              runCurrentRefresh: () => runCodebuddyAutomaticRefresh('codebuddy_cn', true),
            },
            {
              key: 'workbuddy',
              label: 'WorkBuddy',
              intervalMinutes: config.workbuddy_auto_refresh_minutes,
              currentMinutes: resolveCurrentMinutes('workbuddy', currentAccountEmails.workbuddy, currentRefreshMinutesMap),
              fullRefreshingRef: workbuddyRefreshingRef,
              currentRefreshingRef: workbuddyCurrentRefreshingRef,
              runFullRefresh: async () => {
                await refreshAllWorkbuddyTokens();
              },
              runCurrentRefresh: async () => {
                await runProviderCurrentRefresh(
                  fetchCurrentWorkbuddyAccountId,
                  refreshWorkbuddyToken,
                );
              },
            },
            {
              key: 'workbuddy_ai',
              label: 'WorkBuddy AI',
              intervalMinutes: config.workbuddy_ai_auto_refresh_minutes,
              currentMinutes: resolveCurrentMinutes('workbuddy_ai', currentAccountEmails.workbuddy_ai, currentRefreshMinutesMap),
              fullRefreshingRef: workbuddyAiRefreshingRef,
              currentRefreshingRef: workbuddyAiCurrentRefreshingRef,
              runFullRefresh: async () => {
                await refreshAllWorkbuddyAiTokens();
              },
              runCurrentRefresh: async () => {
                const id = await fetchCurrentWorkbuddyAiAccountId();
                if (!id) return;
                const account = useWorkbuddyAiAccountStore.getState().accounts.find(row => row.id === id);
                if (!account) return;
                const email = getWorkbuddyAccountDisplayEmail(account);
                if (resolveCurrentMinutes('workbuddy_ai', email, currentRefreshMinutesMap) > 0) {
                  await refreshWorkbuddyAiToken(id);
                }
              },
            },
            {
              key: 'minimaxcode',
              label: 'MiniMax Code',
              intervalMinutes: config.minimax_code_auto_refresh_minutes,
              currentMinutes: resolveCurrentMinutes('minimaxcode', currentAccountEmails.minimaxcode, currentRefreshMinutesMap),
              fullRefreshingRef: minimaxcodeRefreshingRef,
              currentRefreshingRef: minimaxcodeCurrentRefreshingRef,
              runFullRefresh: async () => {
                await refreshAllMinimaxCodeTokens();
              },
              runCurrentRefresh: async () => {
                await runProviderCurrentRefresh(
                  fetchCurrentMinimaxCodeAccountId,
                  refreshMinimaxCodeToken,
                );
              },
            },
            {
              key: 'qoder',
              label: 'Qoder',
              intervalMinutes: config.qoder_auto_refresh_minutes,
              currentMinutes: resolveCurrentMinutes('qoder', currentAccountEmails.qoder, currentRefreshMinutesMap),
              fullRefreshingRef: qoderRefreshingRef,
              currentRefreshingRef: qoderCurrentRefreshingRef,
              runFullRefresh: async () => {
                await refreshAllQoderTokens();
              },
              runCurrentRefresh: async () => {
                await runProviderCurrentRefresh(fetchCurrentQoderAccountId, refreshQoderToken);
              },
            },
            {
              key: 'qoder_cn',
              label: 'Qoder CN',
              intervalMinutes: config.qoder_cn_auto_refresh_minutes,
              currentMinutes: resolveCurrentMinutes(
                'qoder_cn',
                currentAccountEmails.qoder_cn,
                currentRefreshMinutesMap,
              ),
              fullRefreshingRef: qoderCnRefreshingRef,
              currentRefreshingRef: qoderCnCurrentRefreshingRef,
              runFullRefresh: async () => {
                await refreshAllQoderCnTokens();
              },
              runCurrentRefresh: async () => {
                await runProviderCurrentRefresh(fetchCurrentQoderCnAccountId, refreshQoderCnToken);
              },
            },
            {
              key: 'zcode',
              label: 'ZCode',
              intervalMinutes: config.zcode_auto_refresh_minutes,
              currentMinutes: resolveCurrentMinutes('zcode', currentAccountEmails.zcode, currentRefreshMinutesMap),
              fullRefreshingRef: zcodeRefreshingRef,
              currentRefreshingRef: zcodeCurrentRefreshingRef,
              runFullRefresh: async () => {
                await refreshAllZcodeTokens();
              },
              runCurrentRefresh: async () => {
                await runProviderCurrentRefresh(fetchCurrentZcodeAccountId, refreshZcodeToken);
              },
            },
            {
              key: 't3code',
              label: 'T3 Code',
              intervalMinutes: config.t3code_auto_refresh_minutes,
              currentMinutes: resolveCurrentMinutes('t3code', currentAccountEmails.t3code, currentRefreshMinutesMap),
              fullRefreshingRef: t3codeRefreshingRef,
              currentRefreshingRef: t3codeCurrentRefreshingRef,
              runFullRefresh: async () => {
                await refreshAllT3codeTokens();
              },
              runCurrentRefresh: async () => {
                await runProviderCurrentRefresh(fetchCurrentT3codeAccountId, refreshT3codeToken);
              },
            },
            {
              key: 'trae',
              label: 'Trae',
              intervalMinutes: config.trae_auto_refresh_minutes,
              currentMinutes: resolveTraeCurrentMinutes('trae'),
              fullRefreshingRef: traeRefreshingRef,
              currentRefreshingRef: traeCurrentRefreshingRef,
              runFullRefresh: async () => {
                await traeService.refreshAllTraeTokens('trae');
                await fetchTraeAccounts();
              },
              runCurrentRefresh: () => runTraeCurrentRefresh('trae'),
            },
            {
              key: 'trae_solo',
              label: 'TraeWork',
              intervalMinutes: config.trae_solo_auto_refresh_minutes,
              currentMinutes: resolveTraeCurrentMinutes('trae_solo'),
              fullRefreshingRef: traeSoloRefreshingRef,
              currentRefreshingRef: traeSoloCurrentRefreshingRef,
              runFullRefresh: async () => {
                await traeService.refreshAllTraeTokens('trae_solo');
                await fetchTraeAccounts();
              },
              runCurrentRefresh: () => runTraeCurrentRefresh('trae_solo'),
            },
            {
              key: 'trae_cn',
              label: 'Trae CN',
              intervalMinutes: config.trae_cn_auto_refresh_minutes,
              currentMinutes: resolveTraeCurrentMinutes('trae_cn'),
              fullRefreshingRef: traeCnRefreshingRef,
              currentRefreshingRef: traeCnCurrentRefreshingRef,
              runFullRefresh: async () => {
                await traeService.refreshAllTraeTokens('trae_cn');
                await fetchTraeAccounts();
              },
              runCurrentRefresh: () => runTraeCurrentRefresh('trae_cn'),
            },
            {
              key: 'trae_solo_cn',
              label: 'TraeWork CN',
              intervalMinutes: config.trae_solo_cn_auto_refresh_minutes,
              currentMinutes: resolveTraeCurrentMinutes('trae_solo_cn'),
              fullRefreshingRef: traeSoloCnRefreshingRef,
              currentRefreshingRef: traeSoloCnCurrentRefreshingRef,
              runFullRefresh: async () => {
                await traeService.refreshAllTraeTokens('trae_solo_cn');
                await fetchTraeAccounts();
              },
              runCurrentRefresh: () => runTraeCurrentRefresh('trae_solo_cn'),
            },
            {
              key: 'zed',
              label: 'Zed',
              intervalMinutes: config.zed_auto_refresh_minutes,
              currentMinutes: resolveCurrentMinutes('zed', currentAccountEmails.zed, currentRefreshMinutesMap),
              fullRefreshingRef: zedRefreshingRef,
              currentRefreshingRef: zedCurrentRefreshingRef,
              runFullRefresh: async () => {
                await refreshAllZedTokens();
              },
              runCurrentRefresh: async () => {
                await runProviderCurrentRefresh(fetchCurrentZedAccountId, refreshZedToken);
              },
            },
          ];

          const tasks: AutoRefreshSchedulerTask[] = [];
          for (const descriptor of descriptors) {
            const canonicalPlatformId = refreshPlatformId(descriptor.key);
            if (descriptor.intervalMinutes > 0) {
              console.log(`[AutoRefresh] ${descriptor.label} 已启用: 每 ${descriptor.intervalMinutes} 分钟`);
              tasks.push({
                key: `full:${descriptor.key}`,
                label: `${descriptor.label} 全量刷新`,
                intervalMs: minutesToMs(descriptor.intervalMinutes),
                // 平台被禁用时跳过一切活动（隐藏只影响显示）
                shouldSkip: () => isPlatformDisabled(canonicalPlatformId),
                run: () =>
                  executeWithGuard(
                    descriptor.fullRefreshingRef,
                    descriptor.runFullRefresh,
                    `[AutoRefresh] 触发 ${descriptor.label} 刷新...`,
                    `[AutoRefresh] ${descriptor.label} 刷新失败:`,
                  ),
              });
            } else {
              console.log(`[AutoRefresh] ${descriptor.label} 已禁用`);
            }

            if (descriptor.intervalMinutes > 0 && descriptor.currentMinutes > 0) {
              console.log(`[AutoRefresh] ${descriptor.label} 当前账号刷新: 每 ${descriptor.currentMinutes} 分钟`);
              tasks.push({
                key: `current:${descriptor.key}`,
                label: `${descriptor.label} 当前账号刷新`,
                intervalMs: minutesToMs(descriptor.currentMinutes),
                shouldSkip: () =>
                  descriptor.fullRefreshingRef.current || isPlatformDisabled(canonicalPlatformId),
                run: () =>
                  executeWithGuard(
                    descriptor.currentRefreshingRef,
                    descriptor.runCurrentRefresh,
                    null,
                    `[AutoRefresh] ${descriptor.label} 当前账号刷新失败:`,
                  ),
              });
            } else {
              console.log(`[AutoRefresh] ${descriptor.label} 当前账号刷新已禁用${descriptor.currentMinutes === -1 ? '（账号级覆盖禁用）' : '（配额自动刷新未开启）'}`);
            }
          }

          const geminiMinutes = config.gemini_desktop_auto_refresh_minutes ?? GEMINI_DEFAULT_REFRESH_MINUTES;
          if (geminiMinutes > 0 && isPlatformAvailable('gemini_desktop')) {
            tasks.push({
              key: 'full:gemini_desktop',
              label: 'Gemini',
              intervalMs: minutesToMs(geminiMinutes),
              shouldSkip: () => isPlatformDisabled('gemini_desktop'),
              run: async () => {
                try {
                  await refreshAllGeminiDesktopAccounts();
                } finally {
                  await useGeminiAccountStore.getState().accountsChanged('auto-refresh');
                }
              },
            });
          }

          // 自定义间隔独立于平台间隔，每个账号最多出现在一个分组任务中。
          for (const [minutes, accountIds] of codexCustomRefreshByMinutes.entries()) {
            if (minutes <= 0 || accountIds.length === 0) {
              continue;
            }
            const hasCurrentTask = config.codex_auto_refresh_minutes > 0 && codexCurrentMinutes === minutes;
            console.log(
              `[AutoRefresh] Codex 分组自定义刷新: 每 ${minutes} 分钟, accounts=${accountIds.length}`,
            );
            tasks.push({
              key: `full:codex-group:${minutes}`,
              label: `Codex 分组自定义刷新 (${minutes}m)`,
              intervalMs: minutesToMs(minutes),
              // 平台被禁用时跳过一切活动（隐藏只影响显示）
              shouldSkip: () => isPlatformDisabled('codex'),
              run: () =>
                executeWithGuard(
                  codexRefreshingRef,
                  async () => {
                    try {
                      // 自定义间隔遵守同一套餐筛选；手动刷新与当前账号任务不受影响
                      const { accounts, currentAccount } = useCodexAccountStore.getState();
                      const accountById = new Map(accounts.map((account) => [account.id, account]));
                      const eligibleIds = accountIds.filter((id) => {
                        const account = accountById.get(id);
                        if (!account || !eligibleCodexQuotaAccount(account)) return false;
                        // 当前账号任务已按同一间隔刷新 OAuth 额度；New API 仍需走批量路径。
                        return !hasCurrentTask || currentAccount?.id !== id || isCodexApiKeyAccount(account);
                      });
                      try {
                        if (eligibleIds.length) {
                          await codexService.refreshCodexQuotasBatch(eligibleIds, {
                            respectGroupQuotaRefresh: true,
                            background: true,
                          });
                        }
                      } finally {
                        await refreshBalances(accounts.filter(a => !hasCurrentTask || currentAccount?.id !== a.id), minutes);
                      }
                    } finally {
                      await fetchCodexAccounts();
                      await fetchCurrentCodexAccount();
                    }
                  },
                  `[AutoRefresh] 触发 Codex 分组自定义刷新 (${minutes}m)...`,
                  `[AutoRefresh] Codex 分组自定义刷新失败 (${minutes}m):`,
                ),
            });
          }

          if (destroyedRef.current) return;
          const scheduler = schedulerRef.current;
          if (scheduler) {
            scheduler.replaceTasks(tasks);
            scheduler.start();
          } else if (tasks.length > 0) {
            schedulerRef.current = createAutoRefreshScheduler(tasks, {
              tickMs: AUTO_REFRESH_TICK_MS,
              maxConcurrent: AUTO_REFRESH_MAX_CONCURRENT,
            });
            schedulerRef.current.start();
          }

          const enabledPlatforms = buildEnabledPlatformsSummary(descriptors);
          console.log(
            `[StartupPerf][AutoRefresh] setupAutoRefresh completed in ${(performance.now() - setupStartedAt).toFixed(2)}ms; enabled=${enabledPlatforms || 'none'}`,
          );
        } catch (err) {
          console.error('[AutoRefresh] 加载配置失败:', err);
          console.error(
            `[StartupPerf][AutoRefresh] setupAutoRefresh failed after ${(performance.now() - setupStartedAt).toFixed(2)}ms:`,
            err,
          );
        }
      } while (setupPendingRef.current && !destroyedRef.current);
    } finally {
      setupRunningRef.current = false;
      console.log(
        `[StartupPerf][AutoRefresh] setupAutoRefresh exit after ${(performance.now() - setupStartedAt).toFixed(2)}ms`,
      );
    }
  }, [
    executeWithGuard,
    fetchCodexAccounts,
    fetchCurrentClaudeAccountId,
    fetchCurrentCodexAccount,
    fetchCurrentCursorAccountId,
    fetchCurrentGrokAccountId,
    fetchCurrentGhcpAccountId,
    fetchCurrentKiroAccountId,
    fetchCurrentQoderAccountId,
    fetchCurrentQoderCnAccountId,
    fetchCurrentZcodeAccountId,
    fetchCurrentT3codeAccountId,
    fetchTraeAccounts,
    fetchCurrentWindsurfAccountId,
    fetchCurrentWorkbuddyAccountId,
    fetchCurrentWorkbuddyAiAccountId,
    fetchCurrentMinimaxCodeAccountId,
    fetchCurrentZedAccountId,
    refreshAllClaudeQuotas,
    refreshAllCursorTokens,
    refreshAllGrokTokens,
    refreshAllGhcpTokens,
    refreshAllKiroTokens,
    refreshAllQoderTokens,
    refreshAllQoderCnTokens,
    refreshAllZcodeTokens,
    refreshAllT3codeTokens,
    refreshAllWindsurfTokens,
    refreshAllWorkbuddyTokens,
    refreshAllWorkbuddyAiTokens,
    refreshAllMinimaxCodeTokens,
    refreshAllZedTokens,
    refreshClaudeQuota,
    refreshCursorToken,
    refreshGrokToken,
    refreshGhcpToken,
    refreshKiroToken,
    refreshQoderToken,
    refreshQoderCnToken,
    refreshZcodeToken,
    refreshT3codeToken,
    refreshTraeToken,
    refreshWindsurfToken,
    refreshWorkbuddyToken,
    refreshWorkbuddyAiToken,
    refreshMinimaxCodeToken,
    refreshZedToken,
  ]);

  useEffect(() => {
    let disposed = false;
    const syncAntigravity = async (freshCurrent: boolean, reason?: string) => {
      if (disposed) return;
      const store = useAccountStore.getState();
      const previousCurrentByTarget = { ...store.currentAccountsByTarget };
      await store.fetchAccounts({ background: true, fresh: true });
      if (disposed) return;
      const selected = getAntigravityRuntimeTarget();
      const other = selected === 'antigravity' ? 'antigravity_ide' : 'antigravity';
      const options = freshCurrent ? { fresh: true } : undefined;
      await store.fetchCurrentAccount(other, options);
      if (!disposed) await store.fetchCurrentAccount(selected, options);
      if (disposed) return;
      if (reason !== 'external_credential_sync' && reason !== 'auto_import_from_local') {
        const nextCurrentByTarget = useAccountStore.getState().currentAccountsByTarget;
        for (const target of [selected, other] as const) {
          const nextId = nextCurrentByTarget[target]?.id ?? null;
          const prevId = previousCurrentByTarget[target]?.id ?? null;
          if (nextId !== prevId) {
            await emitCurrentAccountChanged({
              platformId: target,
              accountId: nextId,
              reason: reason || 'external_credential_sync',
            });
          }
        }
      }
    };
    const stopGroupSync = subscribeTauriEvent('codex:account-groups-changed', async () => {
      if (!disposed) await getCodexAccountGroups(true);
    });
    const syncImports = createImportQuotaSync(() => syncAntigravity(true, 'import-quota-refresh'));
    const unsubscribe = subscribeTauriEvent<AccountSyncEventPayload>(ACCOUNTS_CHANGED_EVENT, async ({ payload }) => {
      if (disposed) return;
      if (payload?.reason === 'login-quota-refresh') {
        switch (payload.platformId) {
          case 'codex': {
            const store = useCodexAccountStore.getState();
            await store.fetchAccounts();
            if (store.currentAccount?.id === payload.accountId) await store.fetchCurrentAccount();
            break;
          }
          case 'workbuddy': await useWorkbuddyAccountStore.getState().fetchAccounts(); break;
          case 'workbuddy_ai': await useWorkbuddyAiAccountStore.getState().fetchAccounts(); break;
          case 'codebuddy': await useCodebuddyAccountStore.getState().fetchAccounts(); break;
          case 'codebuddy_cn': await useCodebuddyCnAccountStore.getState().fetchAccounts(); break;
          case 'github-copilot': await useGitHubCopilotAccountStore.getState().fetchAccounts(); break;
          case 'trae': case 'trae_solo': case 'trae_cn': case 'trae_solo_cn':
            await useTraeAccountStore.getState().fetchAccounts(); break;
        }
        return;
      }
      if (!shouldSyncAntigravityAccountsOnChangedEvent(payload)) {
        return;
      }
      if (payload?.reason === 'import-quota-refresh') await syncImports();
      else await syncAntigravity(shouldRefreshAntigravityCurrentAccountFresh(payload?.reason), payload?.reason);
    });
    const triggerFocusReconcile = createThrottledFocusReconciler(() => reconcileAntigravityActiveAccount());
    const handleWindowFocus = () => {
      if (!disposed) void triggerFocusReconcile();
    };
    const handleVisibilityChange = () => {
      if (!disposed && document.visibilityState === 'visible') {
        void triggerFocusReconcile();
      }
    };
    window.addEventListener('focus', handleWindowFocus);
    document.addEventListener('visibilitychange', handleVisibilityChange);
    let unlistenFocus: UnlistenFn | undefined;
    void listen(TauriEvent.WINDOW_FOCUS, handleWindowFocus).then((fn) => {
      if (disposed) {
        fn();
      } else {
        unlistenFocus = fn;
      }
    });
    return () => {
      disposed = true;
      unsubscribe();
      stopGroupSync();
      unlistenFocus?.();
      window.removeEventListener('focus', handleWindowFocus);
      document.removeEventListener('visibilitychange', handleVisibilityChange);
    };
  }, []);

  useEffect(() => {
    destroyedRef.current = false;
    let disposed = false;
    let unlistenCurrentAccount: UnlistenFn | undefined;
    let startupTimer = window.setTimeout(() => {
      startupTimer = 0;
      console.log(
        `[StartupPerf][AutoRefresh] deferred startup setup triggered after ${STARTUP_AUTO_REFRESH_SETUP_DELAY_MS}ms`,
      );
      void setupAutoRefresh();
    }, STARTUP_AUTO_REFRESH_SETUP_DELAY_MS);

    const handleConfigUpdate = () => {
      if (startupTimer) {
        window.clearTimeout(startupTimer);
        startupTimer = 0;
      }
      console.log('[AutoRefresh] 检测到配置变更，重新设置调度器');
      void setupAutoRefresh();
    };

    const unsubscribeCodex = useCodexAccountStore.subscribe((next, previous) => {
      if (!startupTimer && next.currentAccount?.id !== previous.currentAccount?.id) {
        handleConfigUpdate();
      }
    });
    const unsubscribeWorkbuddyAi = useWorkbuddyAiAccountStore.subscribe((next, previous) => {
      if (next.currentAccountId !== previous.currentAccountId && loadAccountRefreshOverrides().workbuddy_ai) {
        handleConfigUpdate();
      }
    });
    window.addEventListener('config-updated', handleConfigUpdate);
    window.addEventListener(CURRENT_ACCOUNT_REFRESH_PREFERENCES_CHANGED_EVENT, handleConfigUpdate);
    window.addEventListener(WAKEUP_TASKS_UPDATED, handleConfigUpdate);
    void listen(CURRENT_ACCOUNT_CHANGED_EVENT, handleConfigUpdate).then((unlisten) => {
      if (disposed) {
        unlisten();
      } else {
        unlistenCurrentAccount = unlisten;
      }
    });

    return () => {
      disposed = true;
      destroyedRef.current = true;
      setupPendingRef.current = false;
      if (startupTimer) {
        window.clearTimeout(startupTimer);
      }
      stopScheduler();
      unsubscribeCodex();
      unsubscribeWorkbuddyAi();
      unlistenCurrentAccount?.();
      window.removeEventListener('config-updated', handleConfigUpdate);
      window.removeEventListener(CURRENT_ACCOUNT_REFRESH_PREFERENCES_CHANGED_EVENT, handleConfigUpdate);
      window.removeEventListener(WAKEUP_TASKS_UPDATED, handleConfigUpdate);
    };
  }, [setupAutoRefresh, stopScheduler]);
}
