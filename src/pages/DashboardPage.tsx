import { resetCreditCount } from '../utils/codexResetCreditExpiry';
import { brieflyShowQuotaMessage, classifyQuotaFailure, quotaRefreshFeedback } from '../utils/antigravityQuotaIssue';
import { AntigravityRecoveryCancelled, withQuotaRecovery } from '../services/antigravityRecovery';
import { refreshAccountBatch, refreshCodexCardAccounts } from '../utils/accountRefreshBatch';
import { AntigravityLaunchDialog } from '../components/AntigravityLaunchDialog';
import * as antigravityLaunchService from '../services/accountService';
import {
  getRecommendedClaudeAccount,
  canSwitchCodexFromCard,
  getRecommendedCodexAccount,
  getRecommendedCodebuddyAccount,
  getRecommendedCodebuddyCnAccount,
  getRecommendedQoderAccount,
  getRecommendedWorkbuddyAccount,
  getRecommendedZcodeAccount,
  getRecommendedT3codeAccount,
} from '../utils/floatingCardSelectors';
import { useWorkbuddyAiAccountStore } from '../stores/useWorkbuddyAiAccountStore';
import { resolveCodexAccountDisplayName } from "../utils/codexAccountDisplayName";
import { codexWakeupResultLabel, useCodexAccountWakeupResults } from '../hooks/useCodexAccountWakeupResults';
import React, { useCallback, useEffect, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useAccountStore } from '../stores/useAccountStore';
import { useCodexAccountStore } from '../stores/useCodexAccountStore';
import { useGitHubCopilotAccountStore } from '../stores/useGitHubCopilotAccountStore';
import { useWindsurfAccountStore } from '../stores/useWindsurfAccountStore';
import { useKiroAccountStore } from '../stores/useKiroAccountStore';
import { useCursorAccountStore } from '../stores/useCursorAccountStore';
import { useGrokAccountStore } from '../stores/useGrokAccountStore';
import { useClaudeAccountStore } from '../stores/useClaudeAccountStore';
import { useCodebuddyAccountStore } from '../stores/useCodebuddyAccountStore';
import { useCodebuddyCliLoginStore, type CodebuddyCliLogin } from '../stores/useCodebuddyCliLoginStore';
import { CodebuddyCliLauncher } from '../components/codebuddy/CodebuddyCliLauncher';
import { useCodebuddyCliAccounts } from '../hooks/useCodebuddyCliAccounts';
import { presentCodebuddyCli } from '../presentation/codebuddyCli';
import { useCodebuddyCnAccountStore } from '../stores/useCodebuddyCnAccountStore';
import { useQoderAccountStore } from '../stores/useQoderAccountStore';
import { useQoderCnAccountStore } from '../stores/useQoderCnAccountStore';
import { useZcodeAccountStore } from '../stores/useZcodeAccountStore';
import { useT3codeAccountStore } from '../stores/useT3codeAccountStore';
import { useTraeAccountStore } from '../stores/useTraeAccountStore';
import { useWorkbuddyAccountStore } from '../stores/useWorkbuddyAccountStore';
import { useMinimaxCodeAccountStore } from '../stores/useMinimaxCodeAccountStore';
import { useZedAccountStore } from '../stores/useZedAccountStore';
import { useSponsorStore } from '../stores/useSponsorStore';
import { useRemoteConfigStore } from '../stores/useRemoteConfigStore';
import {
  resolveEntryPlatformIds,
  usePlatformLayoutStore,
} from '../stores/usePlatformLayoutStore';
import { Page } from '../types/navigation';
import { CheckCircle2, Sparkles, RotateCw, ChevronDown, X } from 'lucide-react';
import { TagEditModal } from '../components/TagEditModal';
import { Account } from '../types/account';
import {
  resolveEffectiveAntigravityQuota,
  scheduleNextAntigravityQuotaReset,
} from '../utils/antigravityQuotaReset';
import { useStaticCountdownNow } from '../hooks/useStaticCountdownNow';
import {
  collectAntigravityResetTargetMs,
  collectCodexResetTargetMs,
} from '../utils/staticCountdownClock';
import {
  type CodebuddyAccount,
  getCodebuddyQuotaCategoryGroups,
  getCodebuddyAccountDisplayEmail,
} from '../types/codebuddy';
import { type QoderAccount, getQoderAccountDisplayEmail } from '../types/qoder';
import { type ZcodeAccount, getZcodeAccountDisplayEmail } from '../types/zcode';
import { T3codeDashboardCard } from '../components/t3code/T3codeDashboardCard';
import { OrcaDashboardCard } from '../components/orca/OrcaDashboardCard';
import { type TraeAccount, getTraeAccountPlatformId, getTraeAccountDisplayName } from '../types/trae';
import { type WorkbuddyAccount, getWorkbuddyAccountDisplayEmail } from '../types/workbuddy';
import {
  type CodexAccount,
  isCodexAgentIdentityAccount,
  isCodexApiKeyAccount,
  isCodexChatCompletionsApiKeyAccount,
  isCodexNewApiAccount,
  isCodexPendingOAuthAccount,
} from '../types/codex';
import { type MinimaxCodeAccount, getMinimaxCodeAccountDisplayEmail } from '../types/minimaxCode';
import { getMiniMaxCodeQuotaGroups } from '../utils/minimaxCode/parser';
import { GitHubCopilotAccount } from '../types/githubCopilot';
import {
  type WindsurfAccount,
  getWindsurfCreditsSummary,
  getWindsurfAccountDisplayEmail,
} from '../types/windsurf';
import {
  type KiroAccount,
  getKiroCreditsSummary,
  isKiroAccountBanned,
  getKiroAccountDisplayEmail,
} from '../types/kiro';
import {
  type CursorAccount,
  getCursorUsage,
  getCursorAccountDisplayEmail,
  isCursorAccountBanned,
} from '../types/cursor';
import { GeminiDashboardAccountContent, GeminiDashboardCard, recommendedGeminiAccount } from '../components/gemini/GeminiDashboardCard';
import { useGeminiAccountStore } from '../stores/useGeminiAccountStore';
import { type GrokAccount, getGrokUsage, getGrokAccountDisplayEmail } from '../types/grok';
import {
  type ClaudeAccount,
  isClaudeProviderApiKeyAccount,
  isClaudeSessionInvalid,
  getClaudeAccountDisplayEmail,
} from '../types/claude';
import { type ZedAccount, getZedAccountDisplayEmail } from '../types/zed';
import { useCodexRelayBalanceDisabled } from '../hooks/useCodexRelayBalanceDisabled';
import { isDeepSeekAccount } from '../utils/codexDeepSeekAccess';
import { listCodexModelProviders, type CodexModelProvider } from '../services/codexModelProviderService';
import { useDashboardAccountActions } from './useDashboardAccountActions';
import './DashboardPage.css';
import { RobotIcon } from '../components/icons/RobotIcon';
import { CodexIcon } from '../components/icons/CodexIcon';
import { requestCodexResetCreditDetails } from '../utils/codexResetCreditNavigation';
import { CodexResetCreditExpiry } from '../components/CodexResetCreditExpiry';
import { WindsurfIcon } from '../components/icons/WindsurfIcon';
import { KiroIcon } from '../components/icons/KiroIcon';
import { CursorIcon } from '../components/icons/CursorIcon';
import { ClaudeIcon } from '../components/icons/ClaudeIcon';
import { CodebuddyIcon } from '../components/icons/CodebuddyIcon';
import { ZcodeIcon } from '../components/icons/ZcodeIcon';
import { WorkbuddyIcon } from '../components/icons/WorkbuddyIcon';
import { MinimaxCodeIcon } from '../components/icons/MinimaxCodeIcon';
import { isAccountPlatform, isPlatformAvailable, PlatformId, PLATFORM_PAGE_MAP } from '../types/platform';
import { getPlatformLabel, renderPlatformIcon } from '../utils/platformMeta';
import { useAntigravityRuntimeTarget } from '../hooks/useAntigravityRuntimeTarget';
import { isPrivacyModeEnabledByDefault, maskSensitiveValue } from '../utils/privacy';
import { DisplayGroup, getDisplayGroups } from '../services/groupService';
import {
  antigravityAuthAction,
  buildAntigravityAccountPresentation,
  buildClaudeAccountPresentation,
  getClaudeQuotaErrorMessage,
  buildCodebuddyAccountPresentation,
  buildCodexAccountPresentation,
  buildCursorAccountPresentation,
  buildGrokAccountPresentation,
  buildGitHubCopilotAccountPresentation,
  buildKiroAccountPresentation,
  buildQoderAccountPresentation,
  buildZcodeAccountPresentation,
  buildT3codeAccountPresentation,
  buildTraeAccountPresentation,
  buildWorkbuddyAccountPresentation,
  buildMiniMaxCodeAccountPresentation,
  buildZedAccountPresentation,
  buildWindsurfAccountPresentation,
  UnifiedQuotaMetric,
} from '../presentation/platformAccountPresentation';
import {
  CODEX_API_KEY_USAGE_REFRESHED_EVENT,
  readCodexApiKeyUsageCache,
  refreshCodexApiKeyUsageForAccounts,
  type CodexApiKeyUsageState,
} from '../services/codexApiKeyUsageRefreshService';
import { shouldAutoBackfillDashboardCodexApiUsage } from '../utils/codexApiKeyAutoUsage';
import {
  isModelProviderUsageUnavailableError,
  isRelayBalanceDisabledError,
} from '../services/modelProviderUsageService';
import * as traeService from '../services/traeService';
import type { TraePlatformId } from '../services/traeService';
import { useCodexPelicanStore } from '../stores/useCodexPelicanStore';
import { acpSource } from '../services/acpCodexService';
import { linkedPresentation } from '../components/workspace/features/linkedAccount';
import { workspaceProviderQuota } from '../components/workspace/workspaceProviderQuota';
import { WorkspaceHome } from '../components/workspace/WorkspaceHome';
import { useWorkspaceCodexService } from '../components/workspace/useWorkspaceCodexService';
import { WorkspaceCodexServiceStatus } from '../components/workspace/WorkspaceCodexServiceStatus';
import { WorkspaceAccountSummary, type DashboardAccountContent } from '../components/workspace/WorkspaceAccountSummary';
import { useWorkspace } from '../components/workspace/WorkspaceProvider';
import { accountRows, confirmedCurrent, workspaceMessage, workspaceReadScope, workspaceReadSource } from '../components/workspace/workspaceAccountModel';
import { getPlatformPlanBadge, platformPlanBadgeClasses } from '../presentation/platformPlanBadge';
import { presentGeminiAccount, getGeminiAccountIdentity } from '../presentation/geminiAccountPresentation';
import { getCodexAccountAlias } from '../utils/codexAccountAlias';
import { workbuddyNeedsReauthorization } from '../utils/workbuddyAuth';
import { prefetchDashboardAccounts, storeAccountRead, type AccountRead, type AccountReadState } from './dashboardAccountPrefetch';
import {
  buildEmptyTraeCurrentIdsByPlatform,
  getZedRecommendationScore,
  isTraeSuitePlatform,
  pickRecommendedTraeAccount,
  resolveDashboardCodexBalance,
  toFiniteNumber,
  TRAE_SUITE_DASHBOARD_PLATFORM_IDS,
} from './dashboardAccountHelpers';

interface DashboardPageProps {
  onOpenT3: (id: string) => void;
  onNavigate: (page: Page) => void;
  onOpenPlatformLayout: () => void;
  onEasterEggTriggerClick: () => void;
}

interface DashboardCardCollapseState {
  workbuddy: boolean;
  workbuddy_ai: boolean;
  minimaxcode: boolean;
}


const fetchAgAccounts = storeAccountRead(useAccountStore);
const fetchCodexAccounts = storeAccountRead(useCodexAccountStore);
const fetchCodexCurrent = () => useCodexAccountStore.getState().fetchCurrentAccount({ throwOnError: true });
const fetchClaudeAccounts = storeAccountRead(useClaudeAccountStore);
const fetchZedAccounts = storeAccountRead(useZedAccountStore);
const fetchGitHubCopilotAccounts = storeAccountRead(useGitHubCopilotAccountStore);
const fetchWindsurfAccounts = storeAccountRead(useWindsurfAccountStore);
const fetchKiroAccounts = storeAccountRead(useKiroAccountStore);
const fetchCursorAccounts = storeAccountRead(useCursorAccountStore);
const fetchGrokAccounts = storeAccountRead(useGrokAccountStore);
const fetchCodebuddyAccounts = storeAccountRead(useCodebuddyAccountStore);
const fetchCodebuddyCnAccounts = storeAccountRead(useCodebuddyCnAccountStore);
const fetchCodebuddyCliAccounts = async () => {
  await useCodebuddyCliLoginStore.getState().load();
  const { readError } = useCodebuddyCliLoginStore.getState();
  if (readError) throw new Error(readError);
};
const fetchQoderAccounts = storeAccountRead(useQoderAccountStore);
const fetchQoderCnAccounts = storeAccountRead(useQoderCnAccountStore);
const fetchZcodeAccounts = storeAccountRead(useZcodeAccountStore);
const fetchT3codeAccounts = storeAccountRead(useT3codeAccountStore);
const fetchTraeAccounts = storeAccountRead(useTraeAccountStore);
const fetchWorkbuddyAccounts = storeAccountRead(useWorkbuddyAccountStore);
const fetchWorkbuddyAiAccounts = storeAccountRead(useWorkbuddyAiAccountStore);
const fetchMinimaxCodeAccounts = storeAccountRead(useMinimaxCodeAccountStore);
const dashboardReads: Array<[PlatformId, AccountRead]> = [
  ['antigravity', fetchAgAccounts],
  ['codex', fetchCodexAccounts],
  ['codex', fetchCodexCurrent],
  ['claude_manager', fetchClaudeAccounts],
  ['zed', fetchZedAccounts],
  ['github-copilot', fetchGitHubCopilotAccounts],
  ['windsurf', fetchWindsurfAccounts],
  ['kiro', fetchKiroAccounts],
  ['cursor', fetchCursorAccounts],
  ['grok', fetchGrokAccounts],
  ['codebuddy', fetchCodebuddyAccounts],
  ['codebuddy_cn', fetchCodebuddyCnAccounts],
  ['codebuddy_cli', fetchCodebuddyCliAccounts],
  ['qoder', fetchQoderAccounts],
  ['qoder_cn', fetchQoderCnAccounts],
  ['zcode', fetchZcodeAccounts],
  ['t3code', fetchT3codeAccounts],
  ['trae', fetchTraeAccounts],
  ['workbuddy', fetchWorkbuddyAccounts],
  ['workbuddy_ai', fetchWorkbuddyAiAccounts],
  ['minimaxcode', fetchMinimaxCodeAccounts],
];

// Gemini reports a boolean failure flag, unlike the error messages in the other stores.
const fetchGeminiAccounts = async () => {
  await useGeminiAccountStore.getState().fetchAccounts();
  if (useGeminiAccountStore.getState().error) throw new Error('gemini_account_read_failed');
};
const workspaceReads: typeof dashboardReads = isPlatformAvailable('gemini_desktop')
  ? [...dashboardReads, ['gemini_desktop', fetchGeminiAccounts]] : dashboardReads;

export function DashboardPage({
  onOpenT3,
  onNavigate,
  onOpenPlatformLayout,
  onEasterEggTriggerClick: _onEasterEggTriggerClick,
}: DashboardPageProps) {
  const { t, i18n } = useTranslation();
  const { view, scope, platform: filterPlatform } = useWorkspace();
  const antigravityRuntimeTarget = useAntigravityRuntimeTarget();
  const relayBalanceDisabled = useCodexRelayBalanceDisabled();
  const viewingAccounts = view === 'accounts' || view === 'home';
  const [readStates, setReadStates] = React.useState(() => new Map<AccountRead, AccountReadState>());
  const readController = React.useRef<AbortController | null>(null);
  const reportRead = React.useCallback((read: AccountRead, status: AccountReadState) => {
    setReadStates(previous => new Map(previous).set(read, status));
  }, []);
  const remoteHiddenPlatformIds = useRemoteConfigStore((state) => state.hiddenPlatformIds);
  const remoteHiddenPlatformSet = useMemo(
    () => new Set(remoteHiddenPlatformIds),
    [remoteHiddenPlatformIds],
  );
  const scopedPlatform = view === 'accounts' ? filterPlatform : '';
  const accountReads = useMemo(() => {
    const sources = workspaceReadScope(scopedPlatform, remoteHiddenPlatformSet);
    return workspaceReads.filter(([id]) => sources.has(id));
  }, [scopedPlatform, remoteHiddenPlatformSet]);
  const reloadReads = useCallback((reads: AccountRead[]) => {
    if (!reads.length) return;
    setReadStates(previous => {
      const next = new Map(previous);
      reads.forEach(read => next.delete(read));
      return next;
    });
    void prefetchDashboardAccounts(reads, reportRead, { signal: readController.current?.signal });
  }, [reportRead]);
  // A tray or another window can switch back without updating this account store.
  const reloadAfterService = useCallback(() => reloadReads([fetchCodexCurrent]), [reloadReads]);
  const codexService = useWorkspaceCodexService(
    scope === 'local' && accountReads.some(([id]) => id === 'codex'), reloadAfterService,
  );
  const bindingFailed = codexService?.failed && codexService.current === undefined;
  const pendingPlatforms = accountReads.filter(([, read]) => !readStates.has(read)).map(([id]) => id);
  if (codexService && codexService.current === undefined && !bindingFailed) pendingPlatforms.push('codex');
  const unavailable = accountReads.filter(([, read]) => {
    const state = readStates.get(read);
    return state && state !== 'ready';
  });
  const unavailablePlatforms = unavailable.map(([id]) => id);
  if (bindingFailed) unavailablePlatforms.push('codex');
  const retryReads = () => {
    if (bindingFailed) codexService.retry();
    reloadReads(unavailable.filter(([, read]) => readStates.get(read) === 'failed').map(([, read]) => read));
  };

  const [tagModalState, setTagModalState] = React.useState<{ accountId: string; platform: PlatformId | 'codebuddy_cn'; tags: string[] } | null>(null);
  const [dashboardCardCollapse, setDashboardCardCollapse] = React.useState<DashboardCardCollapseState>({
    workbuddy: false,
    workbuddy_ai: false,
    minimaxcode: false,
  });

  const toggleDashboardCardCollapse = useCallback((platform: keyof DashboardCardCollapseState) => {
    setDashboardCardCollapse((prev) => ({
      ...prev,
      [platform]: !prev[platform],
    }));
  }, []);

  const handleSaveTags = async (newTags: string[]) => {
    if (!tagModalState) return;
    const accountId = tagModalState.accountId;
    switch (tagModalState.platform) {
      case 'antigravity':
        await useAccountStore.getState().updateAccountTags(accountId, newTags);
        break;
      case 'codex':
        await useCodexAccountStore.getState().updateAccountTags(accountId, newTags);
        break;
      case 'claude_manager':
        await useClaudeAccountStore.getState().updateAccountTags(accountId, newTags);
        break;
      case 'github-copilot':
        await useGitHubCopilotAccountStore.getState().updateAccountTags(accountId, newTags);
        break;
      case 'windsurf':
        await useWindsurfAccountStore.getState().updateAccountTags(accountId, newTags);
        break;
      case 'kiro':
        await useKiroAccountStore.getState().updateAccountTags(accountId, newTags);
        break;
      case 'cursor':
        await useCursorAccountStore.getState().updateAccountTags(accountId, newTags);
        break;
      case 'grok':
        await useGrokAccountStore.getState().updateAccountTags(accountId, newTags);
        break;
      case 'codebuddy':
        await useCodebuddyAccountStore.getState().updateAccountTags(accountId, newTags);
        break;
      case 'codebuddy_cn':
        await useCodebuddyCnAccountStore.getState().updateAccountTags(accountId, newTags);
        break;
      case 'qoder':
        await useQoderAccountStore.getState().updateAccountTags(accountId, newTags);
        break;
      case 'qoder_cn':
        await useQoderCnAccountStore.getState().updateAccountTags(accountId, newTags);
        break;
      case 'zcode':
        await useZcodeAccountStore.getState().updateAccountTags(accountId, newTags);
        break;
      case 't3code':
        await useT3codeAccountStore.getState().updateAccountTags(accountId, newTags);
        break;
      case 'trae':
        await useTraeAccountStore.getState().updateAccountTags(accountId, newTags);
        break;
      case 'workbuddy_ai':
        await useWorkbuddyAiAccountStore.getState().updateAccountTags(accountId, newTags);
        break;
      case 'workbuddy':
        await useWorkbuddyAccountStore.getState().updateAccountTags(accountId, newTags);
        break;
      case 'minimaxcode':
        await useMinimaxCodeAccountStore.getState().updateAccountTags(accountId, newTags);
        break;
      case 'zed':
        await useZedAccountStore.getState().updateAccountTags(accountId, newTags);
        break;
    }
  };

  const {
    orderedEntryIds,
    hiddenEntryIds,
    platformGroups,
    apiRelayDashboardVisible,
  } = usePlatformLayoutStore();
  const apiRelayEntryEnabled = useSponsorStore((state) => Boolean(state.state.sponsorModule));
  const apiRelayDashboardEnabled = apiRelayEntryEnabled && apiRelayDashboardVisible;
  const hiddenEntrySet = useMemo(() => new Set(hiddenEntryIds), [hiddenEntryIds]);
  const visibleEntryOrder = useMemo(
    () =>
      orderedEntryIds.filter((entryId) => {
        if (hiddenEntrySet.has(entryId)) {
          return false;
        }
        return resolveEntryPlatformIds(entryId, platformGroups).some(
          (platformId) => !remoteHiddenPlatformSet.has(platformId),
        );
      }),
    [orderedEntryIds, hiddenEntrySet, platformGroups, remoteHiddenPlatformSet],
  );
  const wakeupResults = useCodexAccountWakeupResults(
    viewingAccounts || (!remoteHiddenPlatformSet.has('codex') && visibleEntryOrder.some(
      entryId => resolveEntryPlatformIds(entryId, platformGroups).includes('codex'),
    )),
  );
  const [launchAgAccount, setLaunchAgAccount] = React.useState<Account | null>(null);
  const [privacyModeEnabled, setPrivacyModeEnabled] = React.useState<boolean>(() =>
    isPrivacyModeEnabledByDefault()
  );
  const maskAccountText = React.useCallback(
    (value?: string | null) => maskSensitiveValue(value, privacyModeEnabled),
    [privacyModeEnabled],
  );
  const [agDisplayGroups, setAgDisplayGroups] = React.useState<DisplayGroup[]>([]);
  const navigateToPlatform = useCallback((platformId: PlatformId) => {
    onNavigate(PLATFORM_PAGE_MAP[platformId]);
  }, [onNavigate]);

  React.useEffect(() => {
    const syncPrivacyMode = () => {
      setPrivacyModeEnabled(isPrivacyModeEnabledByDefault());
    };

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
  }, []);


  // Antigravity Data
  const {
    accounts: agAccounts,
    currentAccountsByTarget: agCurrentAccountsByTarget,
    switchAccount: switchAgAccount,
    fetchCurrentAccount: fetchAgCurrent
  } = useAccountStore();
  const agCurrent = agCurrentAccountsByTarget[antigravityRuntimeTarget] ?? null;
  const [agQuotaResetTick, setAgQuotaResetTick] = useState(0);
  useEffect(
    () => scheduleNextAntigravityQuotaReset(agAccounts, () => setAgQuotaResetTick((tick) => tick + 1)),
    [agAccounts, agQuotaResetTick],
  );

  // Codex Data
  const {
    accounts: codexAccounts,
    currentAccount: codexCurrent,
    switchAccount: switchCodexAccount,
  } = useCodexAccountStore();

  // Claude Code Data
  const {
    accounts: claudeAccounts,
    currentAccountId: claudeCurrentId,
    switchAccount: switchClaudeAccount,
  } = useClaudeAccountStore();

  // GitHub Copilot Data
  const {
    accounts: githubCopilotAccounts,
    currentAccountId: githubCopilotCurrentId,
    switchAccount: switchGitHubCopilotAccount,
  } = useGitHubCopilotAccountStore();

  // Windsurf Data
  const {
    accounts: windsurfAccounts,
    currentAccountId: windsurfCurrentId,
    switchAccount: switchWindsurfAccount,
  } = useWindsurfAccountStore();

  // Kiro Data
  const {
    accounts: kiroAccounts,
    currentAccountId: kiroCurrentId,
    switchAccount: switchKiroAccount,
  } = useKiroAccountStore();

  // Cursor Data
  const {
    accounts: cursorAccounts,
    currentAccountId: cursorCurrentId,
    switchAccount: switchCursorAccount,
  } = useCursorAccountStore();

  // Grok CLI Data
  const {
    accounts: grokAccounts,
    currentAccountId: grokCurrentId,
    switchAccount: switchGrokAccount,
  } = useGrokAccountStore();

  const {
    accounts: codebuddyAccounts,
    currentAccountId: codebuddyCurrentId,
    switchAccount: switchCodebuddyAccount,
  } = useCodebuddyAccountStore();

  const {
    accounts: codebuddyCnAccounts,
    currentAccountId: codebuddyCnCurrentId,
    switchAccount: switchCodebuddyCnAccount,
  } = useCodebuddyCnAccountStore();

  const { accounts: cliAccounts, refreshCredits } = useCodebuddyCliAccounts();
  const [launchCliId, setLaunchCliId] = React.useState<string>();
  const launchCli = cliAccounts.find(account => account.id === launchCliId);

  const {
    accounts: qoderAccounts,
    currentAccountId: qoderCurrentId,
    switchAccount: switchQoderAccount,
  } = useQoderAccountStore();

  const {
    accounts: qoderCnAccounts,
    currentAccountId: qoderCnCurrentId,
    switchAccount: switchQoderCnAccount,
  } = useQoderCnAccountStore();

  const {
    accounts: zcodeAccounts,
    currentAccountId: zcodeCurrentId,
    switchAccount: switchZcodeAccount,
  } = useZcodeAccountStore();

  const {
    accounts: t3codeAccounts,
    currentAccountId: t3codeCurrentId,
  } = useT3codeAccountStore();

  const {
    accounts: traeAccounts,
    currentAccountId: traeCurrentId,
  } = useTraeAccountStore();
  const [traeCurrentIdsByPlatform, setTraeCurrentIdsByPlatform] = React.useState<
    Record<TraePlatformId, string | null>
  >(buildEmptyTraeCurrentIdsByPlatform);
  const traeCurrentReadVersion = React.useRef(0);

  const refreshTraeCurrentIdsByPlatform = React.useCallback(async () => {
    const requestVersion = ++traeCurrentReadVersion.current;
    try {
      const accounts = await traeService.getTraeCurrentAccounts([...TRAE_SUITE_DASHBOARD_PLATFORM_IDS]);
      if (requestVersion !== traeCurrentReadVersion.current) return;
      const entries = TRAE_SUITE_DASHBOARD_PLATFORM_IDS.map(platformId => [
        platformId, accounts[platformId]?.id ?? null,
      ]);
      setTraeCurrentIdsByPlatform((prev) => ({
        ...prev,
        ...Object.fromEntries(entries),
      }) as Record<TraePlatformId, string | null>);
    } catch (error) {
      console.error('Failed to refresh Trae current ids:', error);
    }
  }, []);

  React.useEffect(() => {
    void refreshTraeCurrentIdsByPlatform();
  }, [refreshTraeCurrentIdsByPlatform, traeAccounts.length]);

  React.useEffect(() => {
    setTraeCurrentIdsByPlatform((prev) => ({
      ...prev,
      trae: traeCurrentId ?? null,
    }));
  }, [traeCurrentId]);

  const {
    accounts: workbuddyAccounts,
    currentAccountId: workbuddyCurrentId,
    switchAccount: switchWorkbuddyAccount,
  } = useWorkbuddyAccountStore();
  const { accounts: workbuddyAiAccounts, currentAccountId: workbuddyAiCurrentId } = useWorkbuddyAiAccountStore();

  const {
    accounts: minimaxCodeAccounts,
    currentAccountId: minimaxCodeCurrentId,
    switchAccount: switchMinimaxCodeAccount,
  } = useMinimaxCodeAccountStore();

  const {
    accounts: zedAccounts,
    currentAccountId: zedCurrentId,
    switchAccount: switchZedAccount,
  } = useZedAccountStore();

  const resolveCurrent = confirmedCurrent;
  const agCurrentId = agCurrent?.id;
  const codexCurrentId = codexService?.current ? undefined : codexCurrent?.id;

  const agCurrentAccount = useMemo(() => {
    return resolveCurrent(agAccounts, agCurrentId, agCurrent);
  }, [agAccounts, agCurrent, agCurrentId, resolveCurrent]);

  const codexCurrentAccount = useMemo(() => {
    return resolveCurrent(codexAccounts, codexCurrentId, codexCurrent);
  }, [codexAccounts, codexCurrent, codexCurrentId, resolveCurrent]);

  const claudeCurrent = useMemo(
    () => resolveCurrent(claudeAccounts, claudeCurrentId),
    [claudeAccounts, claudeCurrentId, resolveCurrent],
  );

  React.useEffect(() => {
    let disposed = false;

    const loadDisplayGroups = () => {
      getDisplayGroups()
        .then((groups) => {
          if (!disposed) {
            setAgDisplayGroups(groups);
          }
        })
        .catch((error) => {
          console.error('Failed to load display groups:', error);
        });
    };

    loadDisplayGroups();
    const order = visibleEntryOrder.flatMap((entry) => resolveEntryPlatformIds(entry, platformGroups))
      .map(workspaceReadSource);
    if (scopedPlatform) order.unshift(workspaceReadSource(scopedPlatform));
    const rank = (id: PlatformId) => order.includes(id) ? order.indexOf(id) : order.length;
    const reads = [...dashboardReads].sort(([a], [b]) => rank(a) - rank(b)).map(([, read]) => read);
    const controller = new AbortController();
    readController.current = controller;
    void prefetchDashboardAccounts(reads, reportRead, { signal: controller.signal });

    return () => {
      disposed = true;
      controller.abort();
    };
  }, [reportRead]);

  React.useEffect(() => {
    void fetchAgCurrent(antigravityRuntimeTarget);
  }, [antigravityRuntimeTarget, fetchAgCurrent]);

  const traeAccountsByPlatform = useMemo<Record<TraePlatformId, TraeAccount[]>>(() => {
    const result: Record<TraePlatformId, TraeAccount[]> = {
      trae: [],
      trae_solo: [],
      trae_cn: [],
      trae_solo_cn: [],
    };
    for (const account of traeAccounts) {
      result[getTraeAccountPlatformId(account)].push(account);
    }
    return result;
  }, [traeAccounts]);

  const geminiAccounts = useGeminiAccountStore((state) => state.accounts);
  const geminiAccountCount = geminiAccounts.length;
  const geminiCurrentId = useGeminiAccountStore(state => state.currentAccountId);
  const geminiUsage = useGeminiAccountStore(state => state.lastSuccessfulUsage);
  React.useEffect(() => {
    if (!isPlatformAvailable('gemini_desktop')) return;
    const controller = new AbortController();
    void prefetchDashboardAccounts([fetchGeminiAccounts], reportRead, { signal: controller.signal });
    return () => controller.abort();
  }, [reportRead]);

  // Statistics
  const stats = useMemo(() => {
    return {
      total:
        geminiAccountCount + agAccounts.length +
        codexAccounts.length +
        claudeAccounts.length +
        zedAccounts.length +
        githubCopilotAccounts.length +
        windsurfAccounts.length +
        kiroAccounts.length +
        cursorAccounts.length +        grokAccounts.length +
        codebuddyAccounts.length +
        codebuddyCnAccounts.length +
        cliAccounts.length +
        qoderAccounts.length +
        qoderCnAccounts.length +
        zcodeAccounts.length +
        t3codeAccounts.length +
        traeAccounts.length +
        workbuddyAccounts.length +
        workbuddyAiAccounts.length +
        minimaxCodeAccounts.length,
      antigravity: agAccounts.length,
      codex: codexAccounts.length,
      claude: claudeAccounts.length,
      zed: zedAccounts.length,
      githubCopilot: githubCopilotAccounts.length,
      windsurf: windsurfAccounts.length,
      kiro: kiroAccounts.length,
      cursor: cursorAccounts.length,      grok: grokAccounts.length,
      codebuddy: codebuddyAccounts.length,
      codebuddy_cn: codebuddyCnAccounts.length,
      codebuddy_cli: cliAccounts.length,
      qoder: qoderAccounts.length,
      qoder_cn: qoderCnAccounts.length,
      zcode: zcodeAccounts.length,
      t3code: t3codeAccounts.length,
      trae: traeAccountsByPlatform.trae.length,
      trae_solo: traeAccountsByPlatform.trae_solo.length,
      trae_cn: traeAccountsByPlatform.trae_cn.length,
      trae_solo_cn: traeAccountsByPlatform.trae_solo_cn.length,
      workbuddy: workbuddyAccounts.length,
      minimaxcode: minimaxCodeAccounts.length,
    };
  }, [geminiAccountCount, cliAccounts.length, agAccounts, codexAccounts, claudeAccounts, zedAccounts, githubCopilotAccounts, windsurfAccounts, kiroAccounts, cursorAccounts, grokAccounts, codebuddyAccounts, codebuddyCnAccounts, qoderAccounts, qoderCnAccounts, zcodeAccounts, t3codeAccounts, traeAccounts, traeAccountsByPlatform, workbuddyAccounts, workbuddyAiAccounts, minimaxCodeAccounts]);

  const dashboardAvailableTags = useMemo(() => {
    const tagSet = new Set<string>();
    const allAccounts = [
      ...agAccounts,
      ...codexAccounts,
      ...claudeAccounts,
      ...zedAccounts,
      ...githubCopilotAccounts,
      ...windsurfAccounts,
      ...kiroAccounts,
      ...cursorAccounts,      ...grokAccounts,
      ...codebuddyAccounts,
      ...codebuddyCnAccounts,
      ...qoderAccounts,
      ...qoderCnAccounts,
      ...zcodeAccounts,
      ...t3codeAccounts,
      ...traeAccounts,
      ...workbuddyAccounts,
      ...workbuddyAiAccounts,
      ...minimaxCodeAccounts,
    ];
    for (const acc of allAccounts) {
      if (acc.tags) {
        for (const tag of acc.tags) {
          tagSet.add(tag);
        }
      }
    }
    return Array.from(tagSet).sort((a, b) => a.localeCompare(b));
  }, [agAccounts, codexAccounts, claudeAccounts, zedAccounts, githubCopilotAccounts, windsurfAccounts, kiroAccounts, cursorAccounts, grokAccounts, codebuddyAccounts, codebuddyCnAccounts, qoderAccounts, qoderCnAccounts, zcodeAccounts, t3codeAccounts, traeAccounts, workbuddyAccounts, workbuddyAiAccounts, minimaxCodeAccounts]);


  // Refresh States
  const [refreshing, setRefreshing] = React.useState<Set<string>>(new Set());
  const [dashboardActionMessage, setDashboardActionMessage] = React.useState<{
    text: string;
    tone?: 'error';
  } | null>(null);
  const [codexApiUsageMap, setCodexApiUsageMap] =
    React.useState<Record<string, CodexApiKeyUsageState>>(() => readCodexApiKeyUsageCache());
  const [cardRefreshing, setCardRefreshing] = React.useState<{
    ag: boolean;
    codex: boolean;
    claude: boolean;
    zed: boolean;
    githubCopilot: boolean;
    windsurf: boolean;
    kiro: boolean;
    cursor: boolean;
    grok: boolean;
    codebuddy: boolean;
    codebuddyCn: boolean;
    qoder: boolean;
    qoderCn: boolean;
    zcode: boolean;
    t3code: boolean;
    trae: boolean;
    trae_cn: boolean;
    trae_solo: boolean;
    trae_solo_cn: boolean;
    workbuddy: boolean;
    workbuddy_ai: boolean;
    minimaxcode: boolean;
  }>({
    ag: false,
    codex: false,
    claude: false,
    zed: false,
    githubCopilot: false,
    windsurf: false,
    kiro: false,
    cursor: false,
    grok: false,
    codebuddy: false,
    codebuddyCn: false,
    qoder: false,
    qoderCn: false,
    zcode: false,
    t3code: false,
    trae: false,
    trae_cn: false,
    trae_solo: false,
    trae_solo_cn: false,
    workbuddy: false,
    workbuddy_ai: false,
    minimaxcode: false,
  });

  // Refresh Handlers
  const handleRefreshAg = async (accountId: string) => {
    if (refreshing.has(accountId)) return;
    setRefreshing(prev => new Set(prev).add(accountId));
    try {
      await withQuotaRecovery(accountId, () => useAccountStore.getState().refreshQuota(accountId, antigravityRuntimeTarget));
    } catch (error) {
      if (error instanceof AntigravityRecoveryCancelled) return;
      const issue = classifyQuotaFailure(error);
      const current = useAccountStore.getState().accounts.find(a => a.id === accountId);
      brieflyShowQuotaMessage(setDashboardActionMessage,
        t(issue.kind === 'temporary' ? quotaRefreshFeedback(current) : issue.key));
      console.error('Refresh failed:', error);
    } finally {
      setRefreshing(prev => {
        const next = new Set(prev);
        next.delete(accountId);
        return next;
      });
    }
  };

  const accountActions = useDashboardAccountActions(
    () => setDashboardActionMessage(null),
    (action, platform, accountId, error) => {
      const detail = String(error).replace(/^Error:\s*/, '').trim();
      if (action === 'switch' && platform === 'claude_manager' && detail.startsWith('APP_PATH_NOT_FOUND:claude')) {
        window.dispatchEvent(new CustomEvent('app-path-missing', {
          detail: { app: 'claude', retry: { kind: 'switchAccount', accountId } },
        }));
        return;
      }
      const message = action === 'refresh'
        ? t('common.shared.refreshFailed', { error: detail })
        : t('messages.switchFailed', { error: detail });
      setDashboardActionMessage({ text: `${getPlatformLabel(platform, t)} · ${message}`, tone: 'error' });
    },
  );

  const [codexBalanceProviders, setCodexBalanceProviders] = useState<CodexModelProvider[]>();
  useEffect(() => {
    if (!codexAccounts.some(isCodexChatCompletionsApiKeyAccount) &&
        !(codexCurrentAccount && isCodexChatCompletionsApiKeyAccount(codexCurrentAccount))) return;
    let active = true;
    void listCodexModelProviders().then((providers) => {
      if (active) setCodexBalanceProviders(providers);
    }).catch((error) => console.error('Failed to load dashboard balance providers:', error));
    return () => { active = false; };
  }, [codexAccounts, codexCurrentAccount]);

  const getCodexBalance = useCallback((account: CodexAccount) =>
    resolveDashboardCodexBalance(account, relayBalanceDisabled, codexBalanceProviders, codexApiUsageMap[account.id]),
  [codexApiUsageMap, codexBalanceProviders, relayBalanceDisabled]);

  const refreshCodexApiUsage = useCallback(async (
    account: CodexAccount,
    options?: { force?: boolean },
  ) => {
    const { visible, usage, sourceBinding } = getCodexBalance(account);
    if (!visible) return;
    setCodexApiUsageMap((prev) => ({
      ...prev,
      [account.id]: {
        ...usage,
        sourceBinding,
        loading: true,
        error: undefined,
        unavailable: false,
      },
    }));
    let result: CodexApiKeyUsageState | undefined;
    try {
      const updates = await refreshCodexApiKeyUsageForAccounts([account], options);
      result = updates[account.id];
    } catch (error) {
      if (!isRelayBalanceDisabledError(error)) {
        const unavailable = isModelProviderUsageUnavailableError(error);
        result = {
          loading: false,
          error: unavailable ? undefined : String(error).replace(/^Error:\s*/, ''),
          unavailable,
          updatedAt: Date.now(),
        };
      }
    }
    setCodexApiUsageMap((prev) => ({
      ...prev,
      [account.id]: { ...prev[account.id], ...result, loading: false },
    }));
    return result;
  }, [getCodexBalance]);

  React.useEffect(() => {
    const syncUsageCache = () => {
      const cache = readCodexApiKeyUsageCache();
      setCodexApiUsageMap((previous) => ({ ...previous, ...cache }));
    };
    window.addEventListener(CODEX_API_KEY_USAGE_REFRESHED_EVENT, syncUsageCache);
    return () =>
      window.removeEventListener(
        CODEX_API_KEY_USAGE_REFRESHED_EVENT,
        syncUsageCache,
      );
  }, []);

  const refreshCardTargets = async <T,>(
    key: keyof typeof cardRefreshing,
    targets: readonly T[],
    refresh: (items: T[]) => ReturnType<typeof refreshAccountBatch>,
  ) => {
    if (cardRefreshing[key] || !targets.length) return;
    setDashboardActionMessage(null);
    setCardRefreshing((prev) => ({ ...prev, [key]: true }));
    try {
      const result = await refresh([...new Set(targets)]);
      if (result.failed && key === 'ag') {
        brieflyShowQuotaMessage(setDashboardActionMessage,
          t(result.succeeded ? 'common.codexUsage.refreshPartial' : 'common.codexUsage.accountRefreshFailed'));
      } else if (result.failed) {
        setDashboardActionMessage({
          text: result.succeeded
            ? t('common.codexUsage.refreshPartial')
            : t('common.shared.refreshFailed', { error: result.firstError }),
          tone: 'error',
        });
      }
    } catch (error) {
      setDashboardActionMessage({
        text: t('common.shared.refreshFailed', { error: String(error).replace(/^Error:\s*/, '') }),
        tone: 'error',
      });
    } finally {
      setCardRefreshing((prev) => ({ ...prev, [key]: false }));
    }
  };

  const handleRefreshAgCard = () => {
    const idsToRefresh = Array.from(new Set([agCurrentAccount?.id, agRecommended?.id].filter(Boolean))) as string[];
    return refreshCardTargets('ag', idsToRefresh, (ids) =>
      refreshAccountBatch(ids, async (id) => {
        try {
          await withQuotaRecovery(id, () => useAccountStore.getState().refreshQuota(id, antigravityRuntimeTarget));
        } catch (error) {
          if (error instanceof AntigravityRecoveryCancelled) return 'skipped';
          throw error;
        }
      }));
  };

  const handleRefreshZedCard = () => {
    const idsToRefresh = [zedCurrent?.id, zedRecommended?.id].filter(Boolean) as string[];
    return refreshCardTargets('zed', idsToRefresh, useZedAccountStore.getState().refreshSelectedTokens);
  };

  const handleRefreshGitHubCopilotCard = () => {
    const idsToRefresh = [githubCopilotCurrent?.id, githubCopilotRecommended?.id].filter(Boolean) as string[];
    return refreshCardTargets('githubCopilot', idsToRefresh, useGitHubCopilotAccountStore.getState().refreshSelectedTokens);
  };

  const handleRefreshWindsurfCard = () => {
    const idsToRefresh = [windsurfCurrent?.id, windsurfRecommended?.id].filter(Boolean) as string[];
    return refreshCardTargets('windsurf', idsToRefresh, useWindsurfAccountStore.getState().refreshSelectedTokens);
  };

  const handleRefreshKiroCard = () => {
    const idsToRefresh = [kiroCurrent?.id, kiroRecommended?.id].filter(Boolean) as string[];
    return refreshCardTargets('kiro', idsToRefresh, useKiroAccountStore.getState().refreshSelectedTokens);
  };

  const handleRefreshCursorCard = () => {
    const idsToRefresh = [cursorCurrent?.id, cursorRecommended?.id].filter(Boolean) as string[];
    return refreshCardTargets('cursor', idsToRefresh, useCursorAccountStore.getState().refreshSelectedTokens);
  };

  const handleRefreshGrokCard = () => {
    const idsToRefresh = [grokCurrent?.id, grokRecommended?.id].filter(Boolean) as string[];
    return refreshCardTargets('grok', idsToRefresh, useGrokAccountStore.getState().refreshSelectedTokens);
  };

  const handleRefreshCodebuddyCard = () => {
    const idsToRefresh = [codebuddyCurrent?.id, codebuddyRecommended?.id].filter(Boolean) as string[];
    return refreshCardTargets('codebuddy', idsToRefresh, useCodebuddyAccountStore.getState().refreshSelectedTokens);
  };

  const handleRefreshCodebuddyCnCard = () => {
    const idsToRefresh = Array.from(new Set([codebuddyCnCurrent?.id, codebuddyCnRecommended?.id].filter(Boolean))) as string[];
    return refreshCardTargets('codebuddyCn', idsToRefresh, useCodebuddyCnAccountStore.getState().refreshSelectedTokens);
  };

  const handleRefreshQoderCard = () => {
    const idsToRefresh = [qoderCurrent?.id, qoderRecommended?.id].filter(Boolean) as string[];
    return refreshCardTargets('qoder', idsToRefresh, useQoderAccountStore.getState().refreshSelectedTokens);
  };

  const handleRefreshQoderCnCard = () => {
    const idsToRefresh = [qoderCnCurrent?.id, qoderCnRecommended?.id].filter(Boolean) as string[];
    return refreshCardTargets('qoderCn', idsToRefresh, useQoderCnAccountStore.getState().refreshSelectedTokens);
  };

  const handleRefreshZcodeCard = () => {
    const idsToRefresh = Array.from(
      new Set([zcodeCurrent?.id, zcodeRecommended?.id].filter(Boolean)),
    ) as string[];
    return refreshCardTargets('zcode', idsToRefresh, useZcodeAccountStore.getState().refreshSelectedTokens);
  };

  const handleRefreshTraeCard = (platformId: TraePlatformId = 'trae') => {
    const current = getTraeCurrentForPlatform(platformId);
    const recommended = getTraeRecommendedForPlatform(platformId);
    const idsToRefresh = [current?.id, recommended?.id].filter(Boolean) as string[];
    return refreshCardTargets(platformId, idsToRefresh, useTraeAccountStore.getState().refreshSelectedTokens);
  };

  const handleRefreshWorkbuddyCard = (platformId: 'workbuddy' | 'workbuddy_ai') => {
    const international = platformId === 'workbuddy_ai';
    const current = international ? workbuddyAiCurrent : workbuddyCurrent;
    const recommended = international ? workbuddyAiRecommended : workbuddyRecommended;
    const idsToRefresh = Array.from(new Set([current?.id, recommended?.id].filter(Boolean))) as string[];
    return refreshCardTargets(platformId, idsToRefresh, (international ? useWorkbuddyAiAccountStore : useWorkbuddyAccountStore).getState().refreshSelectedTokens);
  };

  const handleRefreshMinimaxCodeCard = () => {
    const idsToRefresh = Array.from(new Set([minimaxCodeCurrent?.id, minimaxCodeRecommended?.id].filter(Boolean))) as string[];
    return refreshCardTargets('minimaxcode', idsToRefresh, useMinimaxCodeAccountStore.getState().refreshSelectedTokens);
  };

  // Antigravity Recommendation Logic
  const agRecommended = useMemo(() => {
    if (agAccounts.length <= 1) return null;
    const currentId = agCurrentAccount?.id;

    // Simple logic: find account with highest overall quota that isn't current
    const others = agAccounts.filter((a) => {
      if (a.id === currentId) return false;
      if (a.disabled) return false;
      if (a.quota?.is_forbidden) return false;
      if (!a.quota?.models || a.quota.models.length === 0) return false;
      return true;
    });
    if (others.length === 0) return null;

    return others.reduce((prev, curr) => {
      // Calculate a score based on effective quotas (including locally restored resets).
      const getScore = (acc: Account) => {
        const effectiveQuota = resolveEffectiveAntigravityQuota(
          acc.quota,
          Date.now(),
          Boolean(acc.disabled),
        );
        if (!effectiveQuota?.models?.length) return -1;
        // Average percentage of all models
        const total = effectiveQuota.models.reduce((sum, m) => sum + m.percentage, 0);
        return total / effectiveQuota.models.length;
      };

      return getScore(curr) > getScore(prev) ? curr : prev;
    });
  }, [agAccounts, agCurrentAccount?.id, agQuotaResetTick]);

  const codexRecommended = useMemo(
    () => getRecommendedCodexAccount(
      codexAccounts.filter((account) => !isCodexChatCompletionsApiKeyAccount(account) || isDeepSeekAccount(account)),
      codexCurrentAccount?.id,
    ),
    [codexAccounts, codexCurrentAccount?.id],
  );

  const codexCardRefreshTargets = useMemo(() => {
    const deduped = new Map<string, CodexAccount>();
    [codexCurrentAccount, codexRecommended].forEach((account) => {
      if (!account || !getCodexBalance(account).visible) return;
      deduped.set(account.id, account);
    });
    return Array.from(deduped.values());
  }, [codexCurrentAccount, codexRecommended, getCodexBalance]);

  const canRefreshCodexCard = codexCardRefreshTargets.length > 0;
  const countdownNowMs = useStaticCountdownNow([
    ...collectAntigravityResetTargetMs([agCurrentAccount, agRecommended]),
    ...collectCodexResetTargetMs([codexCurrentAccount, codexRecommended]),
  ]);

  const handleRefreshCodexCard = () => refreshCardTargets('codex', codexCardRefreshTargets, (targets) => {
    const store = useCodexAccountStore.getState();
    return refreshCodexCardAccounts(targets, {
      refreshProvider: (account) => refreshCodexApiUsage(account, { force: true }),
      refreshQuota: (id) => store.refreshQuota(id, { deferRefresh: true }),
      reload: async () => { await Promise.all([store.fetchAccounts(), store.fetchCurrentAccount()]); },
      unavailable: t('codex.modelProviders.usage.noKey'),
    });
  });

  const claudeRecommended = useMemo(
    () => getRecommendedClaudeAccount(claudeAccounts, claudeCurrent?.id),
    [claudeAccounts, claudeCurrent?.id],
  );

  // This card presents subscription quotas. Provider keys use a separate balance query.
  const claudeCardRefreshIds = [claudeCurrent, claudeRecommended].flatMap((account) =>
    account && !isClaudeProviderApiKeyAccount(account) ? [account.id] : []);
  const handleRefreshClaudeCard = () =>
    refreshCardTargets('claude', claudeCardRefreshIds, useClaudeAccountStore.getState().refreshSelectedTokens);

  const githubCopilotCurrent = useMemo(
    () => resolveCurrent(githubCopilotAccounts, githubCopilotCurrentId),
    [githubCopilotAccounts, githubCopilotCurrentId, resolveCurrent],
  );

  const windsurfCurrent = useMemo(
    () => resolveCurrent(windsurfAccounts, windsurfCurrentId),
    [windsurfAccounts, windsurfCurrentId, resolveCurrent],
  );

  const kiroCurrent = useMemo(
    () => resolveCurrent(kiroAccounts, kiroCurrentId),
    [kiroAccounts, kiroCurrentId, resolveCurrent],
  );

  const cursorCurrent = useMemo(
    () => resolveCurrent(cursorAccounts, cursorCurrentId),
    [cursorAccounts, cursorCurrentId, resolveCurrent],
  );

  const grokCurrent = useMemo(
    () => resolveCurrent(grokAccounts, grokCurrentId),
    [grokAccounts, grokCurrentId, resolveCurrent],
  );

  const codebuddyCurrent = useMemo(
    () => resolveCurrent(codebuddyAccounts, codebuddyCurrentId),
    [codebuddyAccounts, codebuddyCurrentId, resolveCurrent],
  );

  const codebuddyCnCurrent = useMemo(
    () => resolveCurrent(codebuddyCnAccounts, codebuddyCnCurrentId),
    [codebuddyCnAccounts, codebuddyCnCurrentId, resolveCurrent],
  );

  const qoderCurrent = useMemo(
    () => resolveCurrent(qoderAccounts, qoderCurrentId),
    [qoderAccounts, qoderCurrentId, resolveCurrent],
  );

  const zcodeCurrent = useMemo(
    () => resolveCurrent(zcodeAccounts, zcodeCurrentId),
    [zcodeAccounts, zcodeCurrentId, resolveCurrent],
  );

  const workbuddyCurrent = useMemo(
    () => resolveCurrent(workbuddyAccounts, workbuddyCurrentId),
    [workbuddyAccounts, workbuddyCurrentId, resolveCurrent],
  );

  const minimaxCodeCurrent = useMemo(
    () => resolveCurrent(minimaxCodeAccounts, minimaxCodeCurrentId),
    [minimaxCodeAccounts, minimaxCodeCurrentId, resolveCurrent],
  );

  const zedCurrent = useMemo(
    () => resolveCurrent(zedAccounts, zedCurrentId),
    [zedAccounts, zedCurrentId, resolveCurrent],
  );

  const githubCopilotRecommended = useMemo(() => {
    if (githubCopilotAccounts.length <= 1) return null;
    const currentId = githubCopilotCurrent?.id;
    const others = githubCopilotAccounts.filter((a) => a.id !== currentId);
    if (others.length === 0) return null;

    const getScore = (acc: GitHubCopilotAccount) => {
      const scores = [acc.quota?.hourly_percentage, acc.quota?.weekly_percentage].filter(
        (value): value is number => typeof value === 'number',
      );
      if (scores.length === 0) return 101;
      return scores.reduce((sum, value) => sum + value, 0) / scores.length;
    };

    return others.reduce((prev, curr) => (getScore(curr) < getScore(prev) ? curr : prev));
  }, [githubCopilotAccounts, githubCopilotCurrent?.id]);

  const windsurfRecommended = useMemo(() => {
    if (windsurfAccounts.length <= 1) return null;
    const currentId = windsurfCurrent?.id;
    const others = windsurfAccounts.filter((account) => account.id !== currentId);
    if (others.length === 0) return null;

    const getScore = (account: WindsurfAccount) => {
      const credits = getWindsurfCreditsSummary(account);
      const promptLeft = toFiniteNumber(credits.promptCreditsLeft);
      const addOnLeft = toFiniteNumber(credits.addOnCredits);

      if (promptLeft != null) {
        return promptLeft * 1000 + (addOnLeft ?? 0);
      }

      const quotaValues = [account.quota?.hourly_percentage, account.quota?.weekly_percentage].filter(
        (value): value is number => typeof value === 'number',
      );
      if (quotaValues.length > 0) {
        const avgUsed = quotaValues.reduce((sum, value) => sum + value, 0) / quotaValues.length;
        return 100 - avgUsed;
      }

      return (account.last_used || account.created_at || 0) / 1e9;
    };

    return others.reduce((prev, curr) => (getScore(curr) > getScore(prev) ? curr : prev));
  }, [windsurfAccounts, windsurfCurrent?.id]);

  const kiroRecommended = useMemo(() => {
    if (kiroAccounts.length <= 1) return null;
    const currentId = kiroCurrent?.id;
    const others = kiroAccounts.filter(
      (account) => account.id !== currentId && !isKiroAccountBanned(account),
    );
    if (others.length === 0) return null;

    const getScore = (account: KiroAccount) => {
      const credits = getKiroCreditsSummary(account);
      const promptLeft = toFiniteNumber(credits.promptCreditsLeft);
      const addOnLeft = toFiniteNumber(credits.addOnCredits);

      if (promptLeft != null) {
        return promptLeft * 1000 + (addOnLeft ?? 0);
      }

      const quotaValues = [account.quota?.hourly_percentage, account.quota?.weekly_percentage].filter(
        (value): value is number => typeof value === 'number',
      );
      if (quotaValues.length > 0) {
        const avgUsed = quotaValues.reduce((sum, value) => sum + value, 0) / quotaValues.length;
        return 100 - avgUsed;
      }

      return (account.last_used || account.created_at || 0) / 1e9;
    };

    return others.reduce((prev, curr) => (getScore(curr) > getScore(prev) ? curr : prev));
  }, [kiroAccounts, kiroCurrent?.id]);

  const cursorRecommended = useMemo(() => {
    if (cursorAccounts.length <= 1) return null;
    const currentId = cursorCurrent?.id;
    const others = cursorAccounts.filter((a) => a.id !== currentId && !isCursorAccountBanned(a));
    if (others.length === 0) return null;

    const getScore = (account: CursorAccount) => {
      const usage = getCursorUsage(account);
      const planLimit = toFiniteNumber(usage.planLimitCents);
      const planUsedRaw = toFiniteNumber(usage.planUsedCents);
      const hasPlanBudget = planLimit != null && planLimit > 0;
      const planUsed = planUsedRaw != null ? Math.max(planUsedRaw, 0) : null;
      const remainingBudget = hasPlanBudget
        ? Math.max((planLimit ?? 0) - (planUsed ?? 0), 0)
        : -1;

      const totalUsedPercent = toFiniteNumber(
        usage.totalPercentUsed ??
        (hasPlanBudget && planUsed != null && planLimit != null && planLimit > 0
          ? (planUsed / planLimit) * 100
          : null),
      );
      const usedPercentList = [
        totalUsedPercent,
        toFiniteNumber(usage.autoPercentUsed),
        toFiniteNumber(usage.apiPercentUsed),
      ].filter((value): value is number => value != null);
      const avgUsedPercent = usedPercentList.length > 0
        ? usedPercentList.reduce((sum, value) => sum + value, 0) / usedPercentList.length
        : 101;

      return {
        hasPlanBudget,
        remainingBudget,
        avgUsedPercent,
        freshness: account.last_used || account.created_at || 0,
      };
    };

    return others.reduce((best, candidate) => {
      const bestScore = getScore(best);
      const candidateScore = getScore(candidate);

      // 优先推荐有明确套餐额度（limit > 0）的账号，避免 0/0 FREE 抢占推荐位。
      if (bestScore.hasPlanBudget !== candidateScore.hasPlanBudget) {
        return candidateScore.hasPlanBudget ? candidate : best;
      }

      // 主排序：按剩余额度（limit - used）降序。
      if (bestScore.remainingBudget !== candidateScore.remainingBudget) {
        return candidateScore.remainingBudget > bestScore.remainingBudget
          ? candidate
          : best;
      }

      // 兜底：同剩余额度时，已用百分比更低优先；再按最近使用时间。
      if (bestScore.avgUsedPercent !== candidateScore.avgUsedPercent) {
        return candidateScore.avgUsedPercent < bestScore.avgUsedPercent
          ? candidate
          : best;
      }

      return candidateScore.freshness > bestScore.freshness ? candidate : best;
    });
  }, [cursorAccounts, cursorCurrent?.id]);

  const grokRecommended = useMemo(() => {
    if (grokAccounts.length <= 1) return null;
    const others = grokAccounts.filter((account) => {
      if (account.id === grokCurrent?.id) return false;
      const usage = getGrokUsage(account);
      return (
        usage.isNormal &&
        !usage.exhausted &&
        usage.totalUsedPercent != null
      );
    });
    if (others.length === 0) return null;
    const score = (account: GrokAccount) => {
      const usage = getGrokUsage(account);
      return {
        remaining: 100 - (usage.totalUsedPercent ?? 100),
        freshness: account.last_used || account.created_at || 0,
      };
    };
    return others.reduce((best, candidate) => {
      const bestScore = score(best);
      const candidateScore = score(candidate);
      if (candidateScore.remaining !== bestScore.remaining) {
        return candidateScore.remaining > bestScore.remaining ? candidate : best;
      }
      return candidateScore.freshness > bestScore.freshness ? candidate : best;
    });
  }, [grokAccounts, grokCurrent?.id]);

  const codebuddyRecommended = useMemo(
    () => getRecommendedCodebuddyAccount(codebuddyAccounts, codebuddyCurrent?.id),
    [codebuddyAccounts, codebuddyCurrent?.id],
  );

  const codebuddyCnRecommended = useMemo(
    () => getRecommendedCodebuddyCnAccount(codebuddyCnAccounts, codebuddyCnCurrent?.id),
    [codebuddyCnAccounts, codebuddyCnCurrent?.id],
  );

  const qoderRecommended = useMemo(
    () => getRecommendedQoderAccount(qoderAccounts, qoderCurrent?.id),
    [qoderAccounts, qoderCurrent?.id],
  );

  const zcodeRecommended = useMemo(
    () => getRecommendedZcodeAccount(zcodeAccounts, zcodeCurrent?.id),
    [zcodeAccounts, zcodeCurrent?.id],
  );

  const qoderCnCurrent = useMemo(
    () => resolveCurrent(qoderCnAccounts, qoderCnCurrentId),
    [qoderCnAccounts, qoderCnCurrentId, resolveCurrent],
  );

  const qoderCnRecommended = useMemo(
    () => getRecommendedQoderAccount(qoderCnAccounts, qoderCnCurrent?.id),
    [qoderCnAccounts, qoderCnCurrent?.id],
  );

  const getTraeCurrentForPlatform = (platformId: TraePlatformId): TraeAccount | null => {
    const currentId = traeCurrentIdsByPlatform[platformId] ?? (platformId === 'trae' ? traeCurrentId : null);
    return resolveCurrent(traeAccountsByPlatform[platformId], currentId);
  };

  const getTraeRecommendedForPlatform = (platformId: TraePlatformId): TraeAccount | null => {
    return pickRecommendedTraeAccount(traeAccountsByPlatform[platformId], getTraeCurrentForPlatform(platformId)?.id);
  };

  const workbuddyRecommended = useMemo(
    () => getRecommendedWorkbuddyAccount(workbuddyAccounts, workbuddyCurrent?.id),
    [workbuddyAccounts, workbuddyCurrent?.id],
  );
  const workbuddyAiCurrent = useMemo(
    () => resolveCurrent(workbuddyAiAccounts, workbuddyAiCurrentId),
    [workbuddyAiAccounts, workbuddyAiCurrentId, resolveCurrent],
  );
  const workbuddyAiRecommended = useMemo(
    () => getRecommendedWorkbuddyAccount(workbuddyAiAccounts, workbuddyAiCurrent?.id),
    [workbuddyAiAccounts, workbuddyAiCurrent?.id],
  );

  const minimaxCodeRecommended = useMemo(() => {
    if (minimaxCodeAccounts.length <= 1) return null;
    const currentId = minimaxCodeCurrent?.id;
    const others = minimaxCodeAccounts.filter((a) => a.id !== currentId);
    if (others.length === 0) return null;

    const getScore = (account: MinimaxCodeAccount) => {
      const groups = getMiniMaxCodeQuotaGroups(
        account,
        t as (key: string, defaultValue?: string) => string,
      );
      const baseResources = groups
        .flatMap((group) => group.items)
        .filter((r) => r.total > 0 || r.remain > 0);

      let avgRemainPercent = -1;
      if (baseResources.length > 0) {
        const totalRemainPercent = baseResources.reduce((sum, r) => {
          const pct = r.remainPercent ?? (r.total > 0 ? Math.max(0, (r.remain / r.total) * 100) : 0);
          return sum + pct;
        }, 0);
        avgRemainPercent = totalRemainPercent / baseResources.length;
      }

      return {
        remaining: avgRemainPercent,
        freshness: account.last_used || account.created_at || 0,
      };
    };

    return others.reduce((best, candidate) => {
      const bestScore = getScore(best);
      const candidateScore = getScore(candidate);
      if (candidateScore.remaining !== bestScore.remaining) {
        return candidateScore.remaining > bestScore.remaining ? candidate : best;
      }
      return candidateScore.freshness > bestScore.freshness ? candidate : best;
    });
  }, [minimaxCodeAccounts, minimaxCodeCurrent?.id, t]);

  const zedRecommended = useMemo(() => {
    if (zedAccounts.length <= 1) return null;
    const currentId = zedCurrent?.id;
    const others = zedAccounts.filter((account) => account.id !== currentId);
    if (others.length === 0) return null;

    return others.reduce((best, candidate) => {
      const bestScore = getZedRecommendationScore(best);
      const candidateScore = getZedRecommendationScore(candidate);
      if (candidateScore.remainingPercent !== bestScore.remainingPercent) {
        return candidateScore.remainingPercent > bestScore.remainingPercent
          ? candidate
          : best;
      }
      return candidateScore.freshness > bestScore.freshness ? candidate : best;
    });
  }, [zedAccounts, zedCurrent?.id]);

  // Render Helpers
  const formatQuotaValue = (value: number) => {
    if (!Number.isFinite(value)) return '0';
    return new Intl.NumberFormat('en-US', { maximumFractionDigits: 2 }).format(Math.max(0, value));
  };

  const buildCodebuddyCategoryQuotaItems = (account: CodebuddyAccount): UnifiedQuotaMetric[] => {
    const groups = getCodebuddyQuotaCategoryGroups(account, (key, defaultValue) => t(key, defaultValue || key));
    return groups
      .filter((group) => group.visible)
      .map((group) => ({
        key: `category_${group.key}`,
        label: `${group.label} (${group.items.length})`,
        percentage: Math.max(0, Math.min(100, group.usedPercent)),
        progressPercent: Math.max(0, Math.min(100, group.usedPercent)),
        quotaClass: group.quotaClass,
        valueText: `${formatQuotaValue(group.used)} / ${formatQuotaValue(group.total)}`,
        used: group.used,
        total: group.total,
        left: group.remain,
        showProgress: true,
      }));
  };

  const renderUnifiedAccountCard = (options: DashboardAccountContent) => (
    <WorkspaceAccountSummary {...options} mask={maskAccountText} expanded={viewingAccounts} />
  );

  const emptyAccount = (...reads: AccountRead[]) => (
    <div className="empty-slot">
      {reads.some(read => !readStates.has(read))
        ? t('common.loading')
        : reads.some(read => readStates.get(read) !== 'ready')
          ? t('dashboard.readUnavailable')
          : t('workspaceUi.noCurrent')}
    </div>
  );

  const renderAgAccountContent = (account: Account | null) => {
    if (!account) return emptyAccount(fetchAgAccounts);

    const presentation = buildAntigravityAccountPresentation(account, agDisplayGroups, t, countdownNowMs);
    return renderUnifiedAccountCard({
      presentation, maxMetrics: 4,
      isSwitching: false,
      onSwitch: () => setLaunchAgAccount(account),
      isRefreshing: refreshing.has(account.id),
      onRefresh: () => handleRefreshAg(account.id),
      onEditTags: () => setTagModalState({ accountId: account.id, platform: 'antigravity', tags: account.tags ?? [] }),
    });
  };

  const linkedSources = useMemo(() => {
    if (!codexAccounts.some(account => acpSource(account))) return null;
    return {
      antigravity: new Map(agAccounts.map(row => [row.id, row])),
      workbuddy: new Map(cliAccounts.map(row => [row.id, row])),
    };
  }, [agAccounts, codexAccounts, cliAccounts]);

  const workspaceCodexPresentation = (account: CodexAccount) => {
    const source = acpSource(account);
    if (source && linkedSources) {
      return linkedPresentation(account, source, linkedSources, t, countdownNowMs, i18n.resolvedLanguage || i18n.language);
    }
    const presentation = buildCodexAccountPresentation(account, t, countdownNowMs);
    if (!isCodexApiKeyAccount(account)) return presentation;
    const { visible, usage } = getCodexBalance(account);
    if (!visible) return { ...presentation, quotaItems: [] };
    if (isCodexNewApiAccount(account)) return presentation;
    return { ...presentation, quotaItems: workspaceProviderQuota(usage?.summary, t) };
  };

  const renderCodexAccountContent = (account: CodexAccount | null) => {
    if (!account) return emptyAccount(fetchCodexAccounts, fetchCodexCurrent);
    const source = acpSource(account);
    if (source && linkedSources) {
      const cli = source.platform === 'workbuddy' ? linkedSources.workbuddy.get(source.sourceId) : undefined;
      const refresh = source.platform === 'antigravity' && linkedSources.antigravity.has(source.sourceId)
        ? () => useAccountStore.getState().refreshQuota(source.sourceId)
        : cli && !cli.needsLogin ? () => refreshCredits(cli) : undefined;
      const actions = accountActions('codex', account.id,
        async () => useCodexPelicanStore.getState().openAccountPreview(account.id), refresh);
      return renderUnifiedAccountCard({
        presentation: workspaceCodexPresentation(account), ...actions,
        isRefreshing: actions.isRefreshing || !!cli?.credits.refreshing, switchLabel: t('instances.actions.start'),
      });
    }
    const actions = accountActions('codex', account.id, switchCodexAccount, useCodexAccountStore.getState().refreshQuota);
    const wakeupResult = wakeupResults.get(account.id);
    const wakeupLabel = wakeupResult ? codexWakeupResultLabel(wakeupResult, t) : undefined;

    const { visible: showBalance, usage: usageState } = getCodexBalance(account);
    if (isCodexApiKeyAccount(account) && !isCodexNewApiAccount(account)) {
      const usageSummary = usageState?.summary;
      const usageFailed = showBalance && (usageState?.error || usageState?.unavailable);
      const usageWarning = usageSummary
        ? t('common.shared.quota.cachedRefreshFailed')
        : t('codex.quotaError.refreshFailedBadge');
      return renderUnifiedAccountCard({
        presentation: workspaceCodexPresentation(account),
        ...actions,
        onRefresh: showBalance ? () => void refreshCodexApiUsage(account, { force: true }) : undefined,
        isRefreshing: actions.isRefreshing || Boolean(usageState?.loading),
        sublineText: [usageFailed ? usageWarning : undefined, wakeupLabel].filter(Boolean).join(' · '),
        showMetrics: showBalance,
      });
    }

    const presentation = buildCodexAccountPresentation(account, t, countdownNowMs);
    const creditCount = resetCreditCount(account.quota);
    return renderUnifiedAccountCard({
      presentation,
      sublineText: wakeupLabel,
      showMetrics: showBalance,
      ...actions,
      onRefresh: showBalance ? actions.onRefresh : undefined,
      switchDisabled: !canSwitchCodexFromCard(account),
      maxMetrics: 4,
      extraContent: !isCodexApiKeyAccount(account) ? (
        <div className="account-mini-reset-credits">
          {!isCodexAgentIdentityAccount(account) && <button type="button" className={`codex-reset-credit-pill ${(creditCount ?? 0) > 0 ? 'is-available' : 'is-unavailable'}`}
            title={account.quota?.reset_credits_available != null && account.quota.reset_credits_available !== creditCount
              ? t('codex.quota.resetCreditReported', { count: account.quota.reset_credits_available }) : undefined}
            onClick={() => { requestCodexResetCreditDetails(account.id); onNavigate('codex'); }}>
            <RotateCw size={13} />{creditCount != null ? t('codex.quota.resetCredits', { count: creditCount }) : t('codex.quota.resetCreditDetailsTitle')}
          </button>}
          <CodexResetCreditExpiry key={account.id} accountId={account.id} quota={account.quota}
            disabled={actions.isRefreshing} onClick={() => { requestCodexResetCreditDetails(account.id); onNavigate('codex'); }} />
        </div>
      ) : undefined,
      onEditTags: () => setTagModalState({ accountId: account.id, platform: 'codex', tags: account.tags || [] }),
    });
  };

  React.useEffect(() => {
    codexCardRefreshTargets.forEach((account) => {
      if (!shouldAutoBackfillDashboardCodexApiUsage(account, getCodexBalance(account).usage)) return;
      void refreshCodexApiUsage(account, { force: false });
    });
  }, [codexCardRefreshTargets, getCodexBalance, refreshCodexApiUsage]);

  const renderClaudeAccountContent = (account: ClaudeAccount | null) => {
    if (!account) return emptyAccount(fetchClaudeAccounts);

    const presentation = buildClaudeAccountPresentation(account, t);
    return renderUnifiedAccountCard({
      presentation,
      ...accountActions('claude_manager', account.id, switchClaudeAccount,
        isClaudeProviderApiKeyAccount(account) ? undefined : async id => {
          await useClaudeAccountStore.getState().refreshToken(id);
          const updated = useClaudeAccountStore.getState().accounts.find(item => item.id === id);
          const error = updated && getClaudeQuotaErrorMessage(updated, t);
          if (error) throw new Error(error);
        }),
      maxMetrics: 3,
      onEditTags: () => setTagModalState({ accountId: account.id, platform: 'claude_manager', tags: account.tags || [] }),
    });
  };

  const renderZedAccountContent = (account: ZedAccount | null) => {
    if (!account) return emptyAccount(fetchZedAccounts);

    const presentation = buildZedAccountPresentation(account, t);
    return renderUnifiedAccountCard({
      presentation,
      ...accountActions('zed', account.id, switchZedAccount, useZedAccountStore.getState().refreshToken),
      onEditTags: () => setTagModalState({ accountId: account.id, platform: 'zed', tags: account.tags || [] }),
    });
  };

  const renderGitHubCopilotAccountContent = (account: GitHubCopilotAccount | null) => {
    if (!account) return emptyAccount(fetchGitHubCopilotAccounts);

    const presentation = buildGitHubCopilotAccountPresentation(account, t);
    return renderUnifiedAccountCard({
      presentation,
      ...accountActions('github-copilot', account.id, switchGitHubCopilotAccount, useGitHubCopilotAccountStore.getState().refreshToken),
      onEditTags: () => setTagModalState({ accountId: account.id, platform: 'github-copilot', tags: account.tags || [] }),
    });
  };

  const renderWindsurfAccountContent = (account: WindsurfAccount | null) => {
    if (!account) return emptyAccount(fetchWindsurfAccounts);

    const presentation = buildWindsurfAccountPresentation(account, t);
    return renderUnifiedAccountCard({
      presentation,
      ...accountActions('windsurf', account.id, switchWindsurfAccount, useWindsurfAccountStore.getState().refreshToken),
      onEditTags: () => setTagModalState({ accountId: account.id, platform: 'windsurf', tags: account.tags || [] }),
    });
  };

  const renderKiroAccountContent = (account: KiroAccount | null) => {
    if (!account) return emptyAccount(fetchKiroAccounts);

    const presentation = buildKiroAccountPresentation(account, t);
    return renderUnifiedAccountCard({
      presentation,
      ...accountActions('kiro', account.id, switchKiroAccount, useKiroAccountStore.getState().refreshToken),
      switchDisabled: presentation.isBanned,
      onEditTags: () => setTagModalState({ accountId: account.id, platform: 'kiro', tags: account.tags || [] }),
    });
  };

  const renderCursorAccountContent = (account: CursorAccount | null) => {
    if (!account) return emptyAccount(fetchCursorAccounts);

    const presentation = buildCursorAccountPresentation(account, t);
    const authIdText = (account.auth_id || '').trim();
    const maskedAuthIdText = authIdText ? maskAccountText(authIdText) : '--';
    return renderUnifiedAccountCard({
      presentation,
      maxMetrics: presentation.quotaItems.length,
      ...accountActions('cursor', account.id, switchCursorAccount, useCursorAccountStore.getState().refreshToken),
      switchDisabled: presentation.isBanned,
      sublineText: `Auth ID: ${maskedAuthIdText}`,
      sublineTitle: `Auth ID: ${maskedAuthIdText}`,
      onEditTags: () => setTagModalState({ accountId: account.id, platform: 'cursor', tags: account.tags || [] }),
    });
  };

  const renderGrokAccountContent = (account: GrokAccount | null) => {
    if (!account) return emptyAccount(fetchGrokAccounts);
    const presentation = buildGrokAccountPresentation(account, t);
    return renderUnifiedAccountCard({
      presentation,
      ...accountActions('grok', account.id, switchGrokAccount, useGrokAccountStore.getState().refreshToken),
      onEditTags: () => setTagModalState({ accountId: account.id, platform: 'grok', tags: account.tags || [] }),
    });
  };

  const renderCodebuddyAccountContent = (account: CodebuddyAccount | null) => {
    if (!account) return emptyAccount(fetchCodebuddyAccounts);

    const presentation = buildCodebuddyAccountPresentation(account, t);
    const mergedQuotaItems = buildCodebuddyCategoryQuotaItems(account);
    return renderUnifiedAccountCard({
      presentation: {
        ...presentation,
        quotaItems: mergedQuotaItems,
      },
      ...accountActions('codebuddy', account.id, switchCodebuddyAccount, useCodebuddyAccountStore.getState().refreshToken),
      onEditTags: () => setTagModalState({ accountId: account.id, platform: 'codebuddy', tags: account.tags || [] }),
    });
  };

  const cliPresentation = (account: CodebuddyCliLogin) =>
    presentCodebuddyCli(account, t, i18n.resolvedLanguage || i18n.language);

  const renderCliAccountContent = (account: CodebuddyCliLogin) => renderUnifiedAccountCard({
    presentation: cliPresentation(account),
    onSwitch: () => setLaunchCliId(account.id),
    switchLabel: t('instances.actions.start'),
    isSwitching: false,
    onRefresh: account.needsLogin ? undefined : () => void refreshCredits(account),
    isRefreshing: account.credits.refreshing,
  });

  const renderCodebuddyCnAccountContent = (account: CodebuddyAccount | null) => {
    if (!account) return emptyAccount(fetchCodebuddyCnAccounts);

    const presentation = buildCodebuddyAccountPresentation(account, t);
    const mergedQuotaItems = buildCodebuddyCategoryQuotaItems(account);
    return renderUnifiedAccountCard({
      presentation: {
        ...presentation,
        quotaItems: mergedQuotaItems,
      },
      ...accountActions('codebuddy_cn', account.id, switchCodebuddyCnAccount, useCodebuddyCnAccountStore.getState().refreshToken),
      onEditTags: () => setTagModalState({ accountId: account.id, platform: 'codebuddy_cn', tags: account.tags || [] }),
    });
  };

  const renderQoderAccountContent = (account: QoderAccount | null) => {
    if (!account) return emptyAccount(fetchQoderAccounts);

    const presentation = buildQoderAccountPresentation(account, t);
    return renderUnifiedAccountCard({
      presentation,
      ...accountActions('qoder', account.id, switchQoderAccount, useQoderAccountStore.getState().refreshToken),
      onEditTags: () => setTagModalState({ accountId: account.id, platform: 'qoder', tags: account.tags || [] }),
    });
  };

  const renderQoderCnAccountContent = (account: QoderAccount | null) => {
    if (!account) return emptyAccount(fetchQoderCnAccounts);

    const presentation = buildQoderAccountPresentation(account, t);
    return renderUnifiedAccountCard({
      presentation,
      ...accountActions('qoder_cn', account.id, switchQoderCnAccount, useQoderCnAccountStore.getState().refreshToken),
      onEditTags: () => setTagModalState({ accountId: account.id, platform: 'qoder_cn', tags: account.tags || [] }),
    });
  };

  const renderZcodeAccountContent = (account: ZcodeAccount | null) => {
    if (!account) return emptyAccount(fetchZcodeAccounts);

    const presentation = buildZcodeAccountPresentation(account, t);
    return renderUnifiedAccountCard({
      presentation,
      ...accountActions('zcode', account.id, switchZcodeAccount, useZcodeAccountStore.getState().refreshToken),
      onEditTags: () => setTagModalState({ accountId: account.id, platform: 'zcode', tags: account.tags || [] }),
    });
  };

  const renderTraeAccountContent = (account: TraeAccount | null, platformId: TraePlatformId = 'trae') => {
    if (!account) return emptyAccount(fetchTraeAccounts);

    const presentation = buildTraeAccountPresentation(account, t);
    return renderUnifiedAccountCard({
      presentation,
      ...accountActions(platformId, account.id, async id => {
        await traeService.injectTraeAccount(id, platformId);
        await useTraeAccountStore.getState().fetchAccounts();
        await refreshTraeCurrentIdsByPlatform();
      }, useTraeAccountStore.getState().refreshToken),
      onEditTags: () => setTagModalState({ accountId: account.id, platform: 'trae', tags: account.tags || [] }),
    });
  };

  const renderWorkbuddyAccountContent = (account: WorkbuddyAccount | null, platformId: 'workbuddy' | 'workbuddy_ai' = 'workbuddy') => {
    if (!account) return emptyAccount(platformId === 'workbuddy_ai' ? fetchWorkbuddyAiAccounts : fetchWorkbuddyAccounts);

    const presentation = buildWorkbuddyAccountPresentation(account, t, false, platformId === 'workbuddy_ai');
    return renderUnifiedAccountCard({
      presentation,
      ...accountActions(platformId, account.id,
        platformId === 'workbuddy_ai' ? useWorkbuddyAiAccountStore.getState().switchAccount : switchWorkbuddyAccount,
        (platformId === 'workbuddy_ai' ? useWorkbuddyAiAccountStore : useWorkbuddyAccountStore).getState().refreshToken),
      onEditTags: () => setTagModalState({ accountId: account.id, platform: platformId, tags: account.tags || [] }),
    });
  };

  const renderMinimaxCodeAccountContent = (account: MinimaxCodeAccount | null) => {
    if (!account) return emptyAccount(fetchMinimaxCodeAccounts);

    const presentation = buildMiniMaxCodeAccountPresentation(account, t);
    return renderUnifiedAccountCard({
      presentation,
      ...accountActions('minimaxcode', account.id, switchMinimaxCodeAccount, useMinimaxCodeAccountStore.getState().refreshToken),
      onEditTags: () => setTagModalState({ accountId: account.id, platform: 'minimaxcode', tags: account.tags || [] }),
    });
  };

  const platformCounts: Record<PlatformId, number> = {
    antigravity: stats.antigravity,
    antigravity_ide: stats.antigravity,
    gemini_desktop: geminiAccountCount,
    codex: stats.codex,
    codex_api_service: 0,
    claude_manager: stats.claude,
    zed: stats.zed,
    'github-copilot': stats.githubCopilot,
    windsurf: stats.windsurf,
    kiro: stats.kiro,
    cursor: stats.cursor,
    grok: stats.grok,
    codebuddy: stats.codebuddy,
    codebuddy_cn: stats.codebuddy_cn,
    codebuddy_cli: stats.codebuddy_cli,
    qoder: stats.qoder,
    qoder_cn: stats.qoder_cn,
    zcode: stats.zcode,
    t3code: stats.t3code,
    orca: 0,
    trae: stats.trae,
    trae_solo: stats.trae_solo,
    trae_cn: stats.trae_cn,
    trae_solo_cn: stats.trae_solo_cn,
    workbuddy: stats.workbuddy,
    workbuddy_ai: workbuddyAiAccounts.length,
    minimaxcode: stats.minimaxcode,
  };

  const renderPlatformCard = (platformId: PlatformId, hideCardButton: React.ReactNode = null) => {
    if (platformId === 'orca') {
      return (
        <OrcaDashboardCard
          key={platformId}
          maskAccountText={maskAccountText}
          hideCardButton={hideCardButton}
          onNavigate={onNavigate}
        />
      );
    }
    if (!isAccountPlatform(platformId)) {
      return null;
    }
    if (platformId === 'gemini_desktop') return <GeminiDashboardCard key={platformId} onNavigate={onNavigate} maskAccountText={maskAccountText} hideCardButton={hideCardButton} />;
    if (platformId === 'antigravity') {
      return (
        <div className="main-card antigravity-card" key={platformId}>
          <div className="main-card-header">
            <div className="header-title">
              <RobotIcon className="" style={{ width: 18, height: 18 }} />
              <h3>{getPlatformLabel(platformId, t)}</h3>
            </div>
            <div className="header-action-group">
              {hideCardButton}
              <button
                className="header-action-btn"
                onClick={handleRefreshAgCard}
                disabled={cardRefreshing.ag}
                title={t('common.refresh', '刷新')}
              >
                <RotateCw size={14} className={cardRefreshing.ag ? 'loading-spinner' : ''} />
                <span>{t('common.refresh', '刷新')}</span>
              </button>
            </div>
          </div>

          <div className="split-content">
            <div className="split-half current-half">
              <span className="half-label"><CheckCircle2 size={12} /> {t('dashboard.current', '当前账户')}</span>
              {renderAgAccountContent(agCurrentAccount)}
            </div>

            <div className="split-divider"></div>

            <div className="split-half recommend-half">
              <span className="half-label"><Sparkles size={12} /> {t('dashboard.recommended', '推荐账号')}</span>
              {agRecommended ? (
                renderAgAccountContent(agRecommended)
              ) : (
                <div className="empty-slot-text">{t('dashboard.noRecommendation', '暂无更好推荐')}</div>
              )}
            </div>
          </div>

          <button className="card-footer-action" onClick={() => onNavigate('overview')}>
            {t('dashboard.viewAllAccounts', '查看所有账号')}
          </button>
        </div>
      );
    }

    if (platformId === 'codex') {
      return (
        <div className="main-card codex-card" key={platformId}>
          <div className="main-card-header">
            <div className="header-title">
              <CodexIcon size={18} />
              <h3>{getPlatformLabel(platformId, t)}</h3>
            </div>
            <div className="header-action-group">
              {hideCardButton}
              <button
                className="header-action-btn"
                onClick={handleRefreshCodexCard}
                disabled={cardRefreshing.codex || !canRefreshCodexCard}
                title={t('common.refresh', '刷新')}
              >
                <RotateCw size={14} className={cardRefreshing.codex ? 'loading-spinner' : ''} />
                <span>{t('common.refresh', '刷新')}</span>
              </button>
            </div>
          </div>

          <div className="split-content">
            <div className="split-half current-half">
              <span className="half-label"><CheckCircle2 size={12} /> {t(codexService?.current ? 'codex.current' : 'dashboard.current')}</span>
              {codexService?.current ? (
                <div className="workspace-codex-service-preview">
                  <strong className="workspace-truncate" title={t('codex.localAccess.title')}>{t('codex.localAccess.title')}</strong>
                  <WorkspaceCodexServiceStatus service={codexService} />
                </div>
              ) : !codexCurrentAccount && codexService && codexService.current === undefined ? (
                <div className="empty-slot">{t(bindingFailed ? 'dashboard.readUnavailable' : 'common.loading')}</div>
              ) : renderCodexAccountContent(codexCurrentAccount)}
            </div>

            <div className="split-divider"></div>

            <div className="split-half recommend-half">
              <span className="half-label"><Sparkles size={12} /> {t('dashboard.recommended', '推荐账号')}</span>
              {codexRecommended ? (
                renderCodexAccountContent(codexRecommended)
              ) : (
                <div className="empty-slot-text">{t('dashboard.noRecommendation', '暂无更好推荐')}</div>
              )}
            </div>
          </div>

          <button className="card-footer-action" onClick={() => onNavigate('codex')}>
            {t('dashboard.viewAllAccounts', '查看所有账号')}
          </button>
        </div>
      );
    }

    if (platformId === 'claude_manager') {
      return (
        <div className="main-card codex-card" key={platformId}>
          <div className="main-card-header">
            <div className="header-title">
              <ClaudeIcon size={18} />
              <h3>{getPlatformLabel(platformId, t)}</h3>
            </div>
            <div className="header-action-group">
              {hideCardButton}
              <button
                className="header-action-btn"
                onClick={handleRefreshClaudeCard}
                disabled={cardRefreshing.claude || claudeCardRefreshIds.length === 0}
                title={t('common.refresh', '刷新')}
              >
                <RotateCw size={14} className={cardRefreshing.claude ? 'loading-spinner' : ''} />
                <span>{t('common.refresh', '刷新')}</span>
              </button>
            </div>
          </div>

          <div className="split-content">
            <div className="split-half current-half">
              <span className="half-label"><CheckCircle2 size={12} /> {t('dashboard.current', '当前账户')}</span>
              {renderClaudeAccountContent(claudeCurrent)}
            </div>

            <div className="split-divider"></div>

            <div className="split-half recommend-half">
              <span className="half-label"><Sparkles size={12} /> {t('dashboard.recommended', '推荐账号')}</span>
              {claudeRecommended ? (
                renderClaudeAccountContent(claudeRecommended)
              ) : (
                <div className="empty-slot-text">{t('dashboard.noRecommendation', '暂无更好推荐')}</div>
              )}
            </div>
          </div>

          <button className="card-footer-action" onClick={() => onNavigate('claude')}>
            {t('dashboard.viewAllAccounts', '查看所有账号')}
          </button>
        </div>
      );
    }

    if (platformId === 'zed') {
      return (
        <div className="main-card codex-card" key={platformId}>
          <div className="main-card-header">
            <div className="header-title">
              {renderPlatformIcon(platformId, 18)}
              <h3>{getPlatformLabel(platformId, t)}</h3>
            </div>
            <div className="header-action-group">
              {hideCardButton}
              <button
                className="header-action-btn"
                onClick={handleRefreshZedCard}
                disabled={cardRefreshing.zed}
                title={t('common.refresh', '刷新')}
              >
                <RotateCw size={14} className={cardRefreshing.zed ? 'loading-spinner' : ''} />
                <span>{t('common.refresh', '刷新')}</span>
              </button>
            </div>
          </div>

          <div className="split-content">
            <div className="split-half current-half">
              <span className="half-label"><CheckCircle2 size={12} /> {t('dashboard.current', '当前账户')}</span>
              {renderZedAccountContent(zedCurrent)}
            </div>

            <div className="split-divider"></div>

            <div className="split-half recommend-half">
              <span className="half-label"><Sparkles size={12} /> {t('dashboard.recommended', '推荐账号')}</span>
              {zedRecommended ? (
                renderZedAccountContent(zedRecommended)
              ) : (
                <div className="empty-slot-text">{t('dashboard.noRecommendation', '暂无更好推荐')}</div>
              )}
            </div>
          </div>

          <button className="card-footer-action" onClick={() => onNavigate('zed')}>
            {t('dashboard.viewAllAccounts', '查看所有账号')}
          </button>
        </div>
      );
    }

    if (platformId === 'github-copilot') {
      return (
        <div className="main-card github-copilot-card" key={platformId}>
          <div className="main-card-header">
            <div className="header-title">
              {renderPlatformIcon('github-copilot', 18)}
              <h3>{getPlatformLabel(platformId, t)}</h3>
            </div>
            <div className="header-action-group">
              {hideCardButton}
              <button
                className="header-action-btn"
                onClick={handleRefreshGitHubCopilotCard}
                disabled={cardRefreshing.githubCopilot}
                title={t('common.refresh', '刷新')}
              >
                <RotateCw size={14} className={cardRefreshing.githubCopilot ? 'loading-spinner' : ''} />
                <span>{t('common.refresh', '刷新')}</span>
              </button>
            </div>
          </div>

          <div className="split-content">
            <div className="split-half current-half">
              <span className="half-label"><CheckCircle2 size={12} /> {t('dashboard.current', '当前账户')}</span>
              {renderGitHubCopilotAccountContent(githubCopilotCurrent)}
            </div>

            <div className="split-divider"></div>

            <div className="split-half recommend-half">
              <span className="half-label"><Sparkles size={12} /> {t('dashboard.recommended', '推荐账号')}</span>
              {githubCopilotRecommended ? (
                renderGitHubCopilotAccountContent(githubCopilotRecommended)
              ) : (
                <div className="empty-slot-text">{t('dashboard.noRecommendation', '暂无更好推荐')}</div>
              )}
            </div>
          </div>

          <button className="card-footer-action" onClick={() => onNavigate('github-copilot')}>
            {t('dashboard.viewAllAccounts', '查看所有账号')}
          </button>
        </div>
      );
    }

    if (platformId === 'windsurf') {
      return (
        <div className="main-card windsurf-card" key={platformId}>
          <div className="main-card-header">
            <div className="header-title">
              <WindsurfIcon className="" style={{ width: 18, height: 18 }} />
              <h3>Windsurf</h3>
            </div>
            <div className="header-action-group">
              {hideCardButton}
              <button
                className="header-action-btn"
                onClick={handleRefreshWindsurfCard}
                disabled={cardRefreshing.windsurf}
                title={t('common.refresh', '刷新')}
              >
                <RotateCw size={14} className={cardRefreshing.windsurf ? 'loading-spinner' : ''} />
                <span>{t('common.refresh', '刷新')}</span>
              </button>
            </div>
          </div>

          <div className="split-content">
            <div className="split-half current-half">
              <span className="half-label"><CheckCircle2 size={12} /> {t('dashboard.current', '当前账户')}</span>
              {renderWindsurfAccountContent(windsurfCurrent)}
            </div>

            <div className="split-divider"></div>

            <div className="split-half recommend-half">
              <span className="half-label"><Sparkles size={12} /> {t('dashboard.recommended', '推荐账号')}</span>
              {windsurfRecommended ? (
                renderWindsurfAccountContent(windsurfRecommended)
              ) : (
                <div className="empty-slot-text">{t('dashboard.noRecommendation', '暂无更好推荐')}</div>
              )}
            </div>
          </div>

          <button className="card-footer-action" onClick={() => onNavigate('windsurf')}>
            {t('dashboard.viewAllAccounts', '查看所有账号')}
          </button>
        </div>
      );
    }

    if (platformId === 'kiro') {
      return (
        <div className="main-card windsurf-card" key={platformId}>
          <div className="main-card-header">
            <div className="header-title">
              <KiroIcon style={{ width: 18, height: 18 }} />
              <h3>Kiro</h3>
            </div>
            <div className="header-action-group">
              {hideCardButton}
              <button
                className="header-action-btn"
                onClick={handleRefreshKiroCard}
                disabled={cardRefreshing.kiro}
                title={t('common.refresh', '刷新')}
              >
                <RotateCw size={14} className={cardRefreshing.kiro ? 'loading-spinner' : ''} />
                <span>{t('common.refresh', '刷新')}</span>
              </button>
            </div>
          </div>

          <div className="split-content">
            <div className="split-half current-half">
              <span className="half-label"><CheckCircle2 size={12} /> {t('dashboard.current', '当前账户')}</span>
              {renderKiroAccountContent(kiroCurrent)}
            </div>

            <div className="split-divider"></div>

            <div className="split-half recommend-half">
              <span className="half-label"><Sparkles size={12} /> {t('dashboard.recommended', '推荐账号')}</span>
              {kiroRecommended ? (
                renderKiroAccountContent(kiroRecommended)
              ) : (
                <div className="empty-slot-text">{t('dashboard.noRecommendation', '暂无更好推荐')}</div>
              )}
            </div>
          </div>

          <button className="card-footer-action" onClick={() => onNavigate('kiro')}>
            {t('dashboard.viewAllAccounts', '查看所有账号')}
          </button>
        </div>
      );
    }

    if (platformId === 'cursor') {
      return (
        <div className="main-card windsurf-card" key={platformId}>
          <div className="main-card-header">
            <div className="header-title">
              <CursorIcon style={{ width: 18, height: 18 }} />
              <h3>Cursor</h3>
            </div>
            <div className="header-action-group">
              {hideCardButton}
              <button
                className="header-action-btn"
                onClick={handleRefreshCursorCard}
                disabled={cardRefreshing.cursor}
                title={t('common.refresh', '刷新')}
              >
                <RotateCw size={14} className={cardRefreshing.cursor ? 'loading-spinner' : ''} />
                <span>{t('common.refresh', '刷新')}</span>
              </button>
            </div>
          </div>

          <div className="split-content">
            <div className="split-half current-half">
              <span className="half-label"><CheckCircle2 size={12} /> {t('dashboard.current', '当前账户')}</span>
              {renderCursorAccountContent(cursorCurrent)}
            </div>

            <div className="split-divider"></div>

            <div className="split-half recommend-half">
              <span className="half-label"><Sparkles size={12} /> {t('dashboard.recommended', '推荐账号')}</span>
              {cursorRecommended ? (
                renderCursorAccountContent(cursorRecommended)
              ) : (
                <div className="empty-slot-text">{t('dashboard.noRecommendation', '暂无更好推荐')}</div>
              )}
            </div>
          </div>

          <button className="card-footer-action" onClick={() => onNavigate('cursor')}>
            {t('dashboard.viewAllAccounts', '查看所有账号')}
          </button>
        </div>
      );
    }

    if (platformId === 'grok') {
      return (
        <div className="main-card windsurf-card" key={platformId}>
          <div className="main-card-header">
            <div className="header-title">
              {renderPlatformIcon('grok', 18)}
              <h3>Grok CLI</h3>
            </div>
            <div className="header-action-group">
              {hideCardButton}
              <button
                className="header-action-btn"
                onClick={handleRefreshGrokCard}
                disabled={cardRefreshing.grok}
                title={t('common.refresh', '刷新')}
              >
                <RotateCw size={14} className={cardRefreshing.grok ? 'loading-spinner' : ''} />
                <span>{t('common.refresh', '刷新')}</span>
              </button>
            </div>
          </div>

          <div className="split-content">
            <div className="split-half current-half">
              <span className="half-label"><CheckCircle2 size={12} /> {t('dashboard.current', '当前账户')}</span>
              {renderGrokAccountContent(grokCurrent)}
            </div>
            <div className="split-divider"></div>
            <div className="split-half recommend-half">
              <span className="half-label"><Sparkles size={12} /> {t('dashboard.recommended', '推荐账号')}</span>
              {grokRecommended ? (
                renderGrokAccountContent(grokRecommended)
              ) : (
                <div className="empty-slot-text">{t('dashboard.noRecommendation', '暂无更好推荐')}</div>
              )}
            </div>
          </div>

          <button className="card-footer-action" onClick={() => onNavigate('grok')}>
            {t('dashboard.viewAllAccounts', '查看所有账号')}
          </button>
        </div>
      );
    }

    if (platformId === 'codebuddy') {
      return (
        <div className="main-card windsurf-card" key={platformId}>
          <div className="main-card-header">
            <div className="header-title">
              <CodebuddyIcon style={{ width: 18, height: 18 }} />
              <h3>{getPlatformLabel(platformId, t)}</h3>
            </div>
            <div className="header-action-group">
              {hideCardButton}
              <button
                className="header-action-btn"
                onClick={handleRefreshCodebuddyCard}
                disabled={cardRefreshing.codebuddy}
                title={t('common.refresh', '刷新')}
              >
                <RotateCw size={14} className={cardRefreshing.codebuddy ? 'loading-spinner' : ''} />
                <span>{t('common.refresh', '刷新')}</span>
              </button>
            </div>
          </div>

          <div className="split-content">
            <div className="split-half current-half">
              <span className="half-label"><CheckCircle2 size={12} /> {t('dashboard.current', '当前账户')}</span>
              {renderCodebuddyAccountContent(codebuddyCurrent)}
            </div>

            <div className="split-divider"></div>

            <div className="split-half recommend-half">
              <span className="half-label"><Sparkles size={12} /> {t('dashboard.recommended', '推荐账号')}</span>
              {codebuddyRecommended ? (
                renderCodebuddyAccountContent(codebuddyRecommended)
              ) : (
                <div className="empty-slot-text">{t('dashboard.noRecommendation', '暂无更好推荐')}</div>
              )}
            </div>
          </div>

          <button className="card-footer-action" onClick={() => onNavigate('codebuddy')}>
            {t('dashboard.viewAllAccounts', '查看所有账号')}
          </button>
        </div>
      );
    }

    if (platformId === 'codebuddy_cli') {
      return (
        <div className="main-card windsurf-card" key={platformId}>
          <div className="main-card-header">
            <div className="header-title">
              <CodebuddyIcon style={{ width: 18, height: 18 }} />
              <h3>{getPlatformLabel(platformId, t)}</h3>
            </div>
            <div className="header-action-group">{hideCardButton}</div>
          </div>
          <div className="split-content">
            {cliAccounts.length ? cliAccounts.slice(0, 2).map(account => (
              <div key={account.id} className="split-half">{renderCliAccountContent(account)}</div>
            )) : emptyAccount(fetchCodebuddyCliAccounts)}
          </div>
          <button className="card-footer-action" onClick={() => onNavigate('codebuddy-cli')}>
            {t('dashboard.viewAllAccounts')}
          </button>
        </div>
      );
    }

    if (platformId === 'codebuddy_cn') {
      return (
        <div className="main-card windsurf-card" key={platformId}>
          <div className="main-card-header">
            <div className="header-title">
              <CodebuddyIcon style={{ width: 18, height: 18 }} />
              <h3>{getPlatformLabel(platformId, t)}</h3>
            </div>
            <div className="header-action-group">
              {hideCardButton}
              <button
                className="header-action-btn"
                onClick={handleRefreshCodebuddyCnCard}
                disabled={cardRefreshing.codebuddyCn}
                title={t('common.refresh', '刷新')}
              >
                <RotateCw size={14} className={cardRefreshing.codebuddyCn ? 'loading-spinner' : ''} />
                <span>{t('common.refresh', '刷新')}</span>
              </button>
            </div>
          </div>

          <div className="split-content">
            <div className="split-half current-half">
              <span className="half-label"><CheckCircle2 size={12} /> {t('dashboard.current', '当前账户')}</span>
              {renderCodebuddyCnAccountContent(codebuddyCnCurrent)}
            </div>

            <div className="split-divider"></div>

            <div className="split-half recommend-half">
              <span className="half-label"><Sparkles size={12} /> {t('dashboard.recommended', '推荐账号')}</span>
              {codebuddyCnRecommended ? (
                renderCodebuddyCnAccountContent(codebuddyCnRecommended)
              ) : (
                <div className="empty-slot-text">{t('dashboard.noRecommendation', '暂无更好推荐')}</div>
              )}
            </div>
          </div>

          <button className="card-footer-action" onClick={() => onNavigate('codebuddy-cn')}>
            {t('dashboard.viewAllAccounts', '查看所有账号')}
          </button>
        </div>
      );
    }

    if (platformId === 'qoder') {
      return (
        <div className="main-card windsurf-card" key={platformId}>
          <div className="main-card-header">
            <div className="header-title">
              {renderPlatformIcon('qoder', 18)}
              <h3>{getPlatformLabel(platformId, t)}</h3>
            </div>
            <div className="header-action-group">
              {hideCardButton}
              <button
                className="header-action-btn"
                onClick={handleRefreshQoderCard}
                disabled={cardRefreshing.qoder}
                title={t('common.refresh', '刷新')}
              >
                <RotateCw size={14} className={cardRefreshing.qoder ? 'loading-spinner' : ''} />
                <span>{t('common.refresh', '刷新')}</span>
              </button>
            </div>
          </div>

          <div className="split-content">
            <div className="split-half current-half">
              <span className="half-label"><CheckCircle2 size={12} /> {t('dashboard.current', '当前账户')}</span>
              {renderQoderAccountContent(qoderCurrent)}
            </div>

            <div className="split-divider"></div>

            <div className="split-half recommend-half">
              <span className="half-label"><Sparkles size={12} /> {t('dashboard.recommended', '推荐账号')}</span>
              {qoderRecommended ? (
                renderQoderAccountContent(qoderRecommended)
              ) : (
                <div className="empty-slot-text">{t('dashboard.noRecommendation', '暂无更好推荐')}</div>
              )}
            </div>
          </div>

          <button className="card-footer-action" onClick={() => onNavigate('qoder')}>
            {t('dashboard.viewAllAccounts', '查看所有账号')}
          </button>
        </div>
      );
    }

    if (platformId === 'qoder_cn') {
      return (
        <div className="main-card windsurf-card" key={platformId}>
          <div className="main-card-header">
            <div className="header-title">
              {renderPlatformIcon('qoder_cn', 18)}
              <h3>{getPlatformLabel(platformId, t)}</h3>
            </div>
            <div className="header-action-group">
              {hideCardButton}
              <button
                className="header-action-btn"
                onClick={handleRefreshQoderCnCard}
                disabled={cardRefreshing.qoderCn}
                title={t('common.refresh', '刷新')}
              >
                <RotateCw size={14} className={cardRefreshing.qoderCn ? 'loading-spinner' : ''} />
                <span>{t('common.refresh', '刷新')}</span>
              </button>
            </div>
          </div>

          <div className="split-content">
            <div className="split-half current-half">
              <span className="half-label"><CheckCircle2 size={12} /> {t('dashboard.current', '当前账户')}</span>
              {renderQoderCnAccountContent(qoderCnCurrent)}
            </div>

            <div className="split-divider"></div>

            <div className="split-half recommend-half">
              <span className="half-label"><Sparkles size={12} /> {t('dashboard.recommended', '推荐账号')}</span>
              {qoderCnRecommended ? (
                renderQoderCnAccountContent(qoderCnRecommended)
              ) : (
                <div className="empty-slot-text">{t('dashboard.noRecommendation', '暂无更好推荐')}</div>
              )}
            </div>
          </div>

          <button className="card-footer-action" onClick={() => onNavigate('qoder-cn')}>
            {t('dashboard.viewAllAccounts', '查看所有账号')}
          </button>
        </div>
      );
    }

    if (platformId === 'zcode') {
      return (
        <div className="main-card windsurf-card" key={platformId}>
          <div className="main-card-header">
            <div className="header-title">
              <ZcodeIcon size={18} />
              <h3>{getPlatformLabel(platformId, t)}</h3>
            </div>
            <div className="header-action-group">
              {hideCardButton}
              <button
                className="header-action-btn"
                onClick={handleRefreshZcodeCard}
                disabled={cardRefreshing.zcode}
                title={t('common.refresh', '刷新')}
              >
                <RotateCw size={14} className={cardRefreshing.zcode ? 'loading-spinner' : ''} />
                <span>{t('common.refresh', '刷新')}</span>
              </button>
            </div>
          </div>

          <div className="split-content">
            <div className="split-half current-half">
              <span className="half-label"><CheckCircle2 size={12} /> {t('dashboard.current', '当前账户')}</span>
              {renderZcodeAccountContent(zcodeCurrent)}
            </div>

            <div className="split-divider"></div>

            <div className="split-half recommend-half">
              <span className="half-label"><Sparkles size={12} /> {t('dashboard.recommended', '推荐账号')}</span>
              {zcodeRecommended ? (
                renderZcodeAccountContent(zcodeRecommended)
              ) : (
                <div className="empty-slot-text">{t('dashboard.noRecommendation', '暂无更好推荐')}</div>
              )}
            </div>
          </div>

          <button className="card-footer-action" onClick={() => onNavigate('zcode')}>
            {t('dashboard.viewAllAccounts', '查看所有账号')}
          </button>
        </div>
      );
    }

    if (platformId === 't3code') {
      return (
        <T3codeDashboardCard
          key={platformId}
          maskAccountText={maskAccountText}
          hideCardButton={hideCardButton}
          onNavigate={onNavigate}
        />
      );
    }

    if (isTraeSuitePlatform(platformId)) {
      const traePlatformId = platformId as TraePlatformId;
      const current = getTraeCurrentForPlatform(traePlatformId);
      const recommended = getTraeRecommendedForPlatform(traePlatformId);

      return (
        <div className="main-card windsurf-card" key={platformId}>
          <div className="main-card-header">
            <div className="header-title">
              {renderPlatformIcon(platformId, 18)}
              <h3>{getPlatformLabel(platformId, t)}</h3>
            </div>
            <div className="header-action-group">
              {hideCardButton}
              <button
                className="header-action-btn"
                onClick={() => handleRefreshTraeCard(traePlatformId)}
                disabled={cardRefreshing[traePlatformId]}
                title={t('common.refresh', '刷新')}
              >
                <RotateCw size={14} className={cardRefreshing[traePlatformId] ? 'loading-spinner' : ''} />
                <span>{t('common.refresh', '刷新')}</span>
              </button>
            </div>
          </div>

          <div className="split-content">
            <div className="split-half current-half">
              <span className="half-label"><CheckCircle2 size={12} /> {t('dashboard.current', '当前账户')}</span>
              {renderTraeAccountContent(current, traePlatformId)}
            </div>

            <div className="split-divider"></div>

            <div className="split-half recommend-half">
              <span className="half-label"><Sparkles size={12} /> {t('dashboard.recommended', '推荐账号')}</span>
              {recommended ? (
                renderTraeAccountContent(recommended, traePlatformId)
              ) : (
                <div className="empty-slot-text">{t('dashboard.noRecommendation', '暂无更好推荐')}</div>
              )}
            </div>
          </div>

          <button className="card-footer-action" onClick={() => navigateToPlatform(platformId)}>
            {t('dashboard.viewAllAccounts', '查看所有账号')}
          </button>
        </div>
      );
    }

    if (platformId === 'workbuddy' || platformId === 'workbuddy_ai') {
      const workbuddyCollapsed = dashboardCardCollapse[platformId];
      const current = platformId === 'workbuddy_ai' ? workbuddyAiCurrent : workbuddyCurrent;
      const recommended = platformId === 'workbuddy_ai' ? workbuddyAiRecommended : workbuddyRecommended;
      return (
        <div
          className={`main-card windsurf-card${workbuddyCollapsed ? ' main-card-collapsed' : ''}`}
          key={platformId}
        >
          <div className="main-card-header">
            <div className="header-title">
              <WorkbuddyIcon style={{ width: 18, height: 18 }} />
              <h3>{getPlatformLabel(platformId, t)}</h3>
            </div>
            <div className="header-action-group">
              {hideCardButton}
              <button
                className="header-action-btn"
                onClick={() => handleRefreshWorkbuddyCard(platformId)}
                disabled={cardRefreshing[platformId]}
                title={t('common.refresh', '刷新')}
              >
                <RotateCw size={14} className={cardRefreshing[platformId] ? 'loading-spinner' : ''} />
                <span>{t('common.refresh', '刷新')}</span>
              </button>
              <button
                className="header-action-btn header-collapse-btn"
                onClick={() => toggleDashboardCardCollapse(platformId)}
                aria-expanded={!workbuddyCollapsed}
                title={workbuddyCollapsed ? t('common.expand', '展开') : t('common.collapse', '收起')}
                aria-label={workbuddyCollapsed ? t('common.expand', '展开') : t('common.collapse', '收起')}
              >
                <ChevronDown size={14} className={`collapse-arrow ${workbuddyCollapsed ? 'collapsed' : ''}`} />
              </button>
            </div>
          </div>

          <div className="split-content">
            <div className="split-half current-half">
              <span className="half-label"><CheckCircle2 size={12} /> {t('dashboard.current', '当前账户')}</span>
              {renderWorkbuddyAccountContent(current, platformId)}
            </div>

            <div className="split-divider"></div>

            <div className="split-half recommend-half">
              <span className="half-label"><Sparkles size={12} /> {t('dashboard.recommended', '推荐账号')}</span>
              {recommended ? (
                renderWorkbuddyAccountContent(recommended, platformId)
              ) : (
                <div className="empty-slot-text">{t('dashboard.noRecommendation', '暂无更好推荐')}</div>
              )}
            </div>
          </div>

          <button className="card-footer-action" onClick={() => navigateToPlatform(platformId)}>
            {t('dashboard.viewAllAccounts', '查看所有账号')}
          </button>
        </div>
      );
    }

    if (platformId === 'minimaxcode') {
      const minimaxCodeCollapsed = dashboardCardCollapse.minimaxcode;
      return (
        <div
          className={`main-card windsurf-card${minimaxCodeCollapsed ? ' main-card-collapsed' : ''}`}
          key={platformId}
        >
          <div className="main-card-header">
            <div className="header-title">
              <MinimaxCodeIcon style={{ width: 18, height: 18 }} />
              <h3>{getPlatformLabel(platformId, t)}</h3>
            </div>
            <div className="header-action-group">
              {hideCardButton}
              <button
                className="header-action-btn"
                onClick={handleRefreshMinimaxCodeCard}
                disabled={cardRefreshing.minimaxcode}
                title={t('common.refresh', '刷新')}
              >
                <RotateCw size={14} className={cardRefreshing.minimaxcode ? 'loading-spinner' : ''} />
                <span>{t('common.refresh', '刷新')}</span>
              </button>
              <button
                className="header-action-btn header-collapse-btn"
                onClick={() => toggleDashboardCardCollapse('minimaxcode')}
                aria-expanded={!minimaxCodeCollapsed}
                title={minimaxCodeCollapsed ? t('common.expand', '展开') : t('common.collapse', '收起')}
                aria-label={minimaxCodeCollapsed ? t('common.expand', '展开') : t('common.collapse', '收起')}
              >
                <ChevronDown size={14} className={`collapse-arrow ${minimaxCodeCollapsed ? 'collapsed' : ''}`} />
              </button>
            </div>
          </div>

          <div className="split-content">
            <div className="split-half current-half">
              <span className="half-label"><CheckCircle2 size={12} /> {t('dashboard.current', '当前账户')}</span>
              {renderMinimaxCodeAccountContent(minimaxCodeCurrent)}
            </div>

            <div className="split-divider"></div>

            <div className="split-half recommend-half">
              <span className="half-label"><Sparkles size={12} /> {t('dashboard.recommended', '推荐账号')}</span>
              {minimaxCodeRecommended ? (
                renderMinimaxCodeAccountContent(minimaxCodeRecommended)
              ) : (
                <div className="empty-slot-text">{t('dashboard.noRecommendation', '暂无更好推荐')}</div>
              )}
            </div>
          </div>

          <button className="card-footer-action" onClick={() => onNavigate('minimaxcode')}>
            {t('dashboard.viewAllAccounts', '查看所有账号')}
          </button>
        </div>
      );
    }

    // Generic fallback for any unknown/future platform
    return (
      <div className="main-card windsurf-card" key={platformId}>
        <div className="main-card-header">
          <div className="header-title">
            {renderPlatformIcon(platformId, 18)}
            <h3>{getPlatformLabel(platformId, t)}</h3>
          </div>
          <div className="header-action-group">
            {hideCardButton}
          </div>
        </div>

        <div className="split-content">
          <div className="split-half current-half">
            <span className="half-label"><CheckCircle2 size={12} /> {t('dashboard.current', '当前账户')}</span>
            <div className="empty-slot-text">{t('dashboard.noData', '暂无数据')}</div>
          </div>

          <div className="split-divider"></div>

          <div className="split-half recommend-half">
            <span className="half-label"><Sparkles size={12} /> {t('dashboard.recommended', '推荐账号')}</span>
            <div className="empty-slot-text">{t('dashboard.noRecommendation', '暂无更好推荐')}</div>
          </div>
        </div>

        <button className="card-footer-action" onClick={() => navigateToPlatform(platformId)}>
          {t('dashboard.viewAllAccounts', '查看所有账号')}
        </button>
      </div>
    );
  };

  const antigravityPlatform = remoteHiddenPlatformSet.has('antigravity') ? 'antigravity_ide' : 'antigravity';
  const allAccountCards = viewingAccounts ? [
    ...accountRows(antigravityPlatform, agAccounts, renderAgAccountContent, {
      current: agCurrentId, recommended: agRecommended,
      issue: account => {
        const action = antigravityAuthAction(account);
        if (action) return action === 'verify' ? 'verification' : 'authorization';
        if (account.disabled || account.quota?.is_forbidden) return 'restricted';
        if (account.quota?.quota_data_stale) return 'quotaError';
      },
      present: account => buildAntigravityAccountPresentation(account, agDisplayGroups, t, countdownNowMs),
    }),
    ...accountRows('codex', codexAccounts, renderCodexAccountContent, {
      current: codexCurrentId, recommended: codexRecommended,
      name: account => acpSource(account) ? workspaceCodexPresentation(account).displayName
        : getCodexAccountAlias(account) || resolveCodexAccountDisplayName(account, t('common.apiKeyAccount')),
      issue: account => {
        if (isCodexPendingOAuthAccount(account) || account.requires_reauth) return 'authorization';
        if (codexApiUsageMap[account.id]?.error && isCodexApiKeyAccount(account)) {
          const { visible, usage } = getCodexBalance(account);
          if (visible && usage?.error) return 'quotaError';
        }
      },
      present: workspaceCodexPresentation,
    }),
    ...accountRows('gemini_desktop', geminiAccounts, account =>
      <GeminiDashboardAccountContent account={account} maskAccountText={maskAccountText} />, {
      current: geminiCurrentId, name: getGeminiAccountIdentity,
      recommended: recommendedGeminiAccount(geminiAccounts, geminiCurrentId, geminiUsage),
      issue: account => account.usage?.status === 'auth_required' ? 'authorization'
        : account.usage?.status === 'error' ? 'quotaError' : undefined,
      present: account => presentGeminiAccount(account, t, i18n.resolvedLanguage ?? i18n.language, geminiUsage[account.id]),
    }),
    ...accountRows('claude_manager', claudeAccounts, renderClaudeAccountContent, {
      current: claudeCurrentId, recommended: claudeRecommended, name: getClaudeAccountDisplayEmail,
      issue: account => isClaudeSessionInvalid(account) ? 'authorization' : undefined,
      present: account => buildClaudeAccountPresentation(account, t),
    }),
    ...accountRows('zed', zedAccounts, renderZedAccountContent, {
      current: zedCurrentId, recommended: zedRecommended, name: getZedAccountDisplayEmail,
      present: account => buildZedAccountPresentation(account, t),
    }),
    ...accountRows('github-copilot', githubCopilotAccounts, renderGitHubCopilotAccountContent, {
      current: githubCopilotCurrentId, recommended: githubCopilotRecommended,
      name: account => account.github_email || account.github_login,
      present: account => buildGitHubCopilotAccountPresentation(account, t),
    }),
    ...accountRows('windsurf', windsurfAccounts, renderWindsurfAccountContent, {
      current: windsurfCurrentId, recommended: windsurfRecommended, name: getWindsurfAccountDisplayEmail,
      present: account => buildWindsurfAccountPresentation(account, t),
    }),
    ...accountRows('kiro', kiroAccounts, renderKiroAccountContent, {
      current: kiroCurrentId, recommended: kiroRecommended, name: getKiroAccountDisplayEmail,
      issue: account => isKiroAccountBanned(account) ? 'restricted' : undefined,
      present: account => buildKiroAccountPresentation(account, t),
    }),
    ...accountRows('cursor', cursorAccounts, renderCursorAccountContent, {
      current: cursorCurrentId, recommended: cursorRecommended, name: getCursorAccountDisplayEmail,
      issue: account => isCursorAccountBanned(account) ? 'restricted' : undefined,
      present: account => buildCursorAccountPresentation(account, t),
    }),
    ...accountRows('grok', grokAccounts, renderGrokAccountContent, {
      current: grokCurrentId, recommended: grokRecommended, name: getGrokAccountDisplayEmail,
      present: account => buildGrokAccountPresentation(account, t),
    }),
    ...accountRows('codebuddy', codebuddyAccounts, renderCodebuddyAccountContent, {
      current: codebuddyCurrentId, recommended: codebuddyRecommended, name: getCodebuddyAccountDisplayEmail,
      present: account => ({ ...buildCodebuddyAccountPresentation(account, t), quotaItems: buildCodebuddyCategoryQuotaItems(account) }),
    }),
    ...accountRows('codebuddy_cli', cliAccounts, renderCliAccountContent, {
      current: null, present: cliPresentation,
      issue: account => account.needsLogin ? 'authorization' : account.credits.error ? 'quotaError' : undefined,
    }),
    ...accountRows('codebuddy_cn', codebuddyCnAccounts, renderCodebuddyCnAccountContent, {
      current: codebuddyCnCurrentId, recommended: codebuddyCnRecommended, name: getCodebuddyAccountDisplayEmail,
      present: account => ({ ...buildCodebuddyAccountPresentation(account, t), quotaItems: buildCodebuddyCategoryQuotaItems(account) }),
    }),
    ...accountRows('qoder', qoderAccounts, renderQoderAccountContent, {
      current: qoderCurrentId, recommended: qoderRecommended, name: getQoderAccountDisplayEmail,
      present: account => buildQoderAccountPresentation(account, t),
    }),
    ...accountRows('qoder_cn', qoderCnAccounts, renderQoderCnAccountContent, {
      current: qoderCnCurrentId, recommended: qoderCnRecommended, name: getQoderAccountDisplayEmail,
      present: account => buildQoderAccountPresentation(account, t),
    }),
    ...accountRows('zcode', zcodeAccounts, renderZcodeAccountContent, {
      current: zcodeCurrentId, recommended: zcodeRecommended, name: getZcodeAccountDisplayEmail,
      present: account => buildZcodeAccountPresentation(account, t),
    }),
    ...(accountRows('t3code', t3codeAccounts, account => {
      const store = useT3codeAccountStore.getState();
      return renderUnifiedAccountCard({
        presentation: buildT3codeAccountPresentation(account, t),
        ...accountActions('t3code', account.id, store.switchAccount, store.refreshToken),
        onEditTags: () => setTagModalState({ accountId: account.id, platform: 't3code', tags: account.tags ?? [] }),
      });
    }, {
      current: t3codeCurrentId,
      recommended: getRecommendedT3codeAccount(t3codeAccounts, t3codeCurrentId),
      present: account => buildT3codeAccountPresentation(account, t),
    })),
    ...TRAE_SUITE_DASHBOARD_PLATFORM_IDS.flatMap(platformId =>
      accountRows(platformId, traeAccountsByPlatform[platformId], account => renderTraeAccountContent(account, platformId), {
        current: traeCurrentIdsByPlatform[platformId] ?? (platformId === 'trae' ? traeCurrentId : null),
        recommended: getTraeRecommendedForPlatform(platformId), name: getTraeAccountDisplayName,
        present: account => buildTraeAccountPresentation(account, t),
      })),
    ...accountRows('workbuddy', workbuddyAccounts, renderWorkbuddyAccountContent, {
      current: workbuddyCurrentId, recommended: workbuddyRecommended, name: getWorkbuddyAccountDisplayEmail,
      issue: account => workbuddyNeedsReauthorization(account) ? 'authorization' : undefined,
      present: account => buildWorkbuddyAccountPresentation(account, t),
    }),
    ...accountRows('workbuddy_ai', workbuddyAiAccounts, account => renderWorkbuddyAccountContent(account, 'workbuddy_ai'), {
      current: workbuddyAiCurrentId, recommended: workbuddyAiRecommended, name: getWorkbuddyAccountDisplayEmail,
      present: account => buildWorkbuddyAccountPresentation(account, t, false, true),
    }),
    ...accountRows('minimaxcode', minimaxCodeAccounts, renderMinimaxCodeAccountContent, {
      current: minimaxCodeCurrentId, recommended: minimaxCodeRecommended, name: getMinimaxCodeAccountDisplayEmail,
      present: account => buildMiniMaxCodeAccountPresentation(account, t),
    }),
  ].filter(account => !remoteHiddenPlatformSet.has(account.platformId) && isPlatformAvailable(account.platformId)) : [];

  const actionMessage = dashboardActionMessage && (workspaceMessage(dashboardActionMessage.text, maskAccountText));
  const launchBadge = launchAgAccount ? getPlatformPlanBadge('antigravity', launchAgAccount, t) : null;
  return (
    <main className="main-content dashboard-page workspace-home">

      {dashboardActionMessage && (
        <div className={`action-message ${dashboardActionMessage.tone ?? ''}`} role={dashboardActionMessage.tone ? 'alert' : 'status'}>
          <span className="action-message-text" title={actionMessage ?? undefined}>{actionMessage}</span>
          <button
            type="button"
            className="action-message-close"
            onClick={() => setDashboardActionMessage(null)}
            aria-label={t('common.close', '关闭')}
          >
            <X size={14} />
          </button>
        </div>
      )}

      {unavailablePlatforms.length > 0 && (
        <div className="dashboard-read-status" role="status">
          {(['failed', 'timeout', 'waiting'] as const).map(state => {
            const platforms = new Set(unavailable.filter(([, read]) => readStates.get(read) === state)
              .map(([id]) => getPlatformLabel(scopedPlatform || id, t)));
            if (state === 'failed' && bindingFailed) platforms.add(t('codex.apiService.navTitle'));
            if (!platforms.size) return null;
            const names = [...platforms].join(', ');
            const label = state === 'failed' ? t('dashboard.readFailed', { names })
              : state === 'timeout' ? t('dashboard.readSlow', { names }) : t('dashboard.readWaiting', { names });
            return <span key={state} title={label}>{label}</span>;
          })}
          {(bindingFailed || unavailable.some(([, read]) => readStates.get(read) === 'failed')) &&
            <button type="button" className="btn btn-sm btn-secondary" onClick={retryReads}>{t('common.retry')}</button>}
        </div>
      )}

      <WorkspaceHome
          accounts={allAccountCards}
          totalAccounts={stats.total}
          codexService={codexService}
          platformCounts={platformCounts}
          pending={pendingPlatforms}
          unavailable={unavailablePlatforms}
          privacy={privacyModeEnabled}
          mask={maskAccountText}
          onNavigate={onNavigate}
          onOpenLayout={onOpenPlatformLayout}
          renderPlatform={renderPlatformCard}
          relayVisible={apiRelayDashboardEnabled}
      />

      {launchCli && <CodebuddyCliLauncher key={launchCli.id} account={launchCli} mask={maskAccountText}
        onOpenT3={onOpenT3} onClose={() => setLaunchCliId(undefined)} />}

      {launchAgAccount && <AntigravityLaunchDialog
        key={launchAgAccount.id}
        accountId={launchAgAccount.id}
        initialClient={antigravityRuntimeTarget}
        desktopGrantedScopes={launchAgAccount.token.granted_scopes}
        account={{ label: maskAccountText(launchAgAccount.email), badge: launchBadge &&
          <span className={platformPlanBadgeClasses('antigravity', launchBadge.className)} title={launchBadge.title}>{launchBadge.label}</span> }}
        onClose={() => setLaunchAgAccount(null)}
        primaryLabel={() => t('antigravityLaunch.switchAndLaunch')}
        onLaunch={async (client, options) => {
          if (client === 'cli') await antigravityLaunchService.switchAntigravityCli(launchAgAccount.id, true, options);
          else await switchAgAccount(launchAgAccount.id, client, true, true);
          void useAccountStore.getState().fetchAccounts();
        }}
        onSwitchOnly={async (client) => {
          if (client === 'cli') await antigravityLaunchService.switchAntigravityCli(launchAgAccount.id, false);
          else await switchAgAccount(launchAgAccount.id, client, false, true);
          void useAccountStore.getState().fetchAccounts();
        }}
        onPrepareCopy={async () => { await antigravityLaunchService.switchAntigravityCli(launchAgAccount.id, false); }}
        onSyncT3Code={async () => {
          await antigravityLaunchService.syncAntigravityT3CodeAccount(launchAgAccount.id);
        }}
      />}

      {tagModalState && (
        <TagEditModal
          isOpen={true}
          onClose={() => setTagModalState(null)}
          initialTags={tagModalState.tags}
          availableTags={dashboardAvailableTags}
          onSave={handleSaveTags}
        />
      )}

    </main>
  );
}
