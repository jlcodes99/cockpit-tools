import { useCodexLocalAccessPortRecovery } from "../components/codex/CodexLocalAccessPortRecovery";
import { subscribeCodexAccountAliases } from "../utils/codexAccountAlias";
import { summarizeAccountPoolHealth } from "../components/codex/codexLocalAccessModalModel";
import { reuseCodexServiceJoin } from "../utils/codexServiceJoin";
import { listChatGptPlanAccounts, chatGptPlanErrorKey } from "../services/chatgptPlanService";
import { isCodexChatgptPlanAccount } from "../types/codex";
import { canChooseCodexServiceAuthorization } from "../utils/codexAccountServiceNavigation";
import { chatGptPlanSourceMemberIds } from "../utils/chatgptPlanOverview";
import { getCodexAccountQuotaError } from "../utils/codexProxyRuntimeError";
import { summarizeCodexInstanceGateways } from "../utils/codexInstanceGatewaySummary";
import { useState, useEffect, useMemo, useCallback } from "react";
import { DiagnosticDialog, DiagnosticStatus, DiagnosticText } from "../components/DiagnosticDialog";
import { RefreshCw, CircleAlert, Info, Link2 } from "lucide-react";
import * as codexService from "../services/codexService";
import { refreshWorkbuddyToken } from "../services/workbuddyService";
import { useAccountStore } from "../stores/useAccountStore";
import { useWorkbuddyAccountStore } from "../stores/useWorkbuddyAccountStore";
import { refreshCodexApiServiceQuotas } from "../utils/codexApiServiceQuotaRefresh";
import * as codexLocalAccessService from "../services/codexLocalAccessService";
import { formatAcpCodexError } from "../services/acpCodexService";
import { presentWindowsOperationError } from "../utils/windowsOperationDialog";
import { setCodexGroupAccounts, deleteCodexGroup, removeAccountsFromCodexGroup } from "../services/codexAccountGroupService";
import { formatCodexLoginProvider, getCodexAuthMetadata, getCodexPlanFilterKey, getCodexSubscriptionPresentationForAccount, isCodexApiKeyAccount, isCodexTeamLikePlan, type CodexQuotaErrorInfo } from "../types/codex";
import { canAddCodexAccountToLocalAccess } from "../utils/codexLocalAccessAccounts";
import { antigravityMemberError } from "../utils/antigravityApiServiceAccounts";
import { acpRuntimeIssue, configureAcpRuntime } from "../utils/acpRuntime";
import { useCodexApiServiceAccounts } from "../hooks/useCodexApiServiceAccounts";
import { useCodexAccountOverviewMemberView } from "../hooks/useCodexAccountOverviewMemberView";
import { saveCodexApiServiceMembers, type CodexApiServiceMemberOptions } from "../utils/codexApiServiceMemberSelection";
import { extractCodexQuotaErrorCode, extractCodexQuotaErrorStatusCode, isVerboseCodexQuotaErrorMessage, summarizeCodexQuotaErrorMessage } from "../utils/codexQuotaError";
import { buildCodexAccountPresentation } from "../presentation/platformAccountPresentation";
import { useStaticCountdownNow } from "../hooks/useStaticCountdownNow";
import { collectCodexResetTargetMs } from "../utils/staticCountdownClock";
import { withCodexRemotePresentation } from '../utils/codexRemotePresentation';
import { isCodexIdTokenReauthReason } from "../utils/codexSwitchAuthFailure";
import { CODEX_PLAN_BADGE_STYLE_CHANGED_EVENT, getCodexPlanBadgeStyle, type CodexPlanBadgeStyle } from "../utils/codexPreferences";
import { invoke } from "@tauri-apps/api/core";
import { confirm as confirmDialog } from "@tauri-apps/plugin-dialog";
import { DEFAULT_CODEX_INSTANCE_ID, type CodexLaunchPreviewLaunchOptions } from "../components/codex/CodexLaunchPreviewModal";
import { isCodexLaunchCancelled } from '../utils/codexLaunchCancellation';
import { isCodexLaunchUnconfirmed } from '../utils/codexLaunchConfirmation';
import {
  CODEX_LAUNCH_PREVIEW_API_SERVICE_CARD_KEY,
  persistCodexLaunchPreviewLastInstanceId,
} from "../utils/codexLaunchPreviewInstancePreference";
import type { MultiSelectFilterOption } from "../components/MultiSelectFilterDropdown";
import type { SingleSelectFilterOption } from "../components/SingleSelectFilterDropdown";
import type { CodexAccount } from "../types/codex";
import type { CodexInstanceGatewayView, CodexLocalAccessAddressKind, CodexLocalAccessCustomRoutingRule, CodexLocalAccessRoutingStrategy, CodexLocalAccessScope } from "../types/codexLocalAccess";
import { buildCodexOverviewGroupFilterOptions, buildCodexOverviewSortOptions, buildCodexPlanFilterOptions, createCodexOverviewAccountComparator, createCodexPlanFilterCounts, filterAndSortCodexOverviewAccounts, incrementCodexPlanFilterCount, isCodexOverviewAccountAbnormal, isCodexOverviewAccountSubscriptionExpired, isCodexOverviewAccountZeroQuota } from "../utils/codexAccountOverview";
import { buildValidAccountsFilterOption } from "../utils/accountValidityFilter";
import { buildPaginationPageSizeStorageKey, usePagination } from "../hooks/usePagination";
import { CODEX_LOCAL_ACCESS_FALLBACK_BASE_URL, normalizeLocalAccessAddressKind, OAUTH_BINDING_PAGE_SIZE_OPTIONS } from "./codexAccountsControllerModel";
import type { useCodexAccountsBaseController } from "./useCodexAccountsBaseController";
import type { useCodexAccountsOAuthController } from "./useCodexAccountsOAuthController";
import type { useCodexAccountsAccessController } from "./useCodexAccountsAccessController";

/** 封装 useCodexAccountsPageController 的 useCodexAccountsLocalAccessController 业务域状态与动作。 */
export function useCodexAccountsLocalAccessController(context: Pick<ReturnType<typeof useCodexAccountsBaseController> & ReturnType<typeof useCodexAccountsOAuthController> & ReturnType<typeof useCodexAccountsAccessController>,
  | "accounts"
  | "apiKeyUsageMap"
  | "activeGroupId"
  | "addingLocalAccessAccountId"
  | "batchImportTargetGroupId"
  | "clearGroupFilter"
  | "codexAccountsRef"
  | "codexAddTargetGroupId"
  | "codexGroups"
  | "codexInstanceStore"
  | "currentAccount"
  | "customSortOrder"
  | "deletingGroup"
  | "ensureLocalAccessEntryVisible"
  | "fetchAccounts"
  | "fetchCurrentAccount"
  | "formatCodexAuthFailureMessage"
  | "groupDeleteConfirm"
  | "groupQuickAddGroupId"
  | "launchPreviewInstanceId"
  | "localAccessAddressKind"
  | "localAccessCollection"
  | "localAccessHealthActionBusy"
  | "localAccessHideSubmitting"
  | "localAccessLaunchCurrent"
  | "localAccessRefreshing"
  | "localAccessSaving"
  | "localAccessSidecarRestarting"
  | "localAccessStarting"
  | "localAccessState"
  | "normalizeTag"
  | "oauthAccounts"
  | "oauthBindingAccountId"
  | "oauthBindingTargetActive"
  | "openCodexAddModal"
  | "quotaErrorDetail"
  | "reloadCodexGroups"
  | "reloadLocalAccessState"
  | "selected"
  | "setActiveGroupId"
  | "setAddingLocalAccessAccountId"
  | "setBatchImportTargetGroupId"
  | "setCodexAddTargetGroupId"
  | "setDeletingGroup"
  | "setGroupDeleteConfirm"
  | "setGroupDeleteError"
  | "setGroupQuickAddGroupId"
  | "setLocalAccessAddressKind"
  | "setLocalAccessCopiedField"
  | "setLocalAccessEntryVisible"
  | "setLocalAccessHealthActionBusy"
  | "setLocalAccessHideSubmitting"
  | "setLocalAccessLaunchCurrent"
  | "setLocalAccessLaunchPreviewOpen"
  | "setLocalAccessModalMode"
  | "setLocalAccessRefreshing"
  | "setLocalAccessSaving"
  | "setLocalAccessSidecarRestarting"
  | "setLocalAccessStarting"
  | "setLocalAccessState"
  | "setMessage"
  | "setQuotaErrorDetail"
  | "setRemovingGroupAccountIds"
  | "setSelected"
  | "setShowLocalAccessHideConfirm"
  | "showLocalAccessModal"
  | "setShowLocalAccessModal"
  | "sortBy"
  | "sortDirection"
  | "t"
>) {
  const {
    accounts,
    activeGroupId,
    addingLocalAccessAccountId,
    apiKeyUsageMap,
    batchImportTargetGroupId,
    clearGroupFilter,
    codexAccountsRef,
    codexAddTargetGroupId,
    codexGroups,
    codexInstanceStore,
    currentAccount,
    customSortOrder,
    deletingGroup,
    ensureLocalAccessEntryVisible,
    fetchAccounts,
    fetchCurrentAccount,
    formatCodexAuthFailureMessage,
    groupDeleteConfirm,
    groupQuickAddGroupId,
    launchPreviewInstanceId,
    localAccessAddressKind,
    localAccessCollection,
    localAccessHealthActionBusy,
    localAccessHideSubmitting,
    localAccessLaunchCurrent,
    localAccessRefreshing,
    localAccessSaving,
    localAccessSidecarRestarting,
    localAccessStarting,
    localAccessState,
    normalizeTag,
    oauthAccounts,
    oauthBindingAccountId,
    oauthBindingTargetActive,
    openCodexAddModal,
    quotaErrorDetail,
    reloadCodexGroups,
    reloadLocalAccessState,
    selected,
    setActiveGroupId,
    setAddingLocalAccessAccountId,
    setBatchImportTargetGroupId,
    setCodexAddTargetGroupId,
    setDeletingGroup,
    setGroupDeleteConfirm,
    setGroupDeleteError,
    setGroupQuickAddGroupId,
    setLocalAccessAddressKind,
    setLocalAccessCopiedField,
    setLocalAccessEntryVisible,
    setLocalAccessHealthActionBusy,
    setLocalAccessHideSubmitting,
    setLocalAccessLaunchCurrent,
    setLocalAccessLaunchPreviewOpen,
    setLocalAccessModalMode,
    setLocalAccessRefreshing,
    setLocalAccessSaving,
    setLocalAccessSidecarRestarting,
    setLocalAccessStarting,
    setLocalAccessState,
    setMessage,
    setQuotaErrorDetail,
    setRemovingGroupAccountIds,
    setSelected,
    setShowLocalAccessHideConfirm,
    showLocalAccessModal,
    setShowLocalAccessModal,
    sortBy,
    sortDirection,
    t,
  } = context;
  const [instanceGateways, setInstanceGateways] = useState<
    CodexInstanceGatewayView[]
  >([]);
  const [instanceGatewaysOpen, setInstanceGatewaysOpen] = useState(false);
  const [instanceGatewaysLoading, setInstanceGatewaysLoading] = useState(false);
  const [instanceGatewaysError, setInstanceGatewaysError] = useState("");
  const resolveQuotaErrorMeta = useCallback(
      (quotaError?: CodexQuotaErrorInfo) => {
        quotaError = getCodexAccountQuotaError(quotaError);
        if (!quotaError?.message) {
          return {
            statusCode: "",
            errorCode: "",
            displayText: "",
            rawMessage: "",
            isRefreshRequestFailure: false,
            isVerbose: false,
          };
        }
        const rawMessage = quotaError.message;
        const normalizedRawMessage = rawMessage.trim();
        const lowerRawMessage = normalizedRawMessage.toLowerCase();
        const requestErrorIndex = lowerRawMessage.indexOf(
          "error sending request",
        );
        const isRefreshRequestFailure = requestErrorIndex >= 0;
        const requestErrorMessage = isRefreshRequestFailure
          ? normalizedRawMessage.slice(requestErrorIndex).trim()
          : normalizedRawMessage;
        const statusCode = extractCodexQuotaErrorStatusCode(rawMessage);
        const errorCode = extractCodexQuotaErrorCode(rawMessage, quotaError.code);
        const authFailureText =
          formatCodexAuthFailureMessage(normalizedRawMessage);
        const isVerbose = isVerboseCodexQuotaErrorMessage(normalizedRawMessage);
        let displayText =
          authFailureText !== normalizedRawMessage
            ? authFailureText
            : errorCode ||
              (isRefreshRequestFailure
                ? t("codex.quotaError.requestFailedManualRetry", {
                    error: summarizeCodexQuotaErrorMessage(requestErrorMessage),
                  })
                : "");
        if (!displayText) {
          if (statusCode) {
            displayText = t("codex.quotaError.httpStatusSummary", {
              status: statusCode,
              defaultValue: "API 返回错误 {{status}}",
            });
          } else if (isVerbose) {
            displayText = t(
              "codex.quotaError.generic",
              "配额刷新失败，请稍后重试",
            );
          } else {
            displayText = summarizeCodexQuotaErrorMessage(normalizedRawMessage);
          }
        } else if (isVerboseCodexQuotaErrorMessage(displayText)) {
          // Never keep HTML/body dumps in the card summary.
          displayText = statusCode
            ? t("codex.quotaError.httpStatusSummary", {
                status: statusCode,
                defaultValue: "API 返回错误 {{status}}",
              })
            : summarizeCodexQuotaErrorMessage(displayText);
        }
        return {
          statusCode,
          errorCode,
          displayText,
          rawMessage,
          isRefreshRequestFailure,
          isVerbose:
            isVerbose ||
            normalizedRawMessage.length > displayText.length + 12 ||
            normalizedRawMessage !== displayText,
        };
      },
      [formatCodexAuthFailureMessage, t],
    );
  
    const openQuotaErrorDetail = useCallback(
      (
        accountName: string,
        message: string,
        summary?: string,
        reauthorizeAccountId?: string,
        title?: string,
        accountContext?: { id: string; timestamp?: number },
      ) => {
        const text = message.trim();
        if (!text) return;
        const normalizedSummary = summary?.trim();
        setQuotaErrorDetail({
          accountName: accountName.trim() || t("common.unknown", "未知"),
          accountId: accountContext?.id,
          timestamp: accountContext?.timestamp,
          title: title?.trim() || undefined,
          summary:
            normalizedSummary && normalizedSummary !== text
              ? normalizedSummary
              : undefined,
          reauthorizeAccountId: reauthorizeAccountId?.trim() || undefined,
          message: text,
        });
      },
      [t],
    );
  
    const renderQuotaErrorInline = useCallback(
      (options: {
        accountName: string;
        accountContext: { id: string; timestamp?: number };
        displayText: string;
        rawMessage: string;
        isVerbose: boolean;
        detailSummary?: string;
        detailReauthorizeAccountId?: string;
        detailTitle?: string;
        isRefreshNotice?: boolean;
        showReauthorize?: boolean;
        onReauthorize?: () => void;
        table?: boolean;
      }) => {
        const {
          accountName,
          accountContext,
          displayText,
          rawMessage,
          isVerbose,
          detailSummary,
          detailReauthorizeAccountId,
          detailTitle,
          isRefreshNotice = false,
          showReauthorize = false,
          onReauthorize,
          table = false,
        } = options;
        const showDetailAction =
          Boolean(detailSummary?.trim()) ||
          isVerbose ||
          rawMessage.trim().length > displayText.trim().length + 12 ||
          rawMessage.trim() !== displayText.trim();
        return (
          <div
            className={`quota-error-inline${table ? " table" : ""}${
              isRefreshNotice ? " quota-refresh-notice" : ""
            }`}
          >
            {isRefreshNotice ? (
              <Info size={table ? 12 : 14} />
            ) : (
              <CircleAlert size={table ? 12 : 14} />
            )}
            <span className="quota-error-inline-text" title={displayText}>
              {displayText}
            </span>
            {showDetailAction && (
              <button
                type="button"
                className="btn btn-sm btn-outline quota-error-action"
                onClick={() =>
                  openQuotaErrorDetail(
                    accountName,
                    rawMessage,
                    detailSummary,
                    detailReauthorizeAccountId,
                    detailTitle,
                    accountContext,
                  )
                }
                title={t("codex.quotaError.viewDetails", "查看详情")}
              >
                {t("codex.quotaError.viewDetails", "查看详情")}
              </button>
            )}
            {showReauthorize && onReauthorize && (
              <button
                type="button"
                className="btn btn-sm btn-outline quota-error-action"
                onClick={onReauthorize}
                title={t("common.reauthorize", "重新授权")}
              >
                {t("common.reauthorize", "重新授权")}
              </button>
            )}
          </div>
        );
      },
      [openQuotaErrorDetail, t],
    );
  
    const renderQuotaErrorDetailModal = () => {
      if (!quotaErrorDetail) return null;
      const { accountId, accountName, message, timestamp, title, reauthorizeAccountId } = quotaErrorDetail;
      const account = accountId ? codexAccountsRef.current.find((item) => item.id === accountId) : undefined;
      const plan = account && buildCodexAccountPresentation(account, t);
      const status = quotaErrorDetail.summary || summarizeCodexQuotaErrorMessage(message);
      const canReauthorize = reauthorizeAccountId && codexAccountsRef.current.some((item) => item.id === reauthorizeAccountId);
      const close = () => setQuotaErrorDetail(null);
      return (
        <DiagnosticDialog
          title={title || t("codex.quotaError.detailTitle")}
          subjectLabel={accountId ? t("common.shared.columns.account") : undefined}
          subject={accountName}
          badge={plan && <span className={`diagnostic-dialog-badge tier-badge codex-account-plan-badge ${plan.planClass}`}>{plan.planLabel}</span>}
          context={timestamp && timestamp > 0
            ? <>{t("modals.errors.time")} <time>{new Date(timestamp < 1e12 ? timestamp * 1000 : timestamp).toLocaleString()}</time></>
            : undefined}
          copyText={status === message ? message : `${status}\n\n${message}`}
          primaryAction={canReauthorize ? (
            <button type="button" className="btn btn-primary" onClick={() => {
              const target = codexAccountsRef.current.find((item) => item.id === reauthorizeAccountId);
              close();
              if (target) openCodexAddModal("oauth", target);
            }}>
              {t("common.reauthorize")}
            </button>
          ) : undefined}
          onClose={close}
        >
          <DiagnosticStatus title={t("common.failed")}>{status}</DiagnosticStatus>
          {status !== message && <DiagnosticText label={t("common.diagnosticOriginal")} text={message} />}
        </DiagnosticDialog>
      );
    };
  
    const shouldOfferReauthorizeAction = useCallback(
      (quotaErrorMeta: {
        statusCode: string;
        errorCode: string;
        rawMessage: string;
      }) => {
        const statusCode = quotaErrorMeta.statusCode.trim();
        const errorCode = quotaErrorMeta.errorCode.trim().toLowerCase();
        const rawMessage = quotaErrorMeta.rawMessage.trim().toLowerCase();
        if (!statusCode && !errorCode && !rawMessage) return false;
        if (
          errorCode === "unsupported_country_region_territory" ||
          rawMessage.includes("unsupported_country_region_territory") ||
          rawMessage.includes("当前网络地区不支持刷新 codex 授权")
        ) {
          return false;
        }
  
        return (
          statusCode === "401" ||
          errorCode === "refresh_token_expired" ||
          errorCode === "refresh_token_invalidated" ||
          errorCode === "token_invalidated" ||
          errorCode === "invalid_grant" ||
          errorCode === "invalid_token" ||
          rawMessage.includes("refresh_token_expired") ||
          rawMessage.includes("refresh_token_invalidated") ||
          rawMessage.includes("token_invalidated") ||
          rawMessage.includes("your authentication token has been invalidated") ||
          rawMessage.includes("401 unauthorized") ||
          rawMessage.includes("invalid_grant") ||
          rawMessage.includes("token 已过期且无 refresh_token") ||
          rawMessage.includes("缺少 refresh_token") ||
          rawMessage.includes("token 已过期且刷新失败") ||
          rawMessage.includes("刷新 token 失败") ||
          isCodexIdTokenReauthReason(quotaErrorMeta.rawMessage)
        );
      },
      [],
    );
  
    const [planBadgeStyle, setPlanBadgeStyle] = useState<CodexPlanBadgeStyle>(
      getCodexPlanBadgeStyle,
    );
    const [aliasRevision, setAliasRevision] = useState(0);
    useEffect(() => subscribeCodexAccountAliases(() => setAliasRevision(current => current + 1)), []);
  
    useEffect(() => {
      const syncPlanBadgeStyle = () => {
        setPlanBadgeStyle(getCodexPlanBadgeStyle());
      };
      window.addEventListener(
        CODEX_PLAN_BADGE_STYLE_CHANGED_EVENT,
        syncPlanBadgeStyle as EventListener,
      );
      return () => {
        window.removeEventListener(
          CODEX_PLAN_BADGE_STYLE_CHANGED_EVENT,
          syncPlanBadgeStyle as EventListener,
        );
      };
    }, []);
  
    const countdownTargets = useMemo(() => collectCodexResetTargetMs(accounts), [accounts]);
    const countdownNowMs = useStaticCountdownNow(countdownTargets);

    const accountPresentations = useMemo(() => {
      const map = new Map<
        string,
        ReturnType<typeof buildCodexAccountPresentation>
      >();
      // planBadgeStyle forces rebuild when quick-settings style changes (event-driven).
      void planBadgeStyle;
      void aliasRevision;
      accounts.forEach((a) => map.set(a.id, buildCodexAccountPresentation(a, t, countdownNowMs)));
      return map;
    }, [accounts, t, planBadgeStyle, aliasRevision, countdownNowMs]);
  
    const resolvePresentation = useCallback(
      (account: CodexAccount) => {
        const presentation = accountPresentations.get(account.id) ?? buildCodexAccountPresentation(account, t, countdownNowMs);
        return withCodexRemotePresentation(account,presentation,apiKeyUsageMap[account.id]?.summary,t('common.apiBudget.gatewayName'));
      },
      [accountPresentations, apiKeyUsageMap, t, countdownNowMs],
    );
  
    const resolveSubscriptionPresentation = useCallback(
      (account: CodexAccount) =>
        getCodexSubscriptionPresentationForAccount(account, t),
      [t],
    );
  
    const resolveSingleExportBaseName = useCallback(
      (account: CodexAccount) => {
        const display = (
          resolvePresentation(account).displayName || account.id
        ).trim();
        const atIndex = display.indexOf("@");
        return atIndex > 0 ? display.slice(0, atIndex) : display;
      },
      [resolvePresentation],
    );
  
    const resolvePlanKey = useCallback(
      (account: CodexAccount) => getCodexPlanFilterKey(account),
      [],
    );
  
    const accountIdLabel = t("kiro.account.userId", "User ID");
  
    const accountMetaMap = useMemo(() => {
      const map = new Map<
        string,
        {
          chatgptAccountId: string;
          signedInWithText: string;
          userId: string;
          accountContextText: string;
        }
      >();
      const noneText = t("common.none", "暂无");
  
      accounts.forEach((account) => {
        if (isCodexApiKeyAccount(account)) {
          map.set(account.id, {
            chatgptAccountId: t("common.none", "暂无"),
            signedInWithText: "",
            userId: "",
            accountContextText: "",
          });
          return;
        }
  
        const metadata = getCodexAuthMetadata(account);
        const organizationId = (account.organization_id || "").trim();
        const matchedWorkspace = organizationId
          ? metadata.workspaces.find(
              (workspace) => (workspace.id || "").trim() === organizationId,
            )
          : null;
        const defaultWorkspace = metadata.workspaces.find(
          (workspace) => workspace.is_default,
        );
        const fallbackWorkspace =
          matchedWorkspace || defaultWorkspace || metadata.workspaces[0] || null;
        const workspaceTitle = fallbackWorkspace?.title?.trim() || "";
        const accountName = (account.account_name || "").trim();
        const structure = (account.account_structure || "").trim().toLowerCase();
        const isTeamLikePlan = isCodexTeamLikePlan(account.plan_type);
        const isPersonalStructure = structure.includes("personal");
        const accountContextText = isPersonalStructure
          ? t("codex.account.personal", "个人账户")
          : !structure && !isTeamLikePlan
            ? t("codex.account.personal", "个人账户")
            : accountName || workspaceTitle || "";
        const loginProvider =
          formatCodexLoginProvider(metadata.authProvider) ||
          t("kiro.account.providerUnknown", "Unknown");
        const userId =
          (metadata.userId || account.user_id || "").trim() || noneText;
        const signedInWithText = t("kiro.account.signedInWith", {
          provider: loginProvider,
          defaultValue: "Signed in with {{provider}}",
        });
        map.set(account.id, {
          chatgptAccountId:
            (metadata.chatgptAccountId || account.account_id || "").trim() ||
            noneText,
          signedInWithText,
          userId,
          accountContextText,
        });
      });
  
      return map;
    }, [accounts, t]);
  
    const resolveAccountMeta = useCallback(
      (account: CodexAccount) =>
        accountMetaMap.get(account.id) ?? {
          chatgptAccountId: t("common.none", "暂无"),
          signedInWithText: t("kiro.account.signedInWith", {
            provider: t("kiro.account.providerUnknown", "Unknown"),
            defaultValue: "Signed in with {{provider}}",
          }),
          userId: t("common.none", "暂无"),
          accountContextText: "",
        },
      [accountMetaMap, t],
    );
  
    const isAbnormalAccount = useCallback(
      (account: CodexAccount) => isCodexOverviewAccountAbnormal(account),
      [],
    );
  
    const localAccessAccountIdSet = useMemo(
      () => new Set(localAccessCollection?.accountIds ?? []),
      [localAccessCollection?.accountIds],
    );
    const {
      planOverview,
      quotaPoolSummary: localAccessQuotaPoolSummary,
      memberAccounts: localAccessMemberAccounts,
      healthAccounts: localAccessHealthAccounts,
      unconfirmedAccountIds: localAccessUnconfirmedAccountIds,
    } = useCodexApiServiceAccounts(accounts, localAccessCollection, showLocalAccessModal);
    const localAccessAccountPoolHealthSummary = useMemo(
      () => summarizeAccountPoolHealth(localAccessHealthAccounts, localAccessCollection?.accountIds ?? [],
        localAccessState, localAccessUnconfirmedAccountIds),
      [localAccessHealthAccounts, localAccessCollection?.accountIds, localAccessState, localAccessUnconfirmedAccountIds],
    );
    const localAccessAccountPoolHealthHasIssue =
      localAccessAccountPoolHealthSummary.available <
      localAccessAccountPoolHealthSummary.total - localAccessAccountPoolHealthSummary.unconfirmed ||
      localAccessAccountPoolHealthSummary.abnormal > 0 ||
      localAccessAccountPoolHealthSummary.cooldown > 0;
    const localAccessQuotaPoolLabels = useMemo(
      () => ({
        weekly: t("codex.localAccess.quotaPool.weeklyShort", "周"),
        title: t("codex.localAccess.quotaPool.title", "额度池"),
      }),
      [t],
    );
    const localAccessQuotaPreviewItems = useMemo(
      () => localAccessQuotaPoolSummary.visiblePlans.slice(0, 3 - localAccessQuotaPoolSummary.platforms.length),
      [localAccessQuotaPoolSummary],
    );
    const localAccessQuotaHiddenCount = Math.max(
      0,
      localAccessQuotaPoolSummary.visiblePlans.length -
        localAccessQuotaPreviewItems.length,
    );
    const overviewAccounts = useMemo(
      () => accounts.filter((account) => !isCodexChatgptPlanAccount(account) && !account.upstream_grok_account_id?.trim()),
      [accounts],
    );
    const localAccessScope = localAccessCollection?.accessScope ?? "localhost";
    const localAccessScopeLabel =
      localAccessScope === "lan"
        ? t("codex.localAccess.accessScopeLanShort", "本机+局域网")
        : t("codex.localAccess.accessScopeLocalhostShort", "仅本机");
    const {
      requestPortRecovery: openLocalAccessPortRecovery,
      portRecoveryDialog,
      portRecoveryBusy: localAccessPortKilling,
    } = useCodexLocalAccessPortRecovery(localAccessCollection?.port, (state, text) => {
      setLocalAccessState(state);
      setMessage({ text });
    });
    const localAccessBusy =
      localAccessSaving ||
      localAccessStarting ||
      localAccessRefreshing ||
      localAccessPortKilling ||
      localAccessSidecarRestarting;
    const selectedLocalAccessAddressKind: CodexLocalAccessAddressKind =
      localAccessAddressKind === "lan" && localAccessState?.lanBaseUrl
        ? "lan"
        : "local";
    const localAccessAddressOptions = useMemo(
      () => [
        {
          value: "local",
          label: t("codex.localAccess.addressLocal", "本机"),
        },
        ...(localAccessState?.lanBaseUrl
          ? [
              {
                value: "lan",
                label: t("codex.localAccess.addressLan", "局域网"),
              },
            ]
          : []),
      ],
      [localAccessState?.lanBaseUrl, t],
    );
    const handleLocalAccessAddressKindChange = useCallback((value: string) => {
      const next = normalizeLocalAccessAddressKind(value);
      setLocalAccessAddressKind(next);
    }, []);
  
    const resolveLocalAccessBaseUrl = useCallback(() => {
      if (
        selectedLocalAccessAddressKind === "lan" &&
        localAccessState?.lanBaseUrl
      ) {
        return localAccessState.lanBaseUrl;
      }
      if (!localAccessCollection)
        return localAccessState?.baseUrl || CODEX_LOCAL_ACCESS_FALLBACK_BASE_URL;
      return (
        localAccessState?.baseUrl ||
        `http://127.0.0.1:${localAccessCollection.port}/v1`
      );
    }, [
      localAccessCollection,
      localAccessState?.baseUrl,
      localAccessState?.lanBaseUrl,
      selectedLocalAccessAddressKind,
    ]);
  
    const handleCopyLocalAccessValue = useCallback(
      async (field: "baseUrl" | "apiKey", value: string) => {
        try {
          await navigator.clipboard.writeText(value);
          setLocalAccessCopiedField(field);
          window.setTimeout(() => {
            setLocalAccessCopiedField((current) =>
              current === field ? null : current,
            );
          }, 1200);
        } catch (error) {
          console.error("Failed to copy local access value:", error);
          setMessage({
            text: t("common.shared.export.copyFailed", "复制失败，请手动复制"),
            tone: "error",
          });
        }
      },
      [setMessage, t],
    );
  
    const openLocalAccessPanel = useCallback(() => {
      setLocalAccessModalMode("panel");
      setShowLocalAccessModal(true);
    }, []);

    const refreshInstanceGateways = useCallback(async () => {
      setInstanceGatewaysLoading(true);
      setInstanceGatewaysError("");
      try {
        const gateways =
          await codexLocalAccessService.listCodexInstanceGateways();
        setInstanceGateways(gateways);
      } catch (error) {
        console.error("Failed to load Codex instance gateways:", error);
        setInstanceGateways([]);
        setInstanceGatewaysError(String(error).replace(/^Error:\s*/, ""));
      } finally {
        setInstanceGatewaysLoading(false);
      }
    }, []);

    const openInstanceGateways = useCallback(() => {
      setInstanceGatewaysOpen(true);
      void refreshInstanceGateways();
    }, [refreshInstanceGateways]);

    /** 关闭单个实例网关；混合模型路由网关会同时关闭该实例的路由（渠道配置保留）。 */
    const stopInstanceGateway = useCallback(
      async (gateway: CodexInstanceGatewayView): Promise<boolean> => {
        const confirmed = await confirmDialog(
          t(
            "codex.instanceGateways.stopConfirmDescription",
            "混合模型路由网关会同时停用该实例的混合模型路由（渠道配置保留）；其他网关关闭后可在需要时点击“重启”。",
          ),
          {
            title: t(
              "codex.instanceGateways.stopConfirmTitle",
              "关闭该实例网关？",
            ),
            okLabel: t("codex.instanceGateways.stop", "关闭"),
            cancelLabel: t("common.cancel", "取消"),
            kind: "warning",
          },
        );
        if (!confirmed) return false;
        setInstanceGatewaysError("");
        try {
          await codexLocalAccessService.stopCodexInstanceGateway(
            gateway.instanceId,
            gateway.kind,
          );
          await refreshInstanceGateways();
          return true;
        } catch (actionError) {
          setInstanceGatewaysError(
            t("codex.instanceGateways.stopFailed", {
              defaultValue: "关闭网关失败：{{error}}",
              error: String(actionError).replace(/^Error:\s*/, ""),
            }),
          );
          return false;
        }
      },
      [refreshInstanceGateways, t],
    );

    /** 重启单个实例网关（按当前绑定账号 / 混合路由配置重建）。 */
    const restartInstanceGateway = useCallback(
      async (gateway: CodexInstanceGatewayView): Promise<boolean> => {
        setInstanceGatewaysError("");
        try {
          await codexLocalAccessService.restartCodexInstanceGateway(
            gateway.instanceId,
            gateway.kind,
          );
          await refreshInstanceGateways();
          return true;
        } catch (actionError) {
          setInstanceGatewaysError(
            t("codex.instanceGateways.restartFailed", {
              defaultValue: "重启网关失败：{{error}}",
              error: String(actionError).replace(/^Error:\s*/, ""),
            }),
          );
          return false;
        }
      },
      [refreshInstanceGateways, t],
    );

    const closeInstanceGateways = useCallback(() => {
      setInstanceGatewaysOpen(false);
    }, []);

    // 卡片入口需要先拿到概览状态，才能在打开弹框前显示数量与异常提示。
    useEffect(() => {
      void refreshInstanceGateways();
    }, [refreshInstanceGateways]);

    const instanceGatewaySummary = useMemo(
      () => summarizeCodexInstanceGateways(instanceGateways),
      [instanceGateways],
    );
  
    const openCodexApiServicePage = useCallback(() => {
      setShowLocalAccessModal(false);
      window.dispatchEvent(
        new CustomEvent("app-request-navigate", {
          detail: "codex-api-service",
        }),
      );
    }, []);
  
    const openLocalAccessMemberPicker = useCallback(() => {
      setLocalAccessModalMode("members");
      setShowLocalAccessModal(true);
    }, []);
  
    const handleHideLocalAccessEntry = useCallback(() => {
      setShowLocalAccessHideConfirm(true);
    }, []);
  
    const handleRecoverLocalAccessAccounts = useCallback(
      async (accountIds: string[]) => {
        if (localAccessHealthActionBusy || accountIds.length === 0) return;
        setLocalAccessHealthActionBusy(true);
        try {
          const nextState =
            await codexLocalAccessService.recoverCodexLocalAccessAccounts(
              accountIds,
            );
          setLocalAccessState(nextState);
          setMessage({
            text: t("codex.localAccess.accountPoolHealth.recoverSuccess", {
              count: accountIds.length,
              defaultValue: "已提交 {{count}} 个账号的恢复操作",
            }),
          });
        } catch (error) {
          console.error("Failed to recover local access accounts:", error);
          const message = String(error).replace(/^Error:\s*/, "");
          setMessage({
            text: t("messages.actionFailed", {
              action: t(
                "codex.localAccess.accountPoolHealth.recover",
                "恢复账号状态",
              ),
              error: message,
            }),
            tone: "error",
          });
          throw new Error(message);
        } finally {
          setLocalAccessHealthActionBusy(false);
        }
      },
      [localAccessHealthActionBusy, setMessage, t],
    );
  
    const confirmHideLocalAccessEntry = useCallback(async (reportError: (message: string | null) => void) => {
      if (localAccessHideSubmitting) return;
      setLocalAccessHideSubmitting(true);
      reportError(null);
      try {
        let projectStateDeferred = false;
        if (localAccessCollection?.enabled) {
          const nextState =
            await codexLocalAccessService.setCodexLocalAccessEnabled(false);
          setLocalAccessState(nextState);
          projectStateDeferred = nextState.projectStateDeferred === true;
        }
        await invoke("set_codex_local_access_entry_visible", { enabled: false });
        setLocalAccessEntryVisible(false);
        if (projectStateDeferred) {
          reportError(t("codex.sessionManager.repairModal.switchProjectsDeferred"));
        } else {
          setShowLocalAccessHideConfirm(false);
        }
        window.dispatchEvent(new Event("codex-local-access-state-updated"));
        window.dispatchEvent(new Event("config-updated"));
      } catch (error) {
        console.error("Failed to hide codex local access entry:", error);
        reportError(String(error).replace(/^Error:\s*/, ""));
      } finally {
        setLocalAccessHideSubmitting(false);
      }
    }, [
      localAccessCollection?.enabled,
      localAccessHideSubmitting,
      t,
    ]);
  
    useEffect(() => {
      void reloadLocalAccessState();
    }, [accounts, reloadLocalAccessState]);
  
    const localAccessMemberView = useCodexAccountOverviewMemberView({
      accounts: localAccessMemberAccounts,
      groups: codexGroups,
      currentAccountId: localAccessLaunchCurrent ? null : (currentAccount?.id ?? null),
    });

    const localAccessModalSelectedIds = useMemo(
      () => [...(localAccessCollection?.accountIds ?? [])],
      [localAccessCollection?.accountIds],
    );
  
    const canDirectlyAddLocalAccessAccount = useCallback(
      (account: CodexAccount) =>
        localAccessState !== null &&
        canAddCodexAccountToLocalAccess(
          account,
          new Set([...localAccessAccountIdSet, ...(chatGptPlanSourceMemberIds(account.id, planOverview.accounts, localAccessAccountIdSet, accounts).length ? [account.id] : [])]),
        ),
      [
        localAccessAccountIdSet,
        localAccessState,
        accounts,
        planOverview.accounts,
      ],
    );
  
    const handleAddLocalAccessAccount = useCallback(
      async (accountId: string, sourceView: "overview" | "preview" = "overview") => {
        if (addingLocalAccessAccountId) return;
        const source = accounts.find((account) => account.id === accountId);
        setAddingLocalAccessAccountId(accountId);
        try {
          if (source && canChooseCodexServiceAuthorization(source)) {
            const grants = await listChatGptPlanAccounts();
            const resumed = await reuseCodexServiceJoin(source, grants, [...localAccessAccountIdSet]);
            if (resumed.kind === 'joined') {
              setLocalAccessState(resumed.state);
              await ensureLocalAccessEntryVisible();
              window.dispatchEvent(new Event("codex-local-access-state-updated"));
              setMessage({ text: t("codex.localAccess.saveSuccess", "API 服务集合已更新") });
              return;
            }
          }
          const result =
            await codexLocalAccessService.appendCodexLocalAccessAccounts([
              accountId,
            ]);
          setLocalAccessState(result.state);
          const accountAdded = Boolean(
            result.state.collection?.accountIds.includes(accountId),
          );
          if (!accountAdded) {
            const skipped = result.skippedAccounts?.find(item => item.accountId === accountId);
            if (skipped && acpRuntimeIssue(skipped.reason)) throw new Error(skipped.reason);
            throw new Error(
              t(
                "codex.localAccess.noEligibleAccountsSelected",
                "所选账号不在当前环境中，或不符合 API 服务条件。请先在当前环境导入可用 Codex 账号后再添加。",
              ),
            );
          }
          await ensureLocalAccessEntryVisible();
          window.dispatchEvent(new Event("codex-local-access-state-updated"));
          setMessage({
            text: t("codex.localAccess.saveSuccess", "API 服务集合已更新"),
          });
        } catch (error) {
          console.error("Failed to add account to API service:", error);
          const runtime = acpRuntimeIssue(error);
          if (runtime) configureAcpRuntime(runtime);
          const message = String(error).replace(/^Error:\s*/, "");
          const detail = message.startsWith("CHATGPT_PLAN_") ? t(chatGptPlanErrorKey(error))
            : accountId.startsWith("antigravity-oauth:") ? antigravityMemberError(t, error)
            : accountId.startsWith("workbuddy-oauth:") ? formatAcpCodexError(t, error)
            : message;
          const text = t("messages.actionFailed", {
            action: t("codex.localAccess.entryAction", "添加至 API 服务"),
            error: detail,
          });
          if (sourceView === "preview") throw new Error(text);
          setMessage({ text, tone: "error" });
        } finally {
          setAddingLocalAccessAccountId(null);
        }
      },
      [accounts, addingLocalAccessAccountId, ensureLocalAccessEntryVisible, localAccessAccountIdSet, setMessage, t],
    );
  
    const handleRemoveLocalAccessAccount = useCallback(
      async (accountId: string, sourceView: "overview" | "preview" = "overview") => {
        if (addingLocalAccessAccountId) return;
        setAddingLocalAccessAccountId(accountId);
        try {
          const nextState =
            await codexLocalAccessService.removeCodexLocalAccessAccounts(
              chatGptPlanSourceMemberIds(accountId, planOverview.accounts, localAccessAccountIdSet, accounts),
            );
          setLocalAccessState(nextState);
          window.dispatchEvent(new Event("codex-local-access-state-updated"));
          setMessage({
            text: t("codex.localAccess.removeSuccess", "已从 API 服务移除该账号"),
          });
        } catch (error) {
          console.error("Failed to remove account from API service:", error);
          const text = t("messages.actionFailed", {
            action: t("codex.localAccess.removeAction", "移除 API 服务"),
            error: String(error).replace(/^Error:\s*/, ""),
          });
          if (sourceView === "preview") throw new Error(text);
          setMessage({ text, tone: "error" });
        } finally {
          setAddingLocalAccessAccountId(null);
        }
      },
      [addingLocalAccessAccountId, setMessage, t, planOverview.accounts, localAccessAccountIdSet, accounts],
    );
  
    const renderAddLocalAccessAccountButton = (
      account: CodexAccount,
      className: string,
      iconSize = 14,
    ) => {
      if (!canDirectlyAddLocalAccessAccount(account)) return null;
      const label = t("codex.localAccess.entryAction", "添加至 API 服务");
      return (
        <button
          type="button"
          className={`${className} codex-official-add-action`}
          onClick={() => void handleAddLocalAccessAccount(account.id)}
          disabled={addingLocalAccessAccountId !== null}
          title={label}
          aria-label={label}
        >
          {addingLocalAccessAccountId === account.id ? (
            <RefreshCw size={iconSize} className="loading-spinner" />
          ) : (
            <Link2 size={iconSize} />
          )}
        </button>
      );
    };
  
    const handleSaveLocalAccessAccounts = useCallback(
      async (accountIds: string[], options: CodexApiServiceMemberOptions) => {
        setLocalAccessSaving(true);
        try {
          const nextState = await saveCodexApiServiceMembers(
            accountIds, localAccessMemberAccounts, localAccessCollection, options, t,
          );
          setLocalAccessState(nextState);
          if (!nextState.skippedAccounts?.length) {
            setMessage({ text: t("codex.localAccess.saveSuccess", "API 服务集合已更新") });
          }
          return nextState;
        } finally {
          setLocalAccessSaving(false);
        }
      },
      [localAccessMemberAccounts, localAccessCollection, setLocalAccessSaving, setLocalAccessState, setMessage, t],
    );

    const tierCounts = useMemo(() => {
      const counts = createCodexPlanFilterCounts(overviewAccounts.length);
      overviewAccounts.forEach((a) => {
        if (!isAbnormalAccount(a)) {
          counts.VALID += 1;
        }
        const tier = resolvePlanKey(a);
        incrementCodexPlanFilterCount(counts, tier);
        if (isAbnormalAccount(a)) counts.ERROR += 1;
        if (isCodexOverviewAccountZeroQuota(a)) counts.ZERO_QUOTA += 1;
        if (isCodexOverviewAccountSubscriptionExpired(a)) counts.EXPIRED += 1;
      });
      return counts;
    }, [isAbnormalAccount, overviewAccounts, resolvePlanKey]);
  
    const tierFilterOptions = useMemo<MultiSelectFilterOption[]>(
      () =>
        buildCodexPlanFilterOptions(tierCounts, {
          includeValid: true,
          includeZeroQuota: true,
          includeExpired: true,
          pendingLabel: t("codex.pendingAuth.badge", "待授权"),
        chatgptPlanLabel: t("chatgptPlan.title"),
          errorLabel: t("codex.filters.authError", "授权失败"),
          zeroQuotaLabel: t("codex.filters.zeroQuota", "0% 额度"),
          expiredLabel: t("codex.filters.expired", "已过期"),
          validOption: buildValidAccountsFilterOption(t, tierCounts.VALID),
        }),
      [t, tierCounts],
    );
  
    const codexOverviewGroupFilterOptions = useMemo<MultiSelectFilterOption[]>(
      () => buildCodexOverviewGroupFilterOptions(codexGroups),
      [codexGroups],
    );
  
    const codexAccountSortOptions = useMemo<SingleSelectFilterOption[]>(
      () => buildCodexOverviewSortOptions(t),
      [t],
    );
  
    const oauthBindingCompareAccountsBySort = useMemo(
      () =>
        createCodexOverviewAccountComparator({
          sortBy,
          sortDirection,
          customSortOrder,
          currentAccountId: localAccessLaunchCurrent
            ? null
            : (currentAccount?.id ?? null),
          resolveSubscriptionTimestamp: (account) =>
            resolveSubscriptionPresentation(account).timestampMs,
        }),
      [
        currentAccount?.id,
        customSortOrder,
        localAccessLaunchCurrent,
        resolveSubscriptionPresentation,
        sortBy,
        sortDirection,
      ],
    );
  
    const oauthBindingTierCounts = useMemo(() => {
      const counts = createCodexPlanFilterCounts(oauthAccounts.length);
      oauthAccounts.forEach((account) => {
        if (!isAbnormalAccount(account)) {
          counts.VALID += 1;
        }
        const tier = resolvePlanKey(account);
        incrementCodexPlanFilterCount(counts, tier);
        if (isAbnormalAccount(account)) counts.ERROR += 1;
        if (isCodexOverviewAccountZeroQuota(account)) counts.ZERO_QUOTA += 1;
        if (isCodexOverviewAccountSubscriptionExpired(account)) {
          counts.EXPIRED += 1;
        }
      });
      return counts;
    }, [isAbnormalAccount, oauthAccounts, resolvePlanKey]);
  
    const oauthBindingTierFilterOptions = useMemo<MultiSelectFilterOption[]>(
      () =>
        buildCodexPlanFilterOptions(oauthBindingTierCounts, {
          includeValid: true,
          includeZeroQuota: true,
          includeExpired: true,
          pendingLabel: t("codex.pendingAuth.badge", "待授权"),
        chatgptPlanLabel: t("chatgptPlan.title"),
          errorLabel: t("codex.filters.authError", "授权失败"),
          zeroQuotaLabel: t("codex.filters.zeroQuota", "0% 额度"),
          expiredLabel: t("codex.filters.expired", "已过期"),
          validOption: buildValidAccountsFilterOption(
            t,
            oauthBindingTierCounts.VALID,
          ),
        }),
      [oauthBindingTierCounts, t],
    );
  
    const oauthBindingAvailableTags = useMemo(() => {
      const tagSet = new Set<string>();
      oauthAccounts.forEach((account) => {
        (account.tags || []).forEach((tag) => {
          const normalized = normalizeTag(tag);
          if (normalized) {
            tagSet.add(normalized);
          }
        });
      });
      return Array.from(tagSet).sort((a, b) => a.localeCompare(b));
    }, [normalizeTag, oauthAccounts]);
  
    const [oauthBindingFilters, setOauthBindingFilters] = useState<{
      searchQuery: string;
      filterTypes: string[];
      tagFilter: string[];
    }>({
      searchQuery: "",
      filterTypes: [],
      tagFilter: [],
    });
    useEffect(() => {
      if (!oauthBindingTargetActive) {
        setOauthBindingFilters({ searchQuery: "", filterTypes: [], tagFilter: [] });
      }
    }, [oauthBindingTargetActive]);

    const oauthBindingFilteredAccounts = useMemo(
      () =>
        filterAndSortCodexOverviewAccounts({
          accounts: oauthAccounts,
          ...oauthBindingFilters,
          groups: [],
          groupFilter: [],
          activeGroupId: null,
          resolveDisplayName: (account) =>
            resolvePresentation(account).displayName,
          compareAccounts: oauthBindingCompareAccountsBySort,
          isAbnormalAccount,
        }),
      [
        isAbnormalAccount,
        oauthAccounts,
        oauthBindingCompareAccountsBySort,
        oauthBindingFilters,
        resolvePresentation,
      ],
    );
  
    const oauthBindingPagination = usePagination({
      items: oauthBindingFilteredAccounts,
      storageKey: buildPaginationPageSizeStorageKey("CodexOAuthBinding"),
      pageSizeOptions: OAUTH_BINDING_PAGE_SIZE_OPTIONS,
      defaultPageSize: OAUTH_BINDING_PAGE_SIZE_OPTIONS[0],
    });
  
    useEffect(() => {
      if (!oauthBindingTargetActive) return;
      oauthBindingPagination.setCurrentPage(1);
    }, [
      oauthBindingAccountId,
      oauthBindingFilters,
      oauthBindingPagination.setCurrentPage,
      oauthBindingTargetActive,
      sortBy,
      sortDirection,
    ]);
  
    const activeGroup = useMemo(() => {
      if (!activeGroupId) return null;
      return codexGroups.find((group) => group.id === activeGroupId) ?? null;
    }, [activeGroupId, codexGroups]);
  
    const groupQuickAddGroup = useMemo(() => {
      if (!groupQuickAddGroupId) return null;
      return (
        codexGroups.find((group) => group.id === groupQuickAddGroupId) ?? null
      );
    }, [codexGroups, groupQuickAddGroupId]);
  
    useEffect(() => {
      if (
        activeGroupId &&
        !codexGroups.some((group) => group.id === activeGroupId)
      ) {
        setActiveGroupId(null);
      }
    }, [activeGroupId, codexGroups]);
  
    useEffect(() => {
      if (
        groupQuickAddGroupId &&
        !codexGroups.some((group) => group.id === groupQuickAddGroupId)
      ) {
        setGroupQuickAddGroupId(null);
      }
    }, [codexGroups, groupQuickAddGroupId]);
  
    useEffect(() => {
      if (
        codexAddTargetGroupId &&
        !codexGroups.some((group) => group.id === codexAddTargetGroupId)
      ) {
        setCodexAddTargetGroupId(null);
      }
    }, [codexAddTargetGroupId, codexGroups]);
  
    useEffect(() => {
      if (
        batchImportTargetGroupId &&
        !codexGroups.some((group) => group.id === batchImportTargetGroupId)
      ) {
        setBatchImportTargetGroupId(null);
      }
    }, [batchImportTargetGroupId, codexGroups]);
  
    const handleEnterGroup = useCallback(
      (groupId: string) => {
        clearGroupFilter();
        setSelected(new Set());
        setActiveGroupId(groupId);
      },
      [clearGroupFilter, setSelected],
    );
  
    const handleLeaveGroup = useCallback(() => {
      setSelected(new Set());
      setActiveGroupId(null);
    }, [setSelected]);
  
    const handleRemoveFromGroup = useCallback(async () => {
      if (!activeGroupId || selected.size === 0) return;
      try {
        await removeAccountsFromCodexGroup(activeGroupId, Array.from(selected));
        setSelected(new Set());
        await reloadCodexGroups();
      } catch (error) {
        console.error(
          "Failed to remove selected codex accounts from group:",
          error,
        );
        setMessage({
          text: t("messages.actionFailed", {
            action: t("accounts.groups.removeFromGroup"),
            error: String(error),
          }),
          tone: "error",
        });
      }
    }, [activeGroupId, reloadCodexGroups, selected, setMessage, setSelected, t]);
  
    const handleRemoveSingleFromGroup = useCallback(
      async (groupId: string, accountId: string) => {
        setRemovingGroupAccountIds((prev) => {
          const next = new Set(prev);
          next.add(accountId);
          return next;
        });
  
        try {
          await removeAccountsFromCodexGroup(groupId, [accountId]);
          if (selected.has(accountId)) {
            const nextSelected = new Set(selected);
            nextSelected.delete(accountId);
            setSelected(nextSelected);
          }
          await reloadCodexGroups();
        } catch (error) {
          console.error("Failed to remove codex account from group:", error);
          setMessage({
            text: t("messages.actionFailed", {
              action: t("accounts.groups.removeFromGroup"),
              error: String(error),
            }),
            tone: "error",
          });
        } finally {
          setRemovingGroupAccountIds((prev) => {
            const next = new Set(prev);
            next.delete(accountId);
            return next;
          });
        }
      },
      [reloadCodexGroups, selected, setMessage, setSelected, t],
    );
  
    const requestDeleteGroup = useCallback(
      (groupId: string, groupName: string) => {
        setGroupDeleteError(null);
        setGroupDeleteConfirm({
          id: groupId,
          name: groupName,
        });
      },
      [setGroupDeleteError],
    );
  
    const handleQuickAddAccountsToGroup = useCallback(
      async (groupId: string, accountIds: string[]) => {
        await setCodexGroupAccounts(groupId, accountIds);
        await reloadCodexGroups();
      },
      [reloadCodexGroups],
    );
  
    const confirmDeleteGroup = useCallback(async () => {
      if (!groupDeleteConfirm || deletingGroup) return;
  
      setDeletingGroup(true);
      setGroupDeleteError(null);
      try {
        await deleteCodexGroup(groupDeleteConfirm.id);
        await reloadCodexGroups();
        setGroupDeleteConfirm(null);
        setGroupDeleteError(null);
      } catch (error) {
        console.error("Failed to delete codex group:", error);
        setGroupDeleteError(
          t("accounts.groups.error.deleteFailed", {
            error: String(error),
          }),
        );
      } finally {
        setDeletingGroup(false);
      }
    }, [
      deletingGroup,
      groupDeleteConfirm,
      reloadCodexGroups,
      setGroupDeleteError,
      t,
    ]);
  
    const handleRotateLocalAccessApiKey = useCallback(async () => {
      setLocalAccessSaving(true);
      try {
        const nextState =
          await codexLocalAccessService.rotateCodexLocalAccessApiKey();
        setLocalAccessState(nextState);
        setMessage({
          text: t("codex.localAccess.rotateSuccess", "API 服务密钥已重置"),
        });
        return nextState;
      } catch (error) {
        console.error("Failed to rotate local access api key:", error);
        throw new Error(String(error).replace(/^Error:\s*/, ""));
      } finally {
        setLocalAccessSaving(false);
      }
    }, [setMessage, t]);
  
    const handleClearLocalAccessStats = useCallback(async () => {
      setLocalAccessSaving(true);
      try {
        const nextState =
          await codexLocalAccessService.clearCodexLocalAccessStats();
        setLocalAccessState(nextState);
        setMessage({
          text: t("codex.localAccess.clearStatsSuccess", "API 服务统计已清空"),
        });
        return nextState;
      } catch (error) {
        console.error("Failed to clear local access stats:", error);
        throw new Error(String(error).replace(/^Error:\s*/, ""));
      } finally {
        setLocalAccessSaving(false);
      }
    }, [setMessage, t]);
  
    const handleRestartLocalAccessSidecar = useCallback(async () => {
      setLocalAccessSidecarRestarting(true);
      try {
        const nextState =
          await codexLocalAccessService.restartCodexLocalAccessSidecar();
        setLocalAccessState(nextState);
        setMessage({
          text: t("codex.localAccess.restartSuccess", "API 服务 Sidecar 已重启"),
        });
        return nextState;
      } catch (error) {
        console.error("Failed to restart local access sidecar:", error);
        throw new Error(String(error).replace(/^Error:\s*/, ""));
      } finally {
        setLocalAccessSidecarRestarting(false);
      }
    }, [setMessage, t]);
  
    const handleUpdateLocalAccessPort = useCallback(
      async (port: number) => {
        setLocalAccessSaving(true);
        try {
          const nextState =
            await codexLocalAccessService.updateCodexLocalAccessPort(port);
          setLocalAccessState(nextState);
          setMessage({
            text: t("codex.localAccess.portSaveSuccess", "API 服务端口已更新"),
          });
          return nextState;
        } catch (error) {
          console.error("Failed to update local access port:", error);
          throw new Error(String(error).replace(/^Error:\s*/, ""));
        } finally {
          setLocalAccessSaving(false);
        }
      },
      [setMessage, t],
    );
  
    const handleUpdateLocalAccessRoutingStrategy = useCallback(
      async (strategy: CodexLocalAccessRoutingStrategy) => {
        setLocalAccessSaving(true);
        try {
          const nextState =
            await codexLocalAccessService.updateCodexLocalAccessRoutingStrategy(
              strategy,
            );
          setLocalAccessState(nextState);
          setMessage({
            text: t(
              "codex.localAccess.routingSaveSuccess",
              "API 服务调度策略已更新",
            ),
          });
          return nextState;
        } catch (error) {
          console.error("Failed to update local access routing strategy:", error);
          throw new Error(String(error).replace(/^Error:\s*/, ""));
        } finally {
          setLocalAccessSaving(false);
        }
      },
      [setMessage, t],
    );
  
    const handleUpdateLocalAccessCustomRouting = useCallback(
      async (rules: CodexLocalAccessCustomRoutingRule[]) => {
        setLocalAccessSaving(true);
        try {
          const nextState =
            await codexLocalAccessService.updateCodexLocalAccessCustomRouting(
              rules,
            );
          setLocalAccessState(nextState);
          setMessage({
            text: t(
              "codex.localAccess.customRoutingSaveSuccess",
              "API 服务自定义调度已更新",
            ),
          });
          return nextState;
        } catch (error) {
          console.error("Failed to update local access custom routing:", error);
          throw new Error(String(error).replace(/^Error:\s*/, ""));
        } finally {
          setLocalAccessSaving(false);
        }
      },
      [setMessage, t],
    );
  
    const handleUpdateLocalAccessUpstreamProxyConfig = useCallback(
      async (upstreamProxyUrl: string | null) => {
        setLocalAccessSaving(true);
        try {
          const nextState =
            await codexLocalAccessService.updateCodexLocalAccessUpstreamProxyConfig(
              upstreamProxyUrl,
            );
          setLocalAccessState(nextState);
          setMessage({
            text: t(
              "codex.localAccess.upstreamProxySaveSuccess",
              "API 代理地址已更新",
            ),
          });
          return nextState;
        } catch (error) {
          console.error(
            "Failed to update local access upstream proxy config:",
            error,
          );
          throw new Error(String(error).replace(/^Error:\s*/, ""));
        } finally {
          setLocalAccessSaving(false);
        }
      },
      [setMessage, t],
    );
  
    const handleUpdateLocalAccessAccessScope = useCallback(
      async (accessScope: CodexLocalAccessScope) => {
        setLocalAccessSaving(true);
        try {
          const nextState =
            await codexLocalAccessService.updateCodexLocalAccessAccessScope(
              accessScope,
            );
          setLocalAccessState(nextState);
          setMessage({
            text: t(
              "codex.localAccess.accessScopeSaveSuccess",
              "API 服务访问范围已更新",
            ),
          });
          return nextState;
        } catch (error) {
          console.error("Failed to update local access scope:", error);
          throw new Error(String(error).replace(/^Error:\s*/, ""));
        } finally {
          setLocalAccessSaving(false);
        }
      },
      [setMessage, t],
    );
  
    const handleToggleLocalAccessEnabled = useCallback(async () => {
      if (!localAccessCollection) return false;
      setLocalAccessSaving(true);
      try {
        const nextState =
          await codexLocalAccessService.setCodexLocalAccessEnabled(
            !localAccessCollection.enabled,
          );
        setLocalAccessState(nextState);
          if (nextState.projectStateDeferred) {
            throw new Error(t("codex.sessionManager.repairModal.switchProjectsDeferred"));
          }
        setMessage({
          text: nextState.collection?.enabled
            ? t("codex.localAccess.enabledSuccess", "API 服务已启用")
            : t("codex.localAccess.disabledSuccess", "API 服务已停用"),
        });
        return nextState;
      } catch (error) {
        console.error("Failed to toggle local access service:", error);
        throw new Error(String(error).replace(/^Error:\s*/, ""));
      } finally {
        setLocalAccessSaving(false);
      }
    }, [localAccessCollection, setMessage, t]);
  
    const handleActivateLocalAccess = useCallback(
      async (options?: {
        showSuccessMessage?: boolean;
        instanceId?: string | null;
        saveAfterConfirmation?: () => Promise<boolean>;
      }) => {
        if (!localAccessCollection) {
          throw new Error(
            t("codex.localAccess.testUnavailable", "当前 API 服务地址不可用"),
          );
        }
        if (!localAccessCollection.enabled) {
          const confirmedEnableAndSwitch = await confirmDialog(
            t(
              "codex.localAccess.enableBeforeActivateMessage",
              "API 服务当前未启用，需要先启用服务。是否启用并切号？",
            ),
            {
              title: t(
                "codex.localAccess.enableBeforeActivateTitle",
                "服务未启用",
              ),
              kind: "warning",
              okLabel: t(
                "codex.localAccess.enableAndActivateAction",
                "启用并切号",
              ),
              cancelLabel: t("common.cancel", "取消"),
            },
          );
          if (!confirmedEnableAndSwitch) return;
        }
        if (options?.saveAfterConfirmation && !await options.saveAfterConfirmation()) return;
        const flowStartedAt = performance.now();
        console.info("[Codex API Service Switch][UI] button loading started");
        setLocalAccessStarting(true);
        try {
          const nextState =
            await codexLocalAccessService.activateCodexLocalAccess(
              options?.instanceId,
            );
          setLocalAccessState(nextState);
          if (!options?.instanceId || options.instanceId === DEFAULT_CODEX_INSTANCE_ID) {
            await fetchCurrentAccount();
            setLocalAccessLaunchCurrent(true);
          }
          if (!nextState.terminalLaunchError && !nextState.projectStateDeferred && (options?.showSuccessMessage ?? true)) {
            setMessage({
              text: t("codex.localAccess.activateSuccess", "已切换到 API 服务"),
            });
          }
          return nextState;
        } catch (error) {
          throw new Error(String(error).replace(/^Error:\s*/, ""));
        } finally {
          setLocalAccessStarting(false);
          console.info("[Codex API Service Switch][UI] button loading finished", {
            elapsedMs: Math.round(performance.now() - flowStartedAt),
          });
        }
      },
      [
        fetchCurrentAccount,
        localAccessCollection,
        setMessage,
        t,
      ],
    );
  
    const handleQuickToggleLocalAccessEnabled = useCallback(async () => {
      try {
        await handleToggleLocalAccessEnabled();
      } catch (error) {
        if (isCodexLaunchCancelled(error)) return;
        if (
          presentWindowsOperationError({
            error,
            operation: "start_sidecar",
            summary: t("codex.localAccess.toggleService", "切换 API 服务"),
            retry: async () => {
              await handleToggleLocalAccessEnabled();
            },
          })
        ) {
          return;
        }
        setMessage({
          text: t("messages.actionFailed", {
            action: t("codex.localAccess.toggleService", "切换 API 服务"),
            error: String(error).replace(/^Error:\s*/, ""),
          }),
          tone: "error",
        });
      }
    }, [handleToggleLocalAccessEnabled, setMessage, t]);
  
    const handleExecuteLocalAccessLaunchPreview =
      useCallback(async (_start: boolean, options?: CodexLaunchPreviewLaunchOptions): Promise<boolean | { projectStateDeferred: true }> => {
        const activateSelectedTarget = async (saveAfterConfirmation?: () => Promise<boolean>) => {
          // The backend only commits the binding after activation succeeds.
          // A declined enable prompt must leave the previous instance untouched.
          const state = await handleActivateLocalAccess({ instanceId: launchPreviewInstanceId, saveAfterConfirmation });
          if (state) {
            persistCodexLaunchPreviewLastInstanceId(
              CODEX_LAUNCH_PREVIEW_API_SERVICE_CARD_KEY,
              launchPreviewInstanceId,
            );
            void codexInstanceStore.fetchInstances();
          }
          return state;
        };
        let state;
        try {
          state = await activateSelectedTarget(options?.saveAfterConfirmation);
        } catch (error) {
          void codexInstanceStore.fetchInstances();
          if (isCodexLaunchUnconfirmed(error)) {
            setLocalAccessLaunchPreviewOpen(false);
            void reloadLocalAccessState();
            return false;
          }
          if (
            presentWindowsOperationError({
              error,
              operation: "start_sidecar",
              summary: t("codex.localAccess.activateAction", "启动 API 服务"),
              retry: async () => {
                const next = await activateSelectedTarget();
                if (next?.terminalLaunchError) {
                  setMessage({ tone: "error", text: t("codex.localAccess.terminalLaunchFailed", { error: next.terminalLaunchError }) });
                }
              },
            })
          ) {
            setLocalAccessLaunchPreviewOpen(false);
            return true;
          }
          throw error;
        }
        if (!state) return false;
        // Only the terminal failed. Report it in the preview without retrying activation.
        if (state.terminalLaunchError) {
          throw new Error(t("codex.localAccess.terminalLaunchFailed", { error: state.terminalLaunchError }));
        }
        if (state.projectStateDeferred) return { projectStateDeferred: true };
        setLocalAccessLaunchPreviewOpen(false);
        return true;
      }, [
        codexInstanceStore,
        handleActivateLocalAccess,
        launchPreviewInstanceId,
        reloadLocalAccessState,
        setMessage,
        t,
      ]);
  
    const handleQuickRefreshLocalAccessQuota = useCallback(async () => {
      if (!localAccessCollection || localAccessRefreshing) return;
      setLocalAccessRefreshing(true);
      try {
        const paused = new Set(localAccessCollection.pausedAccountIds ?? []);
        const { success: successCount, total } = await refreshCodexApiServiceQuotas(
          localAccessCollection.accountIds.filter(id => !paused.has(id)), accounts, {
            codex: async (ids) => {
              const count = await codexService.refreshCodexQuotasBatch(ids);
              await fetchAccounts();
              await fetchCurrentAccount();
              return count;
            },
            antigravity: useAccountStore.getState().refreshQuota,
            workbuddy: refreshWorkbuddyToken,
            reloadWorkbuddy: async () => {
              await useWorkbuddyAccountStore.getState().fetchAccounts();
              const error = useWorkbuddyAccountStore.getState().error;
              if (error) throw new Error(error);
            },
          },
        );
        if (!total) {
          setMessage({
            text: t("codex.refreshFailed", { error: t("common.shared.quota.noData") }),
            tone: "error",
          });
          return;
        }
        if (successCount === total) {
          setMessage({
            text: t("codex.refreshAllSuccess", { count: successCount }),
          });
          return;
        }
  
        if (successCount > 0) {
          setMessage({
            text: t("codex.refreshAllPartialFailed", {
              success: successCount,
              total,
            }),
            tone: "error",
          });
          return;
        }
  
        setMessage({
          text: t("codex.refreshFailed", {
            error: t("common.shared.quota.queryFailed", "配额查询失败"),
          }),
          tone: "error",
        });
      } catch (error) {
        setMessage({
          text: t("codex.refreshFailed", {
            error:
              String(error ?? "").replace(/^Error:\s*/, "") ||
              t("common.shared.quota.queryFailed", "配额查询失败"),
          }),
          tone: "error",
        });
      } finally {
        setLocalAccessRefreshing(false);
      }
    }, [
      accounts,
      fetchAccounts,
      fetchCurrentAccount,
      localAccessCollection,
      localAccessRefreshing,
      setMessage,
      t,
    ]);
  return {
    accountIdLabel,
    activeGroup,
    canDirectlyAddLocalAccessAccount,
    codexAccountSortOptions,
    codexOverviewGroupFilterOptions,
    confirmDeleteGroup,
    confirmHideLocalAccessEntry,
    groupQuickAddGroup,
    handleAddLocalAccessAccount,
    handleClearLocalAccessStats,
    handleCopyLocalAccessValue,
    handleEnterGroup,
    handleExecuteLocalAccessLaunchPreview,
    handleHideLocalAccessEntry,
    openLocalAccessPortRecovery,
    portRecoveryDialog,
    localAccessPortKilling,
    handleLeaveGroup,
    handleLocalAccessAddressKindChange,
    handleQuickAddAccountsToGroup,
    handleQuickRefreshLocalAccessQuota,
    handleQuickToggleLocalAccessEnabled,
    handleRecoverLocalAccessAccounts,
    handleRemoveFromGroup,
    handleRemoveLocalAccessAccount,
    handleRemoveSingleFromGroup,
    handleRestartLocalAccessSidecar,
    handleRotateLocalAccessApiKey,
    handleSaveLocalAccessAccounts,
    handleToggleLocalAccessEnabled,
    handleUpdateLocalAccessAccessScope,
    handleUpdateLocalAccessCustomRouting,
    handleUpdateLocalAccessPort,
    handleUpdateLocalAccessRoutingStrategy,
    handleUpdateLocalAccessUpstreamProxyConfig,
    isAbnormalAccount,
    instanceGatewaySummary,
    instanceGateways,
    instanceGatewaysError,
    instanceGatewaysLoading,
    instanceGatewaysOpen,
    closeInstanceGateways,
    openInstanceGateways,
    refreshInstanceGateways,
    stopInstanceGateway,
    restartInstanceGateway,
    localAccessAccountIdSet,
    localAccessAccountPoolHealthHasIssue,
    localAccessAccountPoolHealthSummary,
    localAccessAddressOptions,
    localAccessBusy,
    localAccessMemberAccounts,
    localAccessHealthAccounts,
    localAccessUnconfirmedAccountIds,
    localAccessMemberView,
    localAccessModalSelectedIds,
    localAccessQuotaHiddenCount,
    localAccessQuotaPoolLabels,
    localAccessQuotaPoolSummary,
    localAccessQuotaPreviewItems,
    localAccessScopeLabel,
    oauthBindingAvailableTags,
    oauthBindingFilteredAccounts,
    oauthBindingFilters,
    oauthBindingPagination,
    oauthBindingTierCounts,
    oauthBindingTierFilterOptions,
    setOauthBindingFilters,
    openCodexApiServicePage,
    openLocalAccessMemberPicker,
    openLocalAccessPanel,
    openQuotaErrorDetail,
    overviewAccounts,
    planOverview,
    renderAddLocalAccessAccountButton,
    renderQuotaErrorDetailModal,
    renderQuotaErrorInline,
    requestDeleteGroup,
    resolveAccountMeta,
    resolveLocalAccessBaseUrl,
    resolvePresentation,
    resolveQuotaErrorMeta,
    resolveSingleExportBaseName,
    resolveSubscriptionPresentation,
    selectedLocalAccessAddressKind,
    shouldOfferReauthorizeAction,
    tierCounts,
    tierFilterOptions,
  };
}
