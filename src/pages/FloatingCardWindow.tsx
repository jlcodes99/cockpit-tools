import { useGeminiAccountStore } from '../stores/useGeminiAccountStore';
import { presentGeminiAccount } from '../presentation/geminiAccountPresentation';
import { refreshGeminiDesktopAccount } from '../services/geminiDesktopService';
import './GeminiDesktopPage.css';
import { readMissingLaunchPathApp } from '../utils/appLaunchPath';
import { getMissingAntigravityPathTarget } from '../utils/antigravityRuntimeTarget';
import { useCodexRelayBalanceDisabled } from '../hooks/useCodexRelayBalanceDisabled';
import { isCodexNewApiAccount } from '../types/codex';
import { type CSSProperties, type MouseEvent as ReactMouseEvent, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { ChevronLeft, ChevronRight, ExternalLink, Pin, PinOff, RefreshCw, Star, Undo2, X, Minimize2, Maximize2, Blend } from 'lucide-react';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { invoke } from '@tauri-apps/api/core';
import { TauriEvent, emit, listen } from '@tauri-apps/api/event';
import { useTranslation } from 'react-i18next';
import { dismissBootSplash } from '../utils/bootSplash';
import { useCodexQuotaSync } from '../hooks/useCodexQuotaSync';
import { isCodexLaunchCancelled } from '../utils/codexLaunchCancellation';
import { formatAntigravitySwitchError } from '../utils/antigravitySwitchError';
import { scheduleNextAntigravityQuotaReset } from '../utils/antigravityQuotaReset';
import { useStaticCountdownNow } from '../hooks/useStaticCountdownNow';
import {
  collectAntigravityResetTargetMs,
  collectCodexResetTargetMs,
} from '../utils/staticCountdownClock';
import { formatQoderError } from '../utils/qoderErrors';
import { ClientInitializationStatus } from '../components/ClientInitializationStatus';
import {
  buildAntigravityAccountPresentation,
  buildClaudeAccountPresentation,
  buildCodebuddyAccountPresentation,
  buildCodexAccountPresentation,
  buildCursorAccountPresentation,
  buildGrokAccountPresentation,
  buildGitHubCopilotAccountPresentation,
  buildKiroAccountPresentation,
  buildMiniMaxCodeAccountPresentation,
  buildQoderAccountPresentation,
  buildZcodeAccountPresentation,
  buildT3codeAccountPresentation,
  buildTraeAccountPresentation,
  buildWindsurfAccountPresentation,
  buildWorkbuddyAccountPresentation,
  buildZedAccountPresentation,
  UnifiedAccountPresentation,
} from '../presentation/platformAccountPresentation';
import { DisplayGroup, getDisplayGroups } from '../services/groupService';
import * as traeService from '../services/traeService';
import type { TraePlatformId } from '../services/traeService';
import {
  getFloatingCardContext,
  resizeCurrentFloatingCardWindow,
  saveFloatingCardPosition,
  setCurrentFloatingCardWindowAlwaysOnTop,
  setFloatingCardAlwaysOnTop,
  showInstanceFloatingCardWindow,
  showMainWindowAndNavigate,
  type FloatingCardInstanceContext,
} from '../services/floatingCardService';
import { useAccountStore } from '../stores/useAccountStore';
import { useClaudeAccountStore } from '../stores/useClaudeAccountStore';
import { useCodebuddyAccountStore } from '../stores/useCodebuddyAccountStore';
import { useCodebuddyCnAccountStore } from '../stores/useCodebuddyCnAccountStore';
import { useCodexAccountStore } from '../stores/useCodexAccountStore';
import { useCursorAccountStore } from '../stores/useCursorAccountStore';
import { useGrokAccountStore } from '../stores/useGrokAccountStore';
import { useGitHubCopilotAccountStore } from '../stores/useGitHubCopilotAccountStore';
import { useKiroAccountStore } from '../stores/useKiroAccountStore';
import { usePlatformLayoutStore } from '../stores/usePlatformLayoutStore';
import { useRemoteConfigStore } from '../stores/useRemoteConfigStore';
import { applyReducedMotion } from '../utils/reducedMotion';
import { useQoderAccountStore } from '../stores/useQoderAccountStore';
import { useQoderCnAccountStore } from '../stores/useQoderCnAccountStore';
import { useZcodeAccountStore } from '../stores/useZcodeAccountStore';
import { useT3codeAccountStore } from '../stores/useT3codeAccountStore';
import { useTraeAccountStore } from '../stores/useTraeAccountStore';
import { useWindsurfAccountStore } from '../stores/useWindsurfAccountStore';
import { useWorkbuddyAiAccountStore } from '../stores/useWorkbuddyAiAccountStore';
import { useWorkbuddyAccountStore } from '../stores/useWorkbuddyAccountStore';
import { useMinimaxCodeAccountStore } from '../stores/useMinimaxCodeAccountStore';
import { useZedAccountStore } from '../stores/useZedAccountStore';
import { useCodebuddyCnInstanceStore } from '../stores/useCodebuddyCnInstanceStore';
import { useAntigravityLegacyInstanceStore } from '../stores/useAntigravityLegacyInstanceStore';
import { useClaudeInstanceStore } from '../stores/useClaudeInstanceStore';
import { useCodebuddyInstanceStore } from '../stores/useCodebuddyInstanceStore';
import { useCodexInstanceStore } from '../stores/useCodexInstanceStore';
import * as codexInstanceService from '../services/codexInstanceService';
import { resolveCodexProviderBindAccountId } from '../utils/codexDeepSeekAccess';
import { useCursorInstanceStore } from '../stores/useCursorInstanceStore';
import { useGrokInstanceStore } from '../stores/useGrokInstanceStore';
import { useGitHubCopilotInstanceStore } from '../stores/useGitHubCopilotInstanceStore';
import type { InstanceStoreState } from '../stores/createInstanceStore';
import { useInstanceStore } from '../stores/useInstanceStore';
import { useKiroInstanceStore } from '../stores/useKiroInstanceStore';
import { useQoderInstanceStore } from '../stores/useQoderInstanceStore';
import {
  useTraeCnInstanceStore,
  useTraeInstanceStore,
  useTraeSoloCnInstanceStore,
  useTraeSoloInstanceStore,
} from '../stores/useTraeInstanceStore';
import { useWindsurfInstanceStore } from '../stores/useWindsurfInstanceStore';
import { useWorkbuddyInstanceStore } from '../stores/useWorkbuddyInstanceStore';
import { useMinimaxCodeInstanceStore } from '../stores/useMinimaxCodeInstanceStore';
import { useZcodeInstanceStore } from '../stores/useZcodeInstanceStore';
import { useT3codeInstanceStore } from '../stores/useT3codeInstanceStore';
import { ALL_PLATFORM_IDS, isAccountPlatform, isPlatformAvailable, PLATFORM_PAGE_MAP, PlatformId } from '../types/platform';
import { getTraeAccountPlatformId } from '../types/trae';
import type { InstanceProfile } from '../types/instance';
import { isPrivacyModeEnabledByDefault, maskSensitiveValue } from '../utils/privacy';
import { getPlatformLabel, renderPlatformIcon } from '../utils/platformMeta';
import {
  getRecommendedAntigravityAccount,
  getRecommendedClaudeAccount,
  getRecommendedCodebuddyAccount,
  getRecommendedCodebuddyCnAccount,
  canSwitchCodexFromCard,
  getRecommendedCodexAccount,
  getRecommendedCursorAccount,
  getRecommendedGrokAccount,
  getRecommendedGitHubCopilotAccount,
  getRecommendedKiroAccount,
  getRecommendedMiniMaxCodeAccount,
  getRecommendedQoderAccount,
  getRecommendedZcodeAccount,
  getRecommendedT3codeAccount,
  getRecommendedTraeAccount,
  getRecommendedWindsurfAccount,
  getRecommendedWorkbuddyAccount,
  getRecommendedZedAccount,
  resolveCurrentOrMostRecentAccount,
} from '../utils/floatingCardSelectors';
import { changeLanguage, normalizeLanguage } from '../i18n';
import { SingleSelectDropdown } from '../components/SingleSelectDropdown';
import { useFloatingCardAppearance } from '../hooks/useFloatingCardAppearance';
import { useFloatingCardClose } from '../hooks/useFloatingCardClose';
import { useEscCloseTopmost } from '../hooks/useEscClose';
import { useModalFocusTrap } from '../hooks/useModalFocusTrap';
import { platformPlanBadgeClasses } from '../presentation/platformPlanBadge';
import { useDurableUiSetting } from '../hooks/useDurableUiSetting';
import { FLOATING_CARD_PLATFORM_STORAGE_KEY } from '../utils/durableUiSettings';
import { floatingCardResizeHeight, measureFloatingCardContentHeight, nextFloatingCardOpacity } from '../utils/floatingCardAppearance';
import {
  ACCOUNTS_CHANGED_EVENT,
  ACTIVE_PLATFORM_FOCUS_EVENT,
  CURRENT_ACCOUNT_CHANGED_EVENT,
  createThrottledFocusReconciler,
  isAntigravityPlatformId,
  isBackgroundAccountSyncReason,
  matchesFloatingCardSyncPlatform,
  persistFloatingCardPlatform,
  resolveFloatingCardSyncedViewedAccountId,
  shouldFollowCurrentAccountPlatformSwitch,
  type AccountSyncEventPayload,
  type ActivePlatformFocusPayload,
} from '../utils/accountSyncEvents';
import { reconcileAntigravityActiveAccount } from '../services/accountService';
import './FloatingCardWindow.css';
import '../components/workspace/workspaceFloating.css';

const windowInstance = getCurrentWindow();
const FLOATING_CARD_WINDOW_LABEL = 'floating-card';
const INSTANCE_FLOATING_CARD_WINDOW_LABEL_PREFIX = 'instance-floating-card-';
const DEFAULT_INSTANCE_ID = '__default__';
const FLOATING_CARD_NO_DRAG_SELECTOR =
  'button, select, input, textarea, a, option, [role="button"], [role="option"], [role="listbox"], .floating-card-platform-dropdown, [data-floating-card-no-drag="true"]';

type FloatingCardGeneralConfig = {
  language: string;
  theme: string;
  theme_color?: string;
  reduced_motion_enabled: boolean;
  ui_scale?: number;
  floating_card_always_on_top?: boolean;
  floating_card_confirm_on_close?: boolean;
};

type FloatingCardAccount =
  | ReturnType<typeof useGeminiAccountStore.getState>['accounts'][number]
  | ReturnType<typeof useAccountStore.getState>['accounts'][number]
  | ReturnType<typeof useCodexAccountStore.getState>['accounts'][number]
  | ReturnType<typeof useClaudeAccountStore.getState>['accounts'][number]
  | ReturnType<typeof useGitHubCopilotAccountStore.getState>['accounts'][number]
  | ReturnType<typeof useWindsurfAccountStore.getState>['accounts'][number]
  | ReturnType<typeof useKiroAccountStore.getState>['accounts'][number]
  | ReturnType<typeof useCursorAccountStore.getState>['accounts'][number]
  | ReturnType<typeof useGrokAccountStore.getState>['accounts'][number]
  | ReturnType<typeof useCodebuddyAccountStore.getState>['accounts'][number]
  | ReturnType<typeof useCodebuddyCnAccountStore.getState>['accounts'][number]
  | ReturnType<typeof useQoderAccountStore.getState>['accounts'][number]
  | ReturnType<typeof useZcodeAccountStore.getState>['accounts'][number]
  | ReturnType<typeof useT3codeAccountStore.getState>['accounts'][number]
  | ReturnType<typeof useTraeAccountStore.getState>['accounts'][number]
  | ReturnType<typeof useWorkbuddyAccountStore.getState>['accounts'][number]
  | ReturnType<typeof useMinimaxCodeAccountStore.getState>['accounts'][number]
  | ReturnType<typeof useZedAccountStore.getState>['accounts'][number];

type FloatingCardInstanceStoreApi = Pick<
  InstanceStoreState,
  'refreshInstances' | 'updateInstance' | 'startInstance' | 'openInstanceWindow'
>;

function isTraeSuitePlatform(platformId: PlatformId): platformId is TraePlatformId {
  return (
    platformId === 'trae' ||
    platformId === 'trae_solo' ||
    platformId === 'trae_cn' ||
    platformId === 'trae_solo_cn'
  );
}

function resolveCurrentAccountById<T extends { id: string }>(
  accounts: T[],
  currentId: string | null | undefined,
): T | null {
  if (!currentId) return null;
  return accounts.find((account) => account.id === currentId) ?? null;
}

function resolveAppliedTheme(theme: string): 'light' | 'dark' {
  if (theme === 'system') {
    return window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
  }
  return theme === 'dark' ? 'dark' : 'light';
}

function resolveInstanceStoreApi(platformId: PlatformId): FloatingCardInstanceStoreApi | null {
  switch (platformId) {
    case 'antigravity':
      return useAntigravityLegacyInstanceStore.getState();
    case 'antigravity_ide':
      return useInstanceStore.getState();
    case 'codex':
      return useCodexInstanceStore.getState();
    case 'codex_api_service':
    case 'gemini_desktop':
    case 'workbuddy_ai':
    case 'codebuddy_cli':
      return null;
    case 'claude_manager':
      return useClaudeInstanceStore.getState();
    case 'github-copilot':
      return useGitHubCopilotInstanceStore.getState();
    case 'windsurf':
      return useWindsurfInstanceStore.getState();
    case 'kiro':
      return useKiroInstanceStore.getState();
    case 'cursor':
      return useCursorInstanceStore.getState();
    case 'grok':
      return useGrokInstanceStore.getState();
    case 'codebuddy':
      return useCodebuddyInstanceStore.getState();
    case 'codebuddy_cn':
      return useCodebuddyCnInstanceStore.getState();
    case 'qoder':
      return useQoderInstanceStore.getState();
    // Multi-instance launch is not supported for the CN clients.
    case 'qoder_cn':
      return null;
    case 'trae':
      return useTraeInstanceStore.getState();
    case 'trae_solo':
      return useTraeSoloInstanceStore.getState();
    case 'trae_cn':
      return useTraeCnInstanceStore.getState();
    case 'trae_solo_cn':
      return useTraeSoloCnInstanceStore.getState();
    case 'workbuddy':
      return useWorkbuddyInstanceStore.getState();
    case 'minimaxcode':
      return useMinimaxCodeInstanceStore.getState();
    case 'zcode':
      return useZcodeInstanceStore.getState();
    case 't3code':
      return useT3codeInstanceStore.getState();
    case 'orca':
    case 'zed':
      return null;
  }
}

function findInstanceById(instances: InstanceProfile[], instanceId: string): InstanceProfile | null {
  return instances.find((instance) => instance.id === instanceId) ?? null;
}

export function FloatingCardWindow() {
  const relayBalanceDisabled = useCodexRelayBalanceDisabled();
  useCodexQuotaSync();
  const { t, i18n } = useTranslation();
  const badgeStyle = useDurableUiSetting('agtools.codex_plan_badge_style');
  const [themeColor, setThemeColor] = useState('default');
  useLayoutEffect(() => {
    const root = document.documentElement;
    root.dataset.themeColor = themeColor;
    return () => { delete root.dataset.themeColor; };
  }, [themeColor]);
  const locale = i18n.resolvedLanguage ?? i18n.language;
  const { accounts: geminiAccounts, currentAccountId: geminiCurrentId, lastSuccessfulUsage: geminiUsage } = useGeminiAccountStore();
  const currentWindowLabel = windowInstance.label;
  const isPrimaryFloatingCardWindow = currentWindowLabel === FLOATING_CARD_WINDOW_LABEL;
  const isInstanceFloatingCardWindow = currentWindowLabel.startsWith(
    INSTANCE_FLOATING_CARD_WINDOW_LABEL_PREFIX,
  );
  const orderedPlatformIds = usePlatformLayoutStore((state) => state.orderedPlatformIds);
  // 与平台布局「菜单栏显示」勾选一致（trayPlatformIds）
  const trayPlatformIds = usePlatformLayoutStore((state) => state.trayPlatformIds);
  const remoteHiddenPlatformIds = useRemoteConfigStore((state) => state.hiddenPlatformIds);
  const fetchRemoteConfigState = useRemoteConfigStore((state) => state.fetchState);
  const { accounts: agAccounts, currentAccountsByTarget: agCurrentAccountsByTarget } = useAccountStore();
  const { accounts: codexAccounts, currentAccount: codexCurrent } = useCodexAccountStore();
  const {
    accounts: claudeAccounts,
    currentAccountId: claudeCurrentId,
  } = useClaudeAccountStore();
  const {
    accounts: githubCopilotAccounts,
    currentAccountId: githubCopilotCurrentId,
  } = useGitHubCopilotAccountStore();
  const {
    accounts: windsurfAccounts,
    currentAccountId: windsurfCurrentId,
  } = useWindsurfAccountStore();
  const {
    accounts: kiroAccounts,
    currentAccountId: kiroCurrentId,
  } = useKiroAccountStore();
  const {
    accounts: cursorAccounts,
    currentAccountId: cursorCurrentId,
  } = useCursorAccountStore();
  const {
    accounts: grokAccounts,
    currentAccountId: grokCurrentId,
  } = useGrokAccountStore();
  const {
    accounts: codebuddyAccounts,
    currentAccountId: codebuddyCurrentId,
  } = useCodebuddyAccountStore();
  const {
    accounts: codebuddyCnAccounts,
    currentAccountId: codebuddyCnCurrentId,
  } = useCodebuddyCnAccountStore();
  const {
    accounts: qoderAccounts,
    currentAccountId: qoderCurrentId,
  } = useQoderAccountStore();
  const {
    accounts: qoderCnAccounts,
    currentAccountId: qoderCnCurrentId,
  } = useQoderCnAccountStore();
  const {
    accounts: zcodeAccounts,
    currentAccountId: zcodeCurrentId,
  } = useZcodeAccountStore();
  const {
    accounts: t3codeAccounts,
    currentAccountId: t3codeCurrentId,
  } = useT3codeAccountStore();
  const {
    accounts: traeAccounts,
    currentAccountId: traeCurrentId,
  } = useTraeAccountStore();
  const [traeCurrentAccountIds, setTraeCurrentAccountIds] = useState<Partial<Record<TraePlatformId, string | null>>>({});
  const {
    accounts: workbuddyAccounts,
    currentAccountId: workbuddyCurrentId,
  } = useWorkbuddyAccountStore();
  const { accounts: workbuddyAiAccounts, currentAccountId: workbuddyAiCurrentId } = useWorkbuddyAiAccountStore();
  const {
    accounts: minimaxCodeAccounts,
    currentAccountId: minimaxCodeCurrentId,
  } = useMinimaxCodeAccountStore();
  const {
    accounts: zedAccounts,
    currentAccountId: zedCurrentId,
  } = useZedAccountStore();
  const shellRef = useRef<HTMLDivElement | null>(null);
  const appearance = useFloatingCardAppearance();
  const previousInstanceContextRef = useRef<FloatingCardInstanceContext | null>(null);
  const [displayGroups, setDisplayGroups] = useState<DisplayGroup[]>([]);
  const storedPlatform = useDurableUiSetting(FLOATING_CARD_PLATFORM_STORAGE_KEY) as PlatformId | null;
  const savedPlatform = storedPlatform && ALL_PLATFORM_IDS.includes(storedPlatform) ? storedPlatform : null;
  const [selectedPlatform, setSelectedPlatform] = useState<PlatformId>(savedPlatform ?? 'antigravity');
  const [agQuotaResetTick, setAgQuotaResetTick] = useState(0);
  const agResetAccounts = useMemo(
    () => (selectedPlatform === 'antigravity' || selectedPlatform === 'antigravity_ide' ? agAccounts : []),
    [agAccounts, selectedPlatform],
  );
  useEffect(
    () => scheduleNextAntigravityQuotaReset(agResetAccounts, () => setAgQuotaResetTick((tick) => tick + 1)),
    [agQuotaResetTick, agResetAccounts],
  );
  const [instanceContext, setInstanceContext] = useState<FloatingCardInstanceContext | null>(null);
  const [viewedAccountIds, setViewedAccountIds] = useState<Partial<Record<PlatformId, string | null>>>({});
  const [privacyModeEnabled, setPrivacyModeEnabled] = useState<boolean>(() =>
    isPrivacyModeEnabledByDefault(),
  );
  const [alwaysOnTop, setAlwaysOnTop] = useState(false);
  const [confirmOnClose, setConfirmOnClose] = useState(true);
  const [switchingAccountId, setSwitchingAccountId] = useState<string | null>(null);
  const [refreshingAccountId, setRefreshingAccountId] = useState<string | null>(null);
  const [errorText, setErrorText] = useState<string | null>(null);
  const closeCard = useFloatingCardClose(isPrimaryFloatingCardWindow, confirmOnClose, setConfirmOnClose, setErrorText);
  const closeDialog = useRef<HTMLDivElement>(null);
  const closeAlert = useRef<HTMLDivElement>(null);
  const requestClose = useRef(closeCard.request);
  requestClose.current = closeCard.request;
  useModalFocusTrap(closeDialog, closeCard.open);
  useEscCloseTopmost(closeCard.open, closeCard.dismiss, closeDialog);
  useEffect(() => {
    if (closeCard.error) closeAlert.current?.scrollIntoView({ block: 'nearest' });
  }, [closeCard.error]);
  const [platformLoading, setPlatformLoading] = useState(false);
  const remoteHiddenPlatformSet = useMemo(
    () => new Set(remoteHiddenPlatformIds),
    [remoteHiddenPlatformIds],
  );

  const platformOrder = useMemo(() => {
    const seen = new Set<PlatformId>();
    const ordered: PlatformId[] = [];
    const trayEnabled = new Set(trayPlatformIds);

    // Prefer layout order, but only platforms enabled for menu bar (菜单栏显示).
    for (const platformId of orderedPlatformIds) {
      if (!ALL_PLATFORM_IDS.includes(platformId) || seen.has(platformId)) continue;
      if (!isAccountPlatform(platformId)) continue;
      if (remoteHiddenPlatformSet.has(platformId)) continue;
      if (!trayEnabled.has(platformId)) continue;
      ordered.push(platformId);
      seen.add(platformId);
    }

    // Keep tray-enabled platforms that are not yet in orderedPlatformIds.
    for (const platformId of trayPlatformIds) {
      if (!ALL_PLATFORM_IDS.includes(platformId) || seen.has(platformId)) continue;
      if (!isAccountPlatform(platformId)) continue;
      if (remoteHiddenPlatformSet.has(platformId)) continue;
      ordered.push(platformId);
      seen.add(platformId);
    }

    return ordered;
  }, [orderedPlatformIds, remoteHiddenPlatformSet, trayPlatformIds]);

  useEffect(() => {
    void fetchRemoteConfigState(false);
  }, [fetchRemoteConfigState]);

  useEffect(() => {
    if (instanceContext) return;
    if (savedPlatform && (platformOrder.length === 0 || platformOrder.includes(savedPlatform))) {
      setSelectedPlatform(savedPlatform);
    } else if (platformOrder.length > 0) {
      setSelectedPlatform(current => platformOrder.includes(current) ? current : platformOrder[0]);
    }
  }, [instanceContext, platformOrder, savedPlatform]);

  useEffect(() => {
    let disposed = false;
    let unlistenFocus: (() => void) | null = null;

    const syncFloatingCardContext = async () => {
      try {
        const nextContext = await getFloatingCardContext(currentWindowLabel);
        if (!disposed) {
          setInstanceContext(nextContext);
        }
      } catch (error) {
        console.error('Failed to load floating card context:', error);
      }
    };

    const triggerFocusReconcile = createThrottledFocusReconciler(() =>
      reconcileAntigravityActiveAccount(),
    );

    const bindFloatingCardContext = async () => {
      await syncFloatingCardContext();
      if (disposed) return;
      const stop = await listen(TauriEvent.WINDOW_FOCUS, async () => {
        if (disposed) return;
        await syncFloatingCardContext();
        if (disposed) return;
        void triggerFocusReconcile();
      });
      if (disposed) {
        stop();
        return;
      }
      unlistenFocus = stop;
    };

    void bindFloatingCardContext();

    return () => {
      disposed = true;
      unlistenFocus?.();
    };
  }, [currentWindowLabel]);

  useEffect(() => {
    const previousContext = previousInstanceContextRef.current;

    if (instanceContext) {
      if (selectedPlatform !== instanceContext.platformId) {
        setSelectedPlatform(instanceContext.platformId);
      }
      setViewedAccountIds((prev) => {
        if (prev[instanceContext.platformId] === instanceContext.boundAccountId) {
          return prev;
        }
        return {
          ...prev,
          [instanceContext.platformId]: instanceContext.boundAccountId,
        };
      });
    } else if (previousContext) {
      const restoredPlatform = savedPlatform && (platformOrder.length === 0 || platformOrder.includes(savedPlatform))
        ? savedPlatform : platformOrder[0] ?? 'antigravity';
      if (selectedPlatform !== restoredPlatform) {
        setSelectedPlatform(restoredPlatform);
      }
    }

    previousInstanceContextRef.current = instanceContext;
  }, [instanceContext, platformOrder, savedPlatform, selectedPlatform]);

  const syncPrivacyMode = useCallback(() => {
    setPrivacyModeEnabled(isPrivacyModeEnabledByDefault());
  }, []);

  const maskAccountText = useCallback(
    (value?: string | null) => maskSensitiveValue(value, privacyModeEnabled),
    [privacyModeEnabled],
  );
  const closeConfirmPath = useMemo(
    () =>
      isPrimaryFloatingCardWindow || !isInstanceFloatingCardWindow
        ? [
            t('nav.settings', '设置'),
            t('settings.general.commonTitle', '通用'),
            t('settings.general.floatingCardShowNowAction', '显示悬浮卡片'),
          ].join(' > ')
        : [
            t('instances.title', '应用多开'),
            instanceContext?.instanceName || t('instances.defaultName', '默认实例'),
          ].join(' > '),
    [instanceContext?.instanceName, isInstanceFloatingCardWindow, isPrimaryFloatingCardWindow, t],
  );

  const fetchPlatformData = useCallback(async (
    platformId: PlatformId,
    options?: { allowEmpty?: boolean; fresh?: boolean },
  ) => {
    setPlatformLoading(true);
    try {
      switch (platformId) {
        case 'gemini_desktop':
          await useGeminiAccountStore.getState().fetchAccounts();
          break;
        case 'antigravity':
        case 'antigravity_ide': {
          await Promise.allSettled([
            useAccountStore.getState().fetchAccounts({
              background: options?.fresh,
              fresh: options?.fresh,
              allowEmpty: options?.allowEmpty,
            }),
            useAccountStore.getState().fetchCurrentAccount(platformId, {
              fresh: options?.fresh,
              allowEmpty: options?.allowEmpty,
            }),
          ]);
          const groups = await getDisplayGroups();
          setDisplayGroups(groups);
          break;
        }
        case 'codex':
          await Promise.allSettled([
            useCodexAccountStore.getState().fetchAccounts({
              allowEmpty: options?.allowEmpty,
            }),
            useCodexAccountStore.getState().fetchCurrentAccount({
              allowEmpty: options?.allowEmpty,
            }),
          ]);
          break;
        case 'codex_api_service':
          break;
        case 'claude_manager':
          await Promise.allSettled([
            useClaudeAccountStore.getState().fetchAccounts(),
            useClaudeAccountStore.getState().fetchCurrentAccountId(),
          ]);
          break;
        case 'github-copilot':
          await useGitHubCopilotAccountStore.getState().fetchAccounts();
          break;
        case 'windsurf':
          await useWindsurfAccountStore.getState().fetchAccounts();
          break;
        case 'kiro':
          await useKiroAccountStore.getState().fetchAccounts();
          break;
        case 'cursor':
          await useCursorAccountStore.getState().fetchAccounts();
          break;
        case 'grok':
          await useGrokAccountStore.getState().fetchAccounts();
          break;
        case 'codebuddy':
          await useCodebuddyAccountStore.getState().fetchAccounts();
          break;
        case 'codebuddy_cn':
          await useCodebuddyCnAccountStore.getState().fetchAccounts();
          break;
        case 'qoder':
          await useQoderAccountStore.getState().fetchAccounts();
          break;
        case 'qoder_cn':
          await useQoderCnAccountStore.getState().fetchAccounts();
          break;
        case 'zcode':
          await useZcodeAccountStore.getState().fetchAccounts();
          break;
        case 't3code':
          await useT3codeAccountStore.getState().fetchAccounts();
          break;
        case 'trae':
        case 'trae_solo':
        case 'trae_cn':
        case 'trae_solo_cn': {
          const [, variantCurrentId] = await Promise.all([
            useTraeAccountStore.getState().fetchAccounts(),
            traeService.getTraeCurrentAccountId(platformId).catch(() => null),
          ]);
          setTraeCurrentAccountIds((prev) => (
            prev[platformId] === variantCurrentId
              ? prev
              : { ...prev, [platformId]: variantCurrentId }
          ));
          break;
        }
        case 'workbuddy_ai':
          await useWorkbuddyAiAccountStore.getState().fetchAccounts();
          break;
        case 'workbuddy':
          await useWorkbuddyAccountStore.getState().fetchAccounts();
          break;
        case 'minimaxcode':
          await useMinimaxCodeAccountStore.getState().fetchAccounts();
          break;
        case 'zed':
          await useZedAccountStore.getState().fetchAccounts();
          break;
      }
    } finally {
      setPlatformLoading(false);
    }
  }, []);

  useEffect(() => {
    void fetchPlatformData(selectedPlatform);
  }, [fetchPlatformData, selectedPlatform]);

  useEffect(() => {
    let disposed = false;
    let unlistenAccountsChanged: (() => void) | null = null;
    let unlistenCurrentAccountChanged: (() => void) | null = null;
    let unlistenActivePlatformFocus: (() => void) | null = null;

    const bindAccountSyncListeners = async () => {
      const stopAccountsChanged = await listen<AccountSyncEventPayload>(
        ACCOUNTS_CHANGED_EVENT,
        async (event) => {
          if (disposed) return;
          const payload = event.payload;
          if (
            !payload ||
            !matchesFloatingCardSyncPlatform(payload.platformId, selectedPlatform) ||
            payload.sourceWindowLabel === currentWindowLabel
          ) {
            return;
          }
          const isSyncReason = isBackgroundAccountSyncReason(payload.reason);
          await fetchPlatformData(selectedPlatform, {
            allowEmpty: payload.reason === 'delete',
            fresh: isSyncReason || Boolean(payload.accountId),
          });
          if (
            !disposed &&
            !instanceContext &&
            isAntigravityPlatformId(selectedPlatform) &&
            isSyncReason
          ) {
            const fetchedCurrentId =
              useAccountStore.getState().currentAccountsByTarget[
                selectedPlatform as 'antigravity' | 'antigravity_ide'
              ]?.id ?? null;
            const nextViewedId = resolveFloatingCardSyncedViewedAccountId(
              payload,
              selectedPlatform,
              fetchedCurrentId,
            );
            if (nextViewedId !== undefined) {
              setViewedAccountIds((prev) => ({
                ...prev,
                [selectedPlatform]: nextViewedId,
              }));
            }
          }
        },
      );
      if (disposed) {
        stopAccountsChanged();
        return;
      }
      unlistenAccountsChanged = stopAccountsChanged;

      const stopCurrentAccountChanged = await listen<AccountSyncEventPayload>(
        CURRENT_ACCOUNT_CHANGED_EVENT,
        async (event) => {
          if (disposed) return;
          const payload = event.payload;
          if (
            !payload ||
            !isPlatformAvailable(payload.platformId) ||
            payload.sourceWindowLabel === currentWindowLabel ||
            instanceContext
          ) {
            return;
          }
          const matchesSelected = matchesFloatingCardSyncPlatform(payload.platformId, selectedPlatform);
          if (!matchesSelected && !shouldFollowCurrentAccountPlatformSwitch(payload, selectedPlatform)) {
            return;
          }
          let targetPlatform = selectedPlatform;
          // 主窗口在某平台切号/使用时，悬浮窗跟随到该平台（例如 Grok），不再锁死 antigravity；
          // 后台同步原因不打断用户当前正在查看的其它平台。
          if (!matchesSelected) {
            if (disposed) return;
            targetPlatform = payload.platformId;
            setSelectedPlatform(payload.platformId);
            persistFloatingCardPlatform(payload.platformId);
          }
          await fetchPlatformData(targetPlatform, { fresh: true });
          if (disposed) return;
          const fetchedCurrentId = isAntigravityPlatformId(targetPlatform)
            ? useAccountStore.getState().currentAccountsByTarget[
                targetPlatform as 'antigravity' | 'antigravity_ide'
              ]?.id ?? null
            : payload.accountId ?? null;
          const resolvedViewedId = isAntigravityPlatformId(targetPlatform)
            ? resolveFloatingCardSyncedViewedAccountId(payload, targetPlatform, fetchedCurrentId)
            : payload.accountId ?? null;
          setViewedAccountIds((prev) => ({
            ...prev,
            [targetPlatform]: resolvedViewedId === undefined ? null : resolvedViewedId,
          }));
        },
      );
      if (disposed) {
        stopCurrentAccountChanged();
        return;
      }
      unlistenCurrentAccountChanged = stopCurrentAccountChanged;

      const stopActivePlatformFocus = await listen<ActivePlatformFocusPayload>(
        ACTIVE_PLATFORM_FOCUS_EVENT,
        (event) => {
          if (disposed) return;
          const payload = event.payload;
          if (!payload?.platformId || instanceContext) {
            return;
          }
          if (payload.sourceWindowLabel === currentWindowLabel) {
            return;
          }
          if (!ALL_PLATFORM_IDS.includes(payload.platformId)) {
            return;
          }
          setSelectedPlatform(payload.platformId);
        },
      );
      if (disposed) {
        stopActivePlatformFocus();
        return;
      }
      unlistenActivePlatformFocus = stopActivePlatformFocus;
    };

    void bindAccountSyncListeners();

    return () => {
      disposed = true;
      unlistenAccountsChanged?.();
      unlistenCurrentAccountChanged?.();
      unlistenActivePlatformFocus?.();
    };
  }, [
    currentWindowLabel,
    fetchPlatformData,
    instanceContext,
    selectedPlatform,
  ]);

  useEffect(() => {
    const rootElement = document.getElementById('root');
    document.documentElement.classList.add('floating-card-overlay-root');
    document.body.classList.add('floating-card-overlay-root');
    rootElement?.classList.add('floating-card-overlay-root');
    dismissBootSplash();

    return () => {
      document.documentElement.classList.remove('floating-card-overlay-root');
      document.body.classList.remove('floating-card-overlay-root');
      rootElement?.classList.remove('floating-card-overlay-root');
    };
  }, []);

  useEffect(() => {
    let disposed = false;
    let cleanupThemeWatcher: (() => void) | null = null;
    let unlistenFocus: (() => void) | null = null;

    const applyTheme = (theme: string) => {
      const appliedTheme = resolveAppliedTheme(theme);
      document.documentElement.setAttribute('data-theme', appliedTheme);
      document.body.setAttribute('data-theme', appliedTheme);
    };

    const watchSystemTheme = () => {
      const mediaQuery = window.matchMedia('(prefers-color-scheme: dark)');
      const handleChange = () => applyTheme('system');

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

    const loadGeneralConfig = async () => {
      try {
        const config = await invoke<FloatingCardGeneralConfig>('get_general_config');
        if (disposed) return;

        await changeLanguage(normalizeLanguage(config.language));
        cleanupThemeWatcher?.();
        cleanupThemeWatcher = null;
        applyTheme(config.theme);
        setThemeColor(config.theme_color?.trim() || 'default');
        applyReducedMotion(config.reduced_motion_enabled);
        if (config.theme === 'system') {
          cleanupThemeWatcher = watchSystemTheme();
        }
        await getCurrentWebview().setZoom(
          typeof config.ui_scale === 'number' && Number.isFinite(config.ui_scale)
            ? Math.min(2, Math.max(0.3, config.ui_scale))
            : 1,
        );
        setAlwaysOnTop(Boolean(config.floating_card_always_on_top));
        setConfirmOnClose(config.floating_card_confirm_on_close !== false);
      } catch (error) {
        console.error('Failed to apply floating card config:', error);
      }
    };

    const bindGeneralConfig = async () => {
      await loadGeneralConfig();
      if (disposed) return;
      const stop = await listen(TauriEvent.WINDOW_FOCUS, loadGeneralConfig);
      if (disposed) {
        stop();
        return;
      }
      unlistenFocus = stop;
    };

    void bindGeneralConfig();

    return () => {
      disposed = true;
      cleanupThemeWatcher?.();
      unlistenFocus?.();
    };
  }, []);

  useEffect(() => {
    syncPrivacyMode();

    const handleVisibilityChange = () => {
      if (document.visibilityState === 'visible') {
        syncPrivacyMode();
      }
    };

    window.addEventListener('focus', syncPrivacyMode);
    window.addEventListener('storage', syncPrivacyMode);
    document.addEventListener('visibilitychange', handleVisibilityChange);

    return () => {
      window.removeEventListener('focus', syncPrivacyMode);
      window.removeEventListener('storage', syncPrivacyMode);
      document.removeEventListener('visibilitychange', handleVisibilityChange);
    };
  }, [syncPrivacyMode]);

  useEffect(() => {
    const listeners = [
      windowInstance.onCloseRequested((event) => {
        event.preventDefault();
        void requestClose.current();
      }),
      listen<string>('settings:language_changed', (event) => {
        void changeLanguage(normalizeLanguage(event.payload));
      }),
      windowInstance.onMoved(({ payload }) => {
        if (!isPrimaryFloatingCardWindow) return;
        void saveFloatingCardPosition(payload.x, payload.y).catch((error) => {
          console.error('Failed to persist floating card position:', error);
        });
      }),
    ];
    for (const listener of listeners) {
      void listener.catch(error => console.warn('Floating card listener failed:', error));
    }
    return () => {
      for (const listener of listeners) {
        void listener.then(unlisten => unlisten(), () => undefined)
          .catch(error => console.warn('Floating card listener cleanup failed:', error));
      }
    };
  }, [isPrimaryFloatingCardWindow]);

  const githubCopilotCurrent = useMemo(
    () => resolveCurrentOrMostRecentAccount(githubCopilotAccounts, githubCopilotCurrentId),
    [githubCopilotAccounts, githubCopilotCurrentId],
  );
  const windsurfCurrent = useMemo(
    () => resolveCurrentAccountById(windsurfAccounts, windsurfCurrentId),
    [windsurfAccounts, windsurfCurrentId],
  );
  const kiroCurrent = useMemo(
    () => resolveCurrentAccountById(kiroAccounts, kiroCurrentId),
    [kiroAccounts, kiroCurrentId],
  );
  const cursorCurrent = useMemo(
    () => resolveCurrentAccountById(cursorAccounts, cursorCurrentId),
    [cursorAccounts, cursorCurrentId],
  );
  const grokCurrent = useMemo(
    () => resolveCurrentAccountById(grokAccounts, grokCurrentId),
    [grokAccounts, grokCurrentId],
  );
  const codebuddyCurrent = useMemo(
    () => resolveCurrentAccountById(codebuddyAccounts, codebuddyCurrentId),
    [codebuddyAccounts, codebuddyCurrentId],
  );
  const codebuddyCnCurrent = useMemo(
    () => resolveCurrentAccountById(codebuddyCnAccounts, codebuddyCnCurrentId),
    [codebuddyCnAccounts, codebuddyCnCurrentId],
  );
  const qoderCurrent = useMemo(
    () => resolveCurrentAccountById(qoderAccounts, qoderCurrentId),
    [qoderAccounts, qoderCurrentId],
  );
  const qoderCnCurrent = useMemo(
    () => resolveCurrentAccountById(qoderCnAccounts, qoderCnCurrentId),
    [qoderCnAccounts, qoderCnCurrentId],
  );
  const zcodeCurrent = useMemo(
    () => resolveCurrentAccountById(zcodeAccounts, zcodeCurrentId),
    [zcodeAccounts, zcodeCurrentId],
  );
  const t3codeCurrent = useMemo(
    () => resolveCurrentAccountById(t3codeAccounts, t3codeCurrentId),
    [t3codeAccounts, t3codeCurrentId],
  );
  const traeVariantAccounts = useMemo(
    () => (
      isTraeSuitePlatform(selectedPlatform)
        ? traeAccounts.filter((account) => getTraeAccountPlatformId(account) === selectedPlatform)
        : traeAccounts
    ),
    [selectedPlatform, traeAccounts],
  );
  const traeCurrent = useMemo(
    () => {
      if (!isTraeSuitePlatform(selectedPlatform)) {
        return resolveCurrentAccountById(traeAccounts, traeCurrentId);
      }
      const variantCurrentId = traeCurrentAccountIds[selectedPlatform] !== undefined
        ? traeCurrentAccountIds[selectedPlatform] ?? null
        : (selectedPlatform === 'trae' ? traeCurrentId : null);
      return resolveCurrentAccountById(traeVariantAccounts, variantCurrentId);
    },
    [selectedPlatform, traeAccounts, traeCurrentAccountIds, traeCurrentId, traeVariantAccounts],
  );
  const workbuddyCurrent = useMemo(
    () => resolveCurrentAccountById(workbuddyAccounts, workbuddyCurrentId),
    [workbuddyAccounts, workbuddyCurrentId],
  );
  const minimaxCodeCurrent = useMemo(
    () => resolveCurrentAccountById(minimaxCodeAccounts, minimaxCodeCurrentId),
    [minimaxCodeAccounts, minimaxCodeCurrentId],
  );
  const zedCurrent = useMemo(
    () => resolveCurrentAccountById(zedAccounts, zedCurrentId),
    [zedAccounts, zedCurrentId],
  );

  const selectedState = useMemo(() => {
    switch (selectedPlatform) {
      case 'antigravity':
      case 'antigravity_ide':
        return {
          accounts: agAccounts,
          actualCurrentAccount: agCurrentAccountsByTarget[selectedPlatform] ?? null,
        };
      case 'codex':
        return {
          accounts: codexAccounts,
          actualCurrentAccount: codexCurrent,
        };
      case 'codex_api_service':
        return {
          accounts: [],
          actualCurrentAccount: null,
        };
      case 'gemini_desktop':
        return {
          accounts: geminiAccounts,
          actualCurrentAccount: resolveCurrentAccountById(geminiAccounts, geminiCurrentId),
        };
      case 'claude_manager':
        return {
          accounts: claudeAccounts,
          actualCurrentAccount: resolveCurrentAccountById(claudeAccounts, claudeCurrentId),
        };
      case 'github-copilot':
        return {
          accounts: githubCopilotAccounts,
          actualCurrentAccount: githubCopilotCurrent,
        };
      case 'windsurf':
        return {
          accounts: windsurfAccounts,
          actualCurrentAccount: windsurfCurrent,
        };
      case 'kiro':
        return {
          accounts: kiroAccounts,
          actualCurrentAccount: kiroCurrent,
        };
      case 'cursor':
        return {
          accounts: cursorAccounts,
          actualCurrentAccount: cursorCurrent,
        };
      case 'grok':
        return {
          accounts: grokAccounts,
          actualCurrentAccount: grokCurrent,
        };
      case 'codebuddy':
        return {
          accounts: codebuddyAccounts,
          actualCurrentAccount: codebuddyCurrent,
        };
      case 'codebuddy_cn':
        return {
          accounts: codebuddyCnAccounts,
          actualCurrentAccount: codebuddyCnCurrent,
        };
      case 'qoder':
        return {
          accounts: qoderAccounts,
          actualCurrentAccount: qoderCurrent,
        };
      case 'qoder_cn':
        return {
          accounts: qoderCnAccounts,
          actualCurrentAccount: qoderCnCurrent,
        };
      case 'trae':
      case 'trae_solo':
      case 'trae_cn':
      case 'trae_solo_cn':
        return {
          accounts: traeVariantAccounts,
          actualCurrentAccount: traeCurrent,
        };
      case 'workbuddy_ai':
        return {
          accounts: workbuddyAiAccounts,
          actualCurrentAccount: workbuddyAiAccounts.find((account) => account.id === workbuddyAiCurrentId) ?? null,
        };
      case 'workbuddy':
        return {
          accounts: workbuddyAccounts,
          actualCurrentAccount: workbuddyCurrent,
        };
      case 'minimaxcode':
        return {
          accounts: minimaxCodeAccounts,
          actualCurrentAccount: minimaxCodeCurrent,
        };
      case 'zed':
        return {
          accounts: zedAccounts,
          actualCurrentAccount: zedCurrent,
        };
      case 'zcode':
        return {
          accounts: zcodeAccounts,
          actualCurrentAccount: zcodeCurrent,
        };
      case 't3code':
        return {
          accounts: t3codeAccounts,
          actualCurrentAccount: t3codeCurrent,
        };
      default:
        return {
          accounts: [],
          actualCurrentAccount: null,
        };
    }
  }, [
    agAccounts,
    agCurrentAccountsByTarget,
    geminiAccounts,
    geminiCurrentId,
    claudeAccounts,
    claudeCurrentId,
    codebuddyAccounts,
    codebuddyCnAccounts,
    codebuddyCnCurrent,
    codebuddyCurrent,
    codexAccounts,
    codexCurrent,
    cursorAccounts,
    cursorCurrent,

    grokAccounts,
    grokCurrent,
    githubCopilotAccounts,
    githubCopilotCurrent,
    kiroAccounts,
    kiroCurrent,
    qoderAccounts,
    qoderCnAccounts,
    qoderCnCurrent,
    qoderCurrent,
    selectedPlatform,
    traeVariantAccounts,
    traeCurrent,
    windsurfAccounts,
    windsurfCurrent,
    workbuddyAiAccounts,
    workbuddyAiCurrentId,
    workbuddyAccounts,
    workbuddyCurrent,
    minimaxCodeAccounts,
    minimaxCodeCurrent,
    zedAccounts,
    zedCurrent,
    zcodeAccounts,
    zcodeCurrent,
    t3codeAccounts,
    t3codeCurrent,
  ]);

  const accounts = selectedState.accounts as FloatingCardAccount[];
  const actualCurrentAccount = selectedState.actualCurrentAccount as FloatingCardAccount | null;
  const currentAccount = useMemo(() => {
    if (!instanceContext || instanceContext.platformId !== selectedPlatform) {
      return actualCurrentAccount;
    }
    return (
      accounts.find((account) => account.id === instanceContext.boundAccountId) ?? null
    );
  }, [accounts, actualCurrentAccount, instanceContext, selectedPlatform]);
  const recommendedAccount = useMemo(() => {
    const effectiveCurrentId = currentAccount?.id;
    switch (selectedPlatform) {
      case 'antigravity':
      case 'antigravity_ide':
        return getRecommendedAntigravityAccount(agAccounts, effectiveCurrentId);
      case 'codex':
        return getRecommendedCodexAccount(codexAccounts, effectiveCurrentId);
      case 'codex_api_service':
        return null;
      case 'claude_manager':
        return getRecommendedClaudeAccount(claudeAccounts, effectiveCurrentId);
      case 'github-copilot':
        return getRecommendedGitHubCopilotAccount(githubCopilotAccounts, effectiveCurrentId);
      case 'windsurf':
        return getRecommendedWindsurfAccount(windsurfAccounts, effectiveCurrentId);
      case 'kiro':
        return getRecommendedKiroAccount(kiroAccounts, effectiveCurrentId);
      case 'cursor':
        return getRecommendedCursorAccount(cursorAccounts, effectiveCurrentId);
      case 'grok':
        return getRecommendedGrokAccount(grokAccounts, effectiveCurrentId);
      case 'codebuddy':
        return getRecommendedCodebuddyAccount(codebuddyAccounts, effectiveCurrentId);
      case 'codebuddy_cn':
        return getRecommendedCodebuddyCnAccount(codebuddyCnAccounts, effectiveCurrentId);
      case 'qoder':
        return getRecommendedQoderAccount(qoderAccounts, effectiveCurrentId);
      case 'qoder_cn':
        return getRecommendedQoderAccount(qoderCnAccounts, effectiveCurrentId);
      case 'zcode':
        return getRecommendedZcodeAccount(zcodeAccounts, effectiveCurrentId);
      case 't3code':
        return getRecommendedT3codeAccount(t3codeAccounts, effectiveCurrentId);
      case 'trae':
      case 'trae_solo':
      case 'trae_cn':
      case 'trae_solo_cn':
        return getRecommendedTraeAccount(traeVariantAccounts, effectiveCurrentId);
      case 'workbuddy_ai':
        return getRecommendedWorkbuddyAccount(workbuddyAiAccounts, effectiveCurrentId);
      case 'workbuddy':
        return getRecommendedWorkbuddyAccount(workbuddyAccounts, effectiveCurrentId);
      case 'minimaxcode':
        return getRecommendedMiniMaxCodeAccount(minimaxCodeAccounts, effectiveCurrentId);
      case 'zed':
        return getRecommendedZedAccount(zedAccounts, effectiveCurrentId);
      default:
        return null;
    }
  }, [
    agAccounts,
    claudeAccounts,
    codebuddyAccounts,
    codebuddyCnAccounts,
    codexAccounts,
    currentAccount?.id,
    cursorAccounts,

    grokAccounts,
    githubCopilotAccounts,
    kiroAccounts,
    minimaxCodeAccounts,
    qoderAccounts,
    qoderCnAccounts,
    selectedPlatform,
    traeVariantAccounts,
    windsurfAccounts,
    workbuddyAiAccounts,
    workbuddyAccounts,
    zedAccounts,
    zcodeAccounts,
    t3codeAccounts,
  ]) as FloatingCardAccount | null;
  const viewedAccountId = viewedAccountIds[selectedPlatform] ?? null;
  const viewedAccount = useMemo(() => {
    if (accounts.length === 0) return null;
    if (viewedAccountId) {
      const target = accounts.find((account) => account.id === viewedAccountId);
      if (target) return target;
    }
    return currentAccount ?? accounts[0] ?? null;
  }, [accounts, currentAccount, instanceContext, viewedAccountId]);

  useEffect(() => {
    if (accounts.length === 0) {
      setViewedAccountIds((prev) => ({ ...prev, [selectedPlatform]: null }));
      return;
    }

    setViewedAccountIds((prev) => {
      const existingId = prev[selectedPlatform];
      if (existingId && accounts.some((account) => account.id === existingId)) {
        return prev;
      }
      const fallbackId = currentAccount?.id ?? accounts[0]?.id ?? null;
      if (existingId === fallbackId) {
        return prev;
      }
      return {
        ...prev,
        [selectedPlatform]: fallbackId,
      };
    });
  }, [accounts, currentAccount?.id, selectedPlatform]);

  const accountIndex = useMemo(() => {
    if (!viewedAccount) return -1;
    return accounts.findIndex((account) => account.id === viewedAccount.id);
  }, [accounts, viewedAccount]);

  const viewedGeminiAccount = selectedPlatform === 'gemini_desktop'
    ? geminiAccounts.find(({ id }) => id === viewedAccount?.id)
    : undefined;
  const countdownTargets = !viewedAccount
    ? []
    : selectedPlatform === 'antigravity' || selectedPlatform === 'antigravity_ide'
      ? collectAntigravityResetTargetMs([viewedAccount as typeof agAccounts[number]])
      : selectedPlatform === 'codex'
        ? collectCodexResetTargetMs([viewedAccount as typeof codexAccounts[number]])
        : [];
  const countdownNowMs = useStaticCountdownNow(countdownTargets);
  const presentation = useMemo<UnifiedAccountPresentation | null>(() => {
    // The shared Codex presenter reads the current setting on projection.
    void badgeStyle;
    if (!viewedAccount) return null;
    switch (selectedPlatform) {
      case 'antigravity':
      case 'antigravity_ide':
        return buildAntigravityAccountPresentation(viewedAccount as typeof agAccounts[number], displayGroups, t, countdownNowMs);
      case 'codex':
        return buildCodexAccountPresentation(viewedAccount as typeof codexAccounts[number], t, countdownNowMs);
      case 'codex_api_service':
        return null;
      case 'gemini_desktop':
        return viewedGeminiAccount
          ? presentGeminiAccount(viewedGeminiAccount, t, locale, geminiUsage[viewedGeminiAccount.id])
          : null;
      case 'claude_manager':
        return buildClaudeAccountPresentation(viewedAccount as typeof claudeAccounts[number], t);
      case 'github-copilot':
        return buildGitHubCopilotAccountPresentation(viewedAccount as typeof githubCopilotAccounts[number], t);
      case 'windsurf':
        return buildWindsurfAccountPresentation(viewedAccount as typeof windsurfAccounts[number], t);
      case 'kiro':
        return buildKiroAccountPresentation(viewedAccount as typeof kiroAccounts[number], t);
      case 'cursor':
        return buildCursorAccountPresentation(viewedAccount as typeof cursorAccounts[number], t);
      case 'grok':
        return buildGrokAccountPresentation(viewedAccount as typeof grokAccounts[number], t);
      case 'codebuddy':
        return buildCodebuddyAccountPresentation(viewedAccount as typeof codebuddyAccounts[number], t);
      case 'codebuddy_cn':
        return buildCodebuddyAccountPresentation(viewedAccount as typeof codebuddyCnAccounts[number], t, true);
      case 'qoder':
        return buildQoderAccountPresentation(viewedAccount as typeof qoderAccounts[number], t);
      case 'qoder_cn':
        return buildQoderAccountPresentation(viewedAccount as typeof qoderCnAccounts[number], t);
      case 'trae':
      case 'trae_solo':
      case 'trae_cn':
      case 'trae_solo_cn':
        return buildTraeAccountPresentation(viewedAccount as typeof traeAccounts[number], t);
      case 'workbuddy_ai':
      case 'workbuddy':
        return buildWorkbuddyAccountPresentation(viewedAccount as typeof workbuddyAccounts[number], t, true, selectedPlatform === 'workbuddy_ai');
      case 'minimaxcode':
        return buildMiniMaxCodeAccountPresentation(viewedAccount as typeof minimaxCodeAccounts[number], t);
      case 'zed':
        return buildZedAccountPresentation(viewedAccount as typeof zedAccounts[number], t);
      case 'zcode':
        return buildZcodeAccountPresentation(viewedAccount as typeof zcodeAccounts[number], t);
      case 't3code':
        return buildT3codeAccountPresentation(viewedAccount as typeof t3codeAccounts[number], t);
      default:
        return null;
    }
  }, [
    agAccounts,
    claudeAccounts,
    codebuddyAccounts,
    codebuddyCnAccounts,
    codexAccounts,
    cursorAccounts,
    displayGroups,
    viewedGeminiAccount,
    geminiUsage,
    locale,
    grokAccounts,
    githubCopilotAccounts,
    kiroAccounts,
    minimaxCodeAccounts,
    qoderAccounts,
    qoderCnAccounts,
    selectedPlatform,
    t,
    traeAccounts,
    viewedAccount,
    windsurfAccounts,
    workbuddyAiAccounts,
    workbuddyAiCurrentId,
    workbuddyAccounts,
    zedAccounts,
    zcodeAccounts,
    t3codeAccounts,
    agQuotaResetTick,
    badgeStyle,
    countdownNowMs,
  ]);

  const codexSwitchUnavailable = selectedPlatform === 'codex' && viewedAccount != null
    && !canSwitchCodexFromCard(viewedAccount as typeof codexAccounts[number]);
  const geminiSwitchUnavailable = viewedGeminiAccount && (
    viewedGeminiAccount.pending_oauth || (!viewedGeminiAccount.has_local_snapshot && !viewedGeminiAccount.has_refresh_token)
  );
  const isCurrentViewed = Boolean(viewedAccount?.id && viewedAccount.id === currentAccount?.id);
  // Antigravity's independent windows (including weekly/Carbon) must not be
  // truncated. WorkBuddy and CodeBuddy CN use the account page's grouped totals.
  const hideRelayBalance = relayBalanceDisabled && selectedPlatform === 'codex' && viewedAccount != null
    && isCodexNewApiAccount(viewedAccount as typeof codexAccounts[number]);
  const quotaItems = hideRelayBalance ? [] : presentation?.quotaItems ?? [];
  const quotaLabel = (item: typeof quotaItems[number]) =>
    item.localizedLabel ?? item.label;
  const visibleQuotaItems =
    selectedPlatform === 'antigravity' || selectedPlatform === 'antigravity_ide' || selectedPlatform === 'gemini_desktop'
      || selectedPlatform === 'workbuddy' || selectedPlatform === 'codebuddy_cn' || selectedPlatform === 'cursor'
      ? quotaItems
      : quotaItems.slice(0, 2);
  const accountStateLabel = viewedAccount
    ? isCurrentViewed
      ? t('floatingCard.currentAccount', '当前账号')
      : t('floatingCard.accountPreview', '账号预览')
    : null;
  const floatingCardTitle = instanceContext?.instanceName || t('instances.defaultName', '默认实例');
  const platformLabel = getPlatformLabel(selectedPlatform, t);
  const platformLocked = Boolean(instanceContext);

  const selectAccount = useCallback((platformId: PlatformId, accountId: string | null) => {
    setViewedAccountIds((prev) => ({ ...prev, [platformId]: accountId }));
    setErrorText(null);
  }, []);

  const handleMoveAccount = useCallback((direction: -1 | 1) => {
    if (accountIndex < 0 || accounts.length <= 1) return;
    const nextIndex = (accountIndex + direction + accounts.length) % accounts.length;
    selectAccount(selectedPlatform, accounts[nextIndex].id);
  }, [accountIndex, accounts, selectAccount, selectedPlatform]);

  const refreshDisplayedAccount = useCallback(
    async (options?: { silent?: boolean }) => {
      if (!viewedAccount || refreshingAccountId || switchingAccountId || hideRelayBalance) return;

      const silent = options?.silent === true;
      if (!silent) {
        setRefreshingAccountId(viewedAccount.id);
        setErrorText(null);
      }

      try {
        switch (selectedPlatform) {
          case 'gemini_desktop':
            try {
              await refreshGeminiDesktopAccount(viewedAccount.id);
            } finally {
              await useGeminiAccountStore.getState().accountsChanged('refresh');
            }
            break;
          case 'antigravity':
          case 'antigravity_ide':
            await useAccountStore.getState().refreshQuota(viewedAccount.id, selectedPlatform);
            break;
          case 'codex':
            await useCodexAccountStore.getState().refreshQuota(viewedAccount.id);
            break;
          case 'claude_manager':
            await useClaudeAccountStore.getState().refreshToken(viewedAccount.id);
            break;
          case 'github-copilot':
            await useGitHubCopilotAccountStore.getState().refreshToken(viewedAccount.id);
            break;
          case 'windsurf':
            await useWindsurfAccountStore.getState().refreshToken(viewedAccount.id);
            break;
          case 'kiro':
            await useKiroAccountStore.getState().refreshToken(viewedAccount.id);
            break;
          case 'cursor':
            await useCursorAccountStore.getState().refreshToken(viewedAccount.id);
            break;
          case 'grok':
            await useGrokAccountStore.getState().refreshToken(viewedAccount.id);
            break;
          case 'codebuddy':
            await useCodebuddyAccountStore.getState().refreshToken(viewedAccount.id);
            break;
          case 'codebuddy_cn':
            await useCodebuddyCnAccountStore.getState().refreshToken(viewedAccount.id);
            break;
          case 'qoder':
            await useQoderAccountStore.getState().refreshToken(viewedAccount.id);
            break;
          case 'qoder_cn':
            await useQoderCnAccountStore.getState().refreshToken(viewedAccount.id);
            break;
          case 'zcode':
            await useZcodeAccountStore.getState().refreshToken(viewedAccount.id);
            break;
          case 't3code':
            await useT3codeAccountStore.getState().refreshToken(viewedAccount.id);
            break;
          case 'trae':
          case 'trae_solo':
          case 'trae_cn':
          case 'trae_solo_cn':
            await useTraeAccountStore.getState().refreshToken(viewedAccount.id);
            break;
          case 'workbuddy_ai':
            await useWorkbuddyAiAccountStore.getState().refreshToken(viewedAccount.id);
            break;
          case 'workbuddy':
            await useWorkbuddyAccountStore.getState().refreshToken(viewedAccount.id);
            break;
          case 'minimaxcode':
            await useMinimaxCodeAccountStore.getState().refreshToken(viewedAccount.id);
            break;
          case 'zed':
            await useZedAccountStore.getState().refreshToken(viewedAccount.id);
            break;
        }
      } catch (error) {
        if (!silent) {
          setErrorText(
            t('floatingCard.errors.refreshFailed', {
              error: String(error),
              defaultValue: '刷新失败：{{error}}',
            }),
          );
        }
      } finally {
        if (!silent) {
          setRefreshingAccountId(null);
        }
      }
    },
    [hideRelayBalance, refreshingAccountId, selectedPlatform, switchingAccountId, t, viewedAccount],
  );

  const handleRefresh = useCallback(async () => {
    await refreshDisplayedAccount();
  }, [refreshDisplayedAccount]);

  useEffect(() => {
    if (!viewedAccount) {
      return;
    }

    const timerId = window.setInterval(() => {
      void refreshDisplayedAccount({ silent: true });
    }, 60_000);

    return () => {
      window.clearInterval(timerId);
    };
  }, [refreshDisplayedAccount, viewedAccount]);

  const handleSwitch = useCallback(async () => {
    if (!viewedAccount || switchingAccountId || isCurrentViewed) return;
    setSwitchingAccountId(viewedAccount.id);
    setErrorText(null);
    try {
      if (instanceContext) {
        const instanceStore = resolveInstanceStoreApi(selectedPlatform);
        if (!instanceStore) {
          throw new Error(t('common.shared.instances.unsupported.title', '暂不支持当前系统'));
        }
        const instances = await instanceStore.refreshInstances({ throwOnError: true });
        const targetInstance = findInstanceById(instances, instanceContext.instanceId);
        const wasRunning = targetInstance?.running === true;
        if (
          selectedPlatform === 'grok' &&
          instanceContext.instanceId !== DEFAULT_INSTANCE_ID &&
          wasRunning
        ) {
          throw new Error(
            t(
              'floatingCard.errors.stopInstanceBeforeSwitch',
              '请先停止实例再切换账号',
            ),
          );
        }
        if (selectedPlatform === 'codex') {
          const account = viewedAccount as typeof codexAccounts[number];
          const bindAccountId = resolveCodexProviderBindAccountId(account);
          if (wasRunning) {
            await codexInstanceService.startInstance(instanceContext.instanceId, {
              pendingSwitch: { bindAccountId },
            });
          } else {
            await codexInstanceService.switchInstanceAccount(instanceContext.instanceId, bindAccountId);
          }
          void instanceStore.refreshInstances();
        } else {
          await instanceStore.updateInstance({
            instanceId: instanceContext.instanceId,
            bindAccountId: viewedAccount.id,
            followLocalAccount: instanceContext.instanceId === DEFAULT_INSTANCE_ID ? false : undefined,
          });
          if (wasRunning) await instanceStore.startInstance(instanceContext.instanceId);
        }
        const nextContext = {
          ...instanceContext,
          boundAccountId: viewedAccount.id,
        };
        setInstanceContext(nextContext);
        await showInstanceFloatingCardWindow(nextContext);
      } else {
        switch (selectedPlatform) {
          case 'gemini_desktop': {
            const result = await useGeminiAccountStore.getState().switchAccount(viewedAccount.id);
            if (!result.switched) throw new Error(t('geminiDesktop.switchFailed'));
            if (result.launch_error) setErrorText(t('geminiDesktop.switchLaunchFailed'));
            break;
          }
          case 'antigravity':
          case 'antigravity_ide':
            await useAccountStore.getState().switchAccount(viewedAccount.id, selectedPlatform);
            await useAccountStore.getState().fetchCurrentAccount(selectedPlatform);
            break;
          case 'codex':
            await useCodexAccountStore.getState().switchAccount(viewedAccount.id);
            await useCodexAccountStore.getState().fetchCurrentAccount();
            break;
          case 'claude_manager':
            await useClaudeAccountStore.getState().switchAccount(viewedAccount.id);
            await useClaudeAccountStore.getState().fetchCurrentAccountId();
            break;
          case 'github-copilot':
            await useGitHubCopilotAccountStore.getState().switchAccount(viewedAccount.id);
            break;
          case 'windsurf':
            await useWindsurfAccountStore.getState().switchAccount(viewedAccount.id);
            break;
          case 'kiro':
            await useKiroAccountStore.getState().switchAccount(viewedAccount.id);
            break;
          case 'cursor':
            await useCursorAccountStore.getState().switchAccount(viewedAccount.id);
            break;
          case 'grok':
            await useGrokAccountStore.getState().switchAccount(viewedAccount.id);
            break;
          case 'codebuddy':
            await useCodebuddyAccountStore.getState().switchAccount(viewedAccount.id);
            break;
          case 'codebuddy_cn':
            await useCodebuddyCnAccountStore.getState().switchAccount(viewedAccount.id);
            break;
          case 'qoder':
            await useQoderAccountStore.getState().switchAccount(viewedAccount.id);
            break;
          case 'qoder_cn':
            await useQoderCnAccountStore.getState().switchAccount(viewedAccount.id);
            break;
          case 'zcode':
            await useZcodeAccountStore.getState().switchAccount(viewedAccount.id);
            break;
          case 't3code':
            await useT3codeAccountStore.getState().switchAccount(viewedAccount.id);
            break;
          case 'trae':
          case 'trae_solo':
          case 'trae_cn':
          case 'trae_solo_cn':
            if (isTraeSuitePlatform(selectedPlatform)) {
              await traeService.injectTraeAccount(viewedAccount.id, selectedPlatform);
              await useTraeAccountStore.getState().fetchAccounts();
              const variantCurrentId = await traeService
                .getTraeCurrentAccountId(selectedPlatform)
                .catch(() => null);
              setTraeCurrentAccountIds((prev) => ({
                ...prev,
                [selectedPlatform]: variantCurrentId,
              }));
            }
            break;
          case 'workbuddy_ai':
            await useWorkbuddyAiAccountStore.getState().switchAccount(viewedAccount.id);
            break;
          case 'workbuddy':
            await useWorkbuddyAccountStore.getState().switchAccount(viewedAccount.id);
            break;
          case 'minimaxcode':
            await useMinimaxCodeAccountStore.getState().switchAccount(viewedAccount.id);
            break;
          case 'zed':
            await useZedAccountStore.getState().switchAccount(viewedAccount.id);
            break;
        }
      }
      selectAccount(selectedPlatform, viewedAccount.id);
    } catch (error) {
      const rawError = String(error).replace(/^Error:\s*/, '').trim();
      if (selectedPlatform === 'codex' && isCodexLaunchCancelled(error)) return;
      const antigravityTarget = getMissingAntigravityPathTarget(error);
      const missingApp = antigravityTarget ? 'antigravity' : readMissingLaunchPathApp(error);
      if (missingApp) {
        const runtimeTarget = selectedPlatform === 'antigravity' || selectedPlatform === 'antigravity_ide'
          ? selectedPlatform : undefined;
        const retry = rawError.startsWith('APP_PATH_MISSING_AFTER_SWITCH:')
          ? { kind: 'launchOnly', runtimeTarget: antigravityTarget, instanceId: instanceContext?.instanceId }
          : instanceContext
            ? { kind: 'instance', instanceId: instanceContext.instanceId, runtimeTarget }
            : { kind: 'switchAccount', accountId: viewedAccount.id, runtimeTarget };
        await showMainWindowAndNavigate(PLATFORM_PAGE_MAP[selectedPlatform]);
        await emit('app:path_missing', { app: missingApp, pathRuntimeTarget: antigravityTarget, retry });
        return;
      }
      const displayError =
        rawError === 'CODEX_STALE_ACCOUNT'
          ? t('codex.authError.staleAccount', {
              defaultValue:
                '该账号已不在本地账号库中，账号列表已刷新。请重新导入或重新登录该 Codex 账号。',
            })
          : selectedPlatform === 'antigravity' || selectedPlatform === 'antigravity_ide'
            ? formatAntigravitySwitchError(t, rawError)
            : selectedPlatform === 'qoder' || selectedPlatform === 'qoder_cn'
              ? formatQoderError(rawError, selectedPlatform === 'qoder_cn' ? 'cn' : 'global')
              : rawError;
      setErrorText(
        t('floatingCard.errors.switchFailed', {
          error: displayError,
          defaultValue: '切换失败：{{error}}',
        }),
      );
    } finally {
      setSwitchingAccountId(null);
    }
  }, [
    isCurrentViewed,
    instanceContext,
    selectAccount,
    selectedPlatform,
    switchingAccountId,
    t,
    viewedAccount,
  ]);

  const handleOpenDetails = useCallback(async () => {
    await showMainWindowAndNavigate(PLATFORM_PAGE_MAP[selectedPlatform]);
  }, [selectedPlatform]);

  const handleTogglePin = useCallback(async () => {
    const nextValue = !alwaysOnTop;
    setAlwaysOnTop(nextValue);
    try {
      if (isPrimaryFloatingCardWindow) {
        await setFloatingCardAlwaysOnTop(nextValue);
      } else {
        await setCurrentFloatingCardWindowAlwaysOnTop(nextValue);
      }
    } catch (error) {
      setAlwaysOnTop(!nextValue);
      setErrorText(
        t('floatingCard.errors.pinFailed', {
          error: String(error),
          defaultValue: '置顶设置失败：{{error}}',
        }),
      );
    }
  }, [alwaysOnTop, isPrimaryFloatingCardWindow, t]);

  const handleWindowDragStart = useCallback((event: ReactMouseEvent<HTMLElement>) => {
    if (event.button !== 0) return;
    const target = event.target instanceof Element ? event.target : null;
    if (target?.closest(FLOATING_CARD_NO_DRAG_SELECTOR)) {
      return;
    }
    event.preventDefault();
    void windowInstance.startDragging().catch((error) => {
      console.error('Failed to start floating card dragging:', error);
    });
  }, []);

  useEffect(() => {
    const shell = shellRef.current;
    if (!shell || appearance.busy) return;

    let frameId: number | null = null;
    const scheduleResize = () => {
      if (frameId !== null) window.cancelAnimationFrame(frameId);
      frameId = window.requestAnimationFrame(() => {
        frameId = null;
        const targetHeight = floatingCardResizeHeight(
          appearance.minimal, measureFloatingCardContentHeight(shell), closeCard.open, window,
        );
        if (targetHeight === null) return;

        void resizeCurrentFloatingCardWindow(targetHeight)
          .catch((error) => console.error('Failed to resize floating card window:', error));
      });
    };
    // Observe natural sizes, including changes after render (fonts, quota and status rows).
    // The shell and scroll viewport themselves stay at the previous native window size.
    const observer = new ResizeObserver(scheduleResize);
    shell.querySelectorAll('.floating-card-header, .floating-card-scroll > *, .floating-card-footer')
      .forEach((part) => observer.observe(part, { box: 'border-box' }));
    scheduleResize();
    window.addEventListener('resize', scheduleResize);

    return () => {
      observer.disconnect();
      window.removeEventListener('resize', scheduleResize);
      if (frameId !== null) window.cancelAnimationFrame(frameId);
    };
  }, [appearance.busy, appearance.minimal, closeCard.open]);

  return (
    <div className={`floating-card-window${appearance.minimal ? ' floating-card-window--minimal' : ''}`}
      style={{ '--floating-card-background-opacity': appearance.backgroundOpacity } as CSSProperties}>
      <div className="floating-card-shell" ref={shellRef} onMouseDown={handleWindowDragStart}>
        <div className="floating-card-header">
          <div className="floating-card-header-main" title={floatingCardTitle}>
            <span className="floating-card-platform-icon">{renderPlatformIcon(selectedPlatform, 18)}</span>
            <div className="floating-card-header-title">{floatingCardTitle}</div>
          </div>

          <div className="floating-card-header-actions">
            <button type="button" className="floating-card-icon-button" disabled={appearance.busy}
              onClick={() => void appearance.update({ minimal: !appearance.minimal })}
              title={t(`settings.general.${appearance.minimal ? 'floatingCardFull' : 'floatingCardMinimal'}`)}
              aria-label={t(`settings.general.${appearance.minimal ? 'floatingCardFull' : 'floatingCardMinimal'}`)}>
              {appearance.minimal ? <Maximize2 size={15} /> : <Minimize2 size={15} />}
            </button>
            <button type="button" className="floating-card-icon-button" disabled={appearance.busy}
              onClick={() => void appearance.update({ backgroundOpacity: nextFloatingCardOpacity(appearance.backgroundOpacity) })}
              title={t('settings.general.floatingCardOpacityValue', { value: Math.round(appearance.backgroundOpacity * 100) })}
              aria-label={t('settings.general.floatingCardOpacityValue', { value: Math.round(appearance.backgroundOpacity * 100) })}>
              <Blend size={15} />
            </button>
            <button
              className="floating-card-icon-button"
              type="button"
              onClick={() => void handleTogglePin()}
              title={alwaysOnTop ? t('floatingCard.actions.unpin', '取消置顶') : t('floatingCard.actions.pin', '置顶')}
              aria-label={alwaysOnTop ? t('floatingCard.actions.unpin', '取消置顶') : t('floatingCard.actions.pin', '置顶')}
            >
              {alwaysOnTop ? <PinOff size={15} /> : <Pin size={15} />}
            </button>
            <button
              className="floating-card-icon-button"
              type="button"
              onClick={() => void closeCard.request()}
              title={t('floatingCard.actions.close', '关闭')}
              aria-label={t('floatingCard.actions.close', '关闭')}
            >
              <X size={15} />
            </button>
          </div>
        </div>

        <div className="floating-card-scroll">
        {appearance.minimal && <div className="floating-card-minimal-body">
          <div className="floating-card-minimal-quotas" title={presentation ? maskAccountText(presentation.displayName) : platformLabel}>
            {viewedAccount && visibleQuotaItems.length > 0 ? visibleQuotaItems.map((item) => (
              <div className="floating-card-quota-top" key={item.key}>
                <span className={`floating-card-quota-label${selectedPlatform === 'gemini_desktop' ? ' gemini-desktop-ellipsis' : ''}`} title={quotaLabel(item)}>{quotaLabel(item)}</span>
                <span title={item.valueText} className={`floating-card-quota-value floating-card-quota-value--${item.quotaClass || 'high'}`}>{item.valueText || '--'}</span>
              </div>
            )) : <div className="floating-card-empty-text">{t(platformLoading ? 'common.loading' : !viewedAccount ? 'floatingCard.empty.title' : 'common.shared.quota.noData')}</div>}
          </div>
          {(errorText || appearance.error) && <div className="floating-card-error" role="alert">{errorText || t(appearance.error, { defaultValue: appearance.error })}</div>}
        </div>}
        <div className="floating-card-body floating-card-full-body">
          <div className="floating-card-hud-strip">
            <div className="floating-card-platform-slot">
              {platformLocked ? (
                <div
                  className="floating-card-platform-lock"
                  title={platformLabel}
                  aria-label={t('floatingCard.lockedPlatform', '实例已锁定平台')}
                >
                  {platformLabel}
                </div>
              ) : (
                <SingleSelectDropdown
                  className="floating-card-platform-dropdown"
                  menuMaxHeight={200}
                  menuWidth={168}
                  value={selectedPlatform}
                  ariaLabel={t('floatingCard.selectPlatform', '切换平台')}
                  options={platformOrder.map((platformId) => ({
                    value: platformId,
                    label: getPlatformLabel(platformId, t),
                  }))}
                  onChange={(value) => {
                    const platformId = value as PlatformId;
                    setSelectedPlatform(platformId);
                    persistFloatingCardPlatform(platformId);
                  }}
                />
              )}
            </div>

            <div className="floating-card-pager">
              <button
                className="floating-card-nav-button"
                type="button"
                onClick={() => handleMoveAccount(-1)}
                disabled={accountIndex < 0 || accounts.length <= 1}
                aria-label={t('floatingCard.actions.previousAccount', '上一个账号')}
              >
                <ChevronLeft size={15} />
              </button>
              <span className="floating-card-pager-text">
                {accounts.length > 0
                  ? t('floatingCard.pager', {
                      current: Math.max(1, accountIndex + 1),
                      total: accounts.length,
                      defaultValue: '{{current}} / {{total}}',
                    })
                  : '-- / --'}
              </span>
              <button
                className="floating-card-nav-button"
                type="button"
                onClick={() => handleMoveAccount(1)}
                disabled={accountIndex < 0 || accounts.length <= 1}
                aria-label={t('floatingCard.actions.nextAccount', '下一个账号')}
              >
                <ChevronRight size={15} />
              </button>
            </div>

            {accountStateLabel ? (
              <div className="floating-card-state-strip">
                <span className="floating-card-state-pill" title={accountStateLabel}>{accountStateLabel}</span>
              </div>
            ) : null}
          </div>

          {viewedAccount && presentation ? (
            <div className="floating-card-account">
              <div className="floating-card-account-head">
                <div className="floating-card-account-title">
                  <div
                    className="floating-card-account-name"
                    title={maskAccountText(presentation.displayName)}
                  >
                    {maskAccountText(presentation.displayName)}
                  </div>
                  {presentation.cycleText ? (
                    <div className="floating-card-account-subline">
                      <span className="floating-card-section-label">
                        {t('floatingCard.cycle', '周期')}
                      </span>
                      <span className="floating-card-inline-value">{presentation.cycleText}</span>
                    </div>
                  ) : null}
                </div>
                <span title={presentation.planTitle ?? presentation.planLabel} className={platformPlanBadgeClasses(selectedPlatform, presentation.planClass)}>
                  {presentation.planLabel || '--'}
                </span>
              </div>

              <div className="floating-card-inline-meta">
                {presentation.sublineText ? (
                  <div className="floating-card-meta-pill">
                    <span className="floating-card-section-label">
                      {t('floatingCard.status', '状态')}
                    </span>
                    <span title={presentation.sublineText}
                      className={`floating-card-inline-value floating-card-inline-value--${presentation.sublineClass || 'neutral'}`}
                    >
                      {presentation.sublineText}
                    </span>
                  </div>
                ) : null}
              </div>

              <div className="floating-card-quota-panel">
                {visibleQuotaItems.length > 0 ? (
                  visibleQuotaItems.map((item) => {
                    const progressPercent = Math.max(
                      0,
                      Math.min(100, item.progressPercent ?? item.percentage ?? 0),
                    );
                    return (
                      <div key={item.key} className="floating-card-quota-row">
                        <div className="floating-card-quota-top">
                          <span className={`floating-card-quota-label${selectedPlatform === 'gemini_desktop' ? ' gemini-desktop-ellipsis' : ''}`} title={quotaLabel(item)}>{quotaLabel(item)}</span>
                          <span title={item.valueText} className={`floating-card-quota-value floating-card-quota-value--${item.quotaClass || 'high'}`}>
                            {item.valueText || '--'}
                          </span>
                        </div>
                        {item.showProgress !== false ? (
                          <div className="floating-card-progress-track">
                            <div
                              className={`floating-card-progress-bar floating-card-progress-bar--${item.quotaClass || 'high'}`}
                              style={{ width: `${progressPercent}%` }}
                            />
                          </div>
                        ) : null}
                        {item.resetText ? (
                          <div className="floating-card-quota-reset">{item.resetText}</div>
                        ) : null}
                      </div>
                    );
                  })
                ) : (
                  <div className="floating-card-empty-text">
                    {t('common.shared.quota.noData', '暂无配额数据')}
                  </div>
                )}
              </div>
            </div>
          ) : (
            <div className="floating-card-empty-state">
              <div className="floating-card-section-label">
                {platformLoading ? t('common.loading', '加载中...') : t('floatingCard.empty.title', '暂无账号')}
              </div>
              <div className="floating-card-empty-text">
                {platformLoading
                  ? t('floatingCard.empty.loading', '正在读取当前平台账号信息')
                  : t('floatingCard.empty.desc', '当前平台还没有可展示的账号')}
              </div>
            </div>
          )}

          <ClientInitializationStatus platform={selectedPlatform === 'github-copilot' ? 'github_copilot' : selectedPlatform}
            targetId={instanceContext?.instanceId} />
          {errorText ? <div className="floating-card-error" role="alert">{errorText}</div> : null}
          {appearance.error ? <div className="floating-card-error" role="alert">{t(appearance.error, { defaultValue: appearance.error })}</div> : null}
        </div>
        </div>

        <div className="floating-card-footer">
          <div className="floating-card-primary-actions">
            {isCurrentViewed &&
            recommendedAccount &&
            recommendedAccount.id !== currentAccount?.id ? (
              <button
                className="floating-card-button floating-card-button--secondary"
                type="button"
                onClick={() => selectAccount(selectedPlatform, recommendedAccount.id)}
              >
                <Star size={14} />
                {t('floatingCard.actions.viewRecommended', '查看推荐账号')}
              </button>
            ) : null}
            {!isCurrentViewed && currentAccount ? (
              <button
                className="floating-card-button floating-card-button--secondary"
                type="button"
                onClick={() => selectAccount(selectedPlatform, currentAccount.id)}
              >
                <Undo2 size={14} />
                {t('floatingCard.actions.backToCurrent', '回到当前账号')}
              </button>
            ) : null}
            {!isCurrentViewed && viewedAccount && !codexSwitchUnavailable ? (
              <button
                className="floating-card-button floating-card-button--primary"
                type="button"
                onClick={() => void handleSwitch()}
                disabled={switchingAccountId === viewedAccount.id || geminiSwitchUnavailable}
              >
                {switchingAccountId === viewedAccount.id ? (
                  <RefreshCw size={14} className="floating-card-spin" />
                ) : null}
                {t('floatingCard.actions.switchToThisAccount', '切换到此账号')}
              </button>
            ) : null}
          </div>

          <div className="floating-card-secondary-actions">
            <button
              className="floating-card-button floating-card-button--ghost floating-card-button--icon"
              type="button"
              onClick={() => void handleRefresh()}
              disabled={hideRelayBalance || !viewedAccount || Boolean(refreshingAccountId) || viewedGeminiAccount?.has_refresh_token === false}
              title={t('common.refresh', '刷新')}
              aria-label={t('common.refresh', '刷新')}
            >
              <RefreshCw size={14} className={refreshingAccountId ? 'floating-card-spin' : undefined} />
            </button>
            <button
              className="floating-card-button floating-card-button--ghost floating-card-button--icon"
              type="button"
              onClick={() => void handleOpenDetails()}
              title={t('floatingCard.actions.openDetails', '打开详情页')}
              aria-label={t('floatingCard.actions.openDetails', '打开详情页')}
            >
              <ExternalLink size={14} />
            </button>
          </div>
        </div>

        {closeCard.open ? (
          <div className="floating-card-close-confirm-backdrop" data-floating-card-no-drag="true">
            <div
              className="floating-card-close-confirm"
              data-floating-card-no-drag="true"
              ref={closeDialog}
              role="dialog"
              aria-labelledby="floating-card-close-heading"
              aria-modal="true"
              tabIndex={-1}
            >
              <div className="floating-card-close-confirm-title" id="floating-card-close-heading">
                {t('floatingCard.closeConfirm.title')}
              </div>
              <div className="floating-card-close-confirm-body">
                <div className="floating-card-close-confirm-message">
                  {t('floatingCard.closeConfirm.message', { path: closeConfirmPath })}
                </div>
                {closeCard.showPreference && (
                  <label className="floating-card-close-confirm-checkbox" data-floating-card-no-drag="true">
                    <input
                      type="checkbox"
                      checked={closeCard.skip}
                      disabled={closeCard.busy}
                      onChange={(event) => closeCard.changeSkip(event.target.checked)}
                    />
                    <span>{t('floatingCard.closeConfirm.dontAskAgain')}</span>
                  </label>
                )}
                {closeCard.error && (
                  <div className="floating-card-error" role="alert" ref={closeAlert}>{closeCard.error}</div>
                )}
              </div>
              <div className="floating-card-close-confirm-actions">
                <button
                  className="floating-card-button floating-card-button--secondary"
                  type="button"
                  onClick={closeCard.dismiss}
                >
                  {t('common.cancel', '取消')}
                </button>
                <button
                  className="floating-card-button floating-card-button--primary"
                  type="button"
                  disabled={closeCard.busy}
                  aria-busy={closeCard.busy}
                  onClick={() => void closeCard.confirm()}
                >
                  {closeCard.busy && <RefreshCw size={12} className="floating-card-spin" />}
                  {t('floatingCard.actions.close')}
                </button>
              </div>
            </div>
          </div>
        ) : null}
      </div>
    </div>
  );
}
