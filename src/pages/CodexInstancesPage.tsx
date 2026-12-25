import { CodexAccountAliasEditor } from "../components/codex/CodexAccountAliasEditor";
import { subscribeCodexAccountAliases } from "../utils/codexAccountAlias";
import { invoke } from "@tauri-apps/api/core";
import type { CodexServiceModelScope } from "../utils/codexModelRoutingValue";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Pencil, Play, RefreshCw, Settings, X } from "lucide-react";
import { confirm as confirmDialog } from "@tauri-apps/plugin-dialog";
import { useTranslation } from "react-i18next";
import { PlatformInstancesContent } from "../components/platform/PlatformInstancesContent";
import { useCodexInstanceAccountPlans } from "../components/codex/CodexPlatformAccount";
import { CodexCliLaunchDialog } from "../components/codex/CodexCliLaunchDialog";
import { CodexSessionResumeDialog } from "../components/codex/CodexSessionResumeDialog";
import {
  CodexLaunchPreviewModal,
  type CodexLaunchPreviewAction,
  type CodexLaunchPreviewLaunchOptions,
  type CodexLaunchPreviewSummary,
} from "../components/codex/CodexLaunchPreviewModal";
import { useLaunchTerminalOptions } from "../hooks/useLaunchTerminalOptions";
import { useCodexInstanceStore } from "../stores/useCodexInstanceStore";
import { useCodexAccountStore } from "../stores/useCodexAccountStore";
import { useCodexRelayBalanceDisabled } from "../hooks/useCodexRelayBalanceDisabled";
import { isCodexApiKeyAccount, isCodexNewApiAccount, type CodexAccount } from "../types/codex";
import {
  CODEX_API_SERVICE_BIND_ID,
  CODEX_PROVIDER_GATEWAY_BIND_PREFIX,
  type InstanceProfile,
} from "../types/instance";
import { usePlatformRuntimeSupport } from "../hooks/usePlatformRuntimeSupport";
import {
  buildCodexAccountPresentation,
  buildQuotaPreviewLines,
} from "../presentation/platformAccountPresentation";
import * as codexInstanceService from "../services/codexInstanceService";
import {
  CODEX_ADDITIONAL_QUOTA_VISIBILITY_CHANGED_EVENT,
  CODEX_CODE_REVIEW_QUOTA_VISIBILITY_CHANGED_EVENT,
  CODEX_PLAN_BADGE_STYLE_CHANGED_EVENT,
  getCodexPlanBadgeStyle,
  isCodexAdditionalQuotaVisibleByDefault,
  isCodexCodeReviewQuotaVisibleByDefault,
  type CodexPlanBadgeStyle,
} from "../utils/codexPreferences";
import {
  findCodexApiProviderPresetById,
  resolveCodexApiProviderPresetId,
} from "../utils/codexProviderPresets";
import { useEscClose } from "../hooks/useEscClose";
import { useCodexRemoteUsageCache } from '../hooks/useCodexRemoteUsageCache';
import { isCodexRemoteGateway, withCodexRemotePresentation } from '../utils/codexRemotePresentation';
import {
  parseCodexBoundAccountId,
  resolveCodexProviderBindAccountId,
} from "../utils/codexDeepSeekAccess";
import {
  isPrivacyModeEnabledByDefault,
  maskSensitiveValue,
} from "../utils/privacy";

/**
 * Codex 应用多开内容组件（不包含 header）
 * 用于嵌入到 CodexAccountsPage 中
 */
interface CodexInstancesContentProps {
  accountsForSelect?: CodexAccount[];
  serviceModelScope?: CodexServiceModelScope;
  resolveLaunchPreviewSummary?: (
    account: CodexAccount,
  ) => CodexLaunchPreviewSummary;
  resolveLaunchPreviewActions?: (
    account: CodexAccount,
  ) => CodexLaunchPreviewAction[];
  localAccessLaunchPreviewSummary?: CodexLaunchPreviewSummary;
  localAccessLaunchPreviewActions?: CodexLaunchPreviewAction[];
}

interface CodexLaunchModalState {
  instanceId: string;
  instanceName: string;
  switchMessage: string;
  baseLaunchCommand: string;
  workingDir?: string | null;
  accountId?: string;
  preparing: boolean;
  copied: boolean;
  executing: boolean;
  executeMessage: string | null;
  executeError: string | null;
}

interface CodexInstanceLaunchPreviewState {
  instance: InstanceProfile;
  account: CodexAccount | null;
  accountLabel: string;
}

const OPENAI_OFFICIAL_PRESET_ID = "openai_official";

function normalizeCodexApiBaseUrl(rawValue?: string | null): string {
  return (rawValue || "").trim().replace(/\/+$/, "");
}

export function CodexInstancesContent({
  accountsForSelect,
  serviceModelScope,
  resolveLaunchPreviewSummary,
  resolveLaunchPreviewActions,
  localAccessLaunchPreviewSummary,
  localAccessLaunchPreviewActions,
}: CodexInstancesContentProps = {}) {
  const { t } = useTranslation();
  const instanceStore = useCodexInstanceStore();
  const [aliasRevision, setAliasRevision] = useState(0);
  useEffect(() => subscribeCodexAccountAliases(() => setAliasRevision(value => value + 1)), []);
  const {
    accounts: storeAccounts,
    currentAccount,
    fetchCurrentAccount,
    fetchAccounts,
    updateAccountInstanceAccess,
  } = useCodexAccountStore();
  const accounts = useCodexInstanceAccountPlans(accountsForSelect ?? storeAccounts);
  const remoteUsage = useCodexRemoteUsageCache();
  const [localDisplayId, setLocalDisplayId] = useState<string | null>(null);
  useEffect(() => { void fetchCurrentAccount(); }, [fetchCurrentAccount]);
  useEffect(() => {
    let canceled = false;
    const read = () => void invoke<string | null>("get_local_codex_display_account_id")
      .then((id) => { if (!canceled) setLocalDisplayId(id); })
      .catch(() => { if (!canceled) setLocalDisplayId(null); });
    read();
    window.addEventListener("focus", read);
    return () => { canceled = true; window.removeEventListener("focus", read); };
  }, [storeAccounts, currentAccount?.id]);
  const isMacOS = usePlatformRuntimeSupport("macos-only");
  const isWindows = usePlatformRuntimeSupport("windows-only");
  const isSupportedPlatform = isMacOS || isWindows;
  const [showCodeReviewQuota, setShowCodeReviewQuota] = useState<boolean>(
    isCodexCodeReviewQuotaVisibleByDefault,
  );
  const [showAdditionalQuota, setShowAdditionalQuota] = useState<boolean>(
    isCodexAdditionalQuotaVisibleByDefault,
  );
  const [planBadgeStyle, setPlanBadgeStyle] = useState<CodexPlanBadgeStyle>(
    getCodexPlanBadgeStyle,
  );
  const [launchModal, setLaunchModal] = useState<CodexLaunchModalState | null>(
    null,
  );
  const [launchPreview, setLaunchPreview] =
    useState<CodexInstanceLaunchPreviewState | null>(null);
  const pendingLaunchResolve = useRef<((allowed: boolean) => void) | null>(
    null,
  );
  const [syncingAllRecords, setSyncingAllRecords] = useState(false);
  const [editingAlias, setEditingAlias] = useState(false);
  const [showResumeSettings, setShowResumeSettings] = useState(false);
  const [autoSyncUpdating, setAutoSyncUpdating] = useState(false);
  const [showSyncSettingsModal, setShowSyncSettingsModal] = useState(false);
  const [syncRecordsMessage, setSyncRecordsMessage] = useState<{
    text: string;
    tone?: "error";
  } | null>(null);

  useEscClose(showSyncSettingsModal, () => setShowSyncSettingsModal(false));
  useEffect(
    () => () => {
      pendingLaunchResolve.current?.(false);
      pendingLaunchResolve.current = null;
    },
    [],
  );
  const { terminalOptions, selectedTerminal, setSelectedTerminal } =
    useLaunchTerminalOptions(isSupportedPlatform);

  useEffect(() => {
    const syncCodeReviewVisibility = () => {
      setShowCodeReviewQuota(isCodexCodeReviewQuotaVisibleByDefault());
    };
    const syncAdditionalQuotaVisibility = () => {
      setShowAdditionalQuota(isCodexAdditionalQuotaVisibleByDefault());
    };

    window.addEventListener(
      CODEX_CODE_REVIEW_QUOTA_VISIBILITY_CHANGED_EVENT,
      syncCodeReviewVisibility as EventListener,
    );
    window.addEventListener(
      CODEX_ADDITIONAL_QUOTA_VISIBILITY_CHANGED_EVENT,
      syncAdditionalQuotaVisibility as EventListener,
    );
    const syncPlanBadgeStyle = () => {
      setPlanBadgeStyle(getCodexPlanBadgeStyle());
    };
    window.addEventListener(
      CODEX_PLAN_BADGE_STYLE_CHANGED_EVENT,
      syncPlanBadgeStyle as EventListener,
    );
    return () => {
      window.removeEventListener(
        CODEX_CODE_REVIEW_QUOTA_VISIBILITY_CHANGED_EVENT,
        syncCodeReviewVisibility as EventListener,
      );
      window.removeEventListener(
        CODEX_ADDITIONAL_QUOTA_VISIBILITY_CHANGED_EVENT,
        syncAdditionalQuotaVisibility as EventListener,
      );
      window.removeEventListener(
        CODEX_PLAN_BADGE_STYLE_CHANGED_EVENT,
        syncPlanBadgeStyle as EventListener,
      );
    };
  }, []);

  const relayBalanceDisabled = useCodexRelayBalanceDisabled();
  const resolvePresentation = useCallback((account: CodexAccount) => {
    // Read planBadgeStyle so style event rebuilds badge classes on instances.
    void planBadgeStyle;
    void aliasRevision;
    const basePresentation = buildCodexAccountPresentation(account, t);
    if (relayBalanceDisabled && isCodexNewApiAccount(account)) {
      basePresentation.quotaItems = [];
    }
    const presentation = withCodexRemotePresentation(account,
      basePresentation, remoteUsage[account.id]?.summary,
      t('common.apiBudget.gatewayName'));
    return {
      ...presentation,
      quotaItems: presentation.quotaItems.filter((item) => {
        if (!showCodeReviewQuota && item.key === "code_review") return false;
        if (!showAdditionalQuota && item.key.startsWith("additional:"))
          return false;
        return true;
      }),
    };
  }, [relayBalanceDisabled, remoteUsage, t, planBadgeStyle, aliasRevision, showCodeReviewQuota, showAdditionalQuota]);

  const accountsWithDisplayName = useMemo(
    () =>
      accounts.map((account) => {
        void planBadgeStyle;
        const displayName =
          resolvePresentation(account).displayName ||
          account.email;
        return { ...account, email: displayName };
      }),
    [accounts, resolvePresentation],
  );

  const resolveApiProviderDisplayName = (account: CodexAccount): string => {
    if (isCodexRemoteGateway(account, remoteUsage[account.id]?.summary)) return t('common.apiBudget.gatewayName');
    const baseUrl = normalizeCodexApiBaseUrl(account.api_base_url);
    const isOpenAiBuiltin =
      account.api_provider_mode === "openai_builtin" ||
      (!account.api_provider_mode &&
        (!baseUrl || baseUrl === "https://api.openai.com/v1"));
    if (isOpenAiBuiltin) {
      const preset = findCodexApiProviderPresetById(OPENAI_OFFICIAL_PRESET_ID);
      return preset
        ? t(`codex.api.providers.${preset.id}.name`, preset.name)
        : t("codex.api.provider.custom", "自定义");
    }

    const providerName = account.api_provider_name?.trim();
    if (providerName) return providerName;

    const preset = findCodexApiProviderPresetById(
      resolveCodexApiProviderPresetId(baseUrl),
    );
    if (preset) {
      return t(`codex.api.providers.${preset.id}.name`, preset.name);
    }
    return t("codex.api.provider.custom", "自定义");
  };

  const accountMap = useMemo(() => {
    const map = new Map<string, CodexAccount>();
    accounts.forEach((account) => map.set(account.id, account));
    return map;
  }, [accounts]);
  const activeLaunchPreviewAccount = useMemo(() => {
    const account = launchPreview?.account;
    if (!account) return null;
    return accountMap.get(account.id) ?? account;
  }, [accountMap, launchPreview?.account]);

  const handleBeforeStart = useCallback(
    (instance: InstanceProfile): Promise<boolean> => {
      pendingLaunchResolve.current?.(false);
      const boundAccountId = parseCodexBoundAccountId(instance.bindAccountId);
      const account = boundAccountId
        ? (accountMap.get(boundAccountId) ?? null)
        : null;
      const accountLabel =
        instance.bindAccountId === CODEX_API_SERVICE_BIND_ID
          ? t("codex.localAccess.title", "API 服务")
          : instance.followLocalAccount
            ? t("instances.form.followCurrent", "跟随当前账号")
            : account
              ? resolvePresentation(account).displayName ||
                account.email
              : t("instances.labels.unbound", "未绑定账号");
      return new Promise<boolean>((resolve) => {
        pendingLaunchResolve.current = resolve;
        setLaunchPreview({
          instance,
          account,
          accountLabel: maskSensitiveValue(
            accountLabel,
            isPrivacyModeEnabledByDefault(),
          ),
        });
      });
    },
    [accountMap, t, resolvePresentation],
  );

  const closeLaunchPreview = useCallback(() => {
    pendingLaunchResolve.current?.(false);
    pendingLaunchResolve.current = null;
    setLaunchPreview(null);
  }, []);

  const executeLaunchPreview = useCallback(
    async (
      _launchAfterSwitch: boolean,
      launchOptions?: CodexLaunchPreviewLaunchOptions,
    ) => {
      const preview = launchPreview;
      const resolve = pendingLaunchResolve.current;
      if (!preview || !resolve) return false;
      const { instance, account } = preview;
      let launchAccount = account;
      if (
        account &&
        isCodexApiKeyAccount(account) &&
        launchOptions?.providerAccessMode
      ) {
        launchAccount = await updateAccountInstanceAccess(
          account.id,
          launchOptions.providerAccessMode,
          null,
          launchOptions.imageGenerationAccountIds,
            launchOptions.imageGenerationAccountModels,
        );
      }
      if (launchAccount && launchOptions?.providerAccessMode) {
        const nextBindId = resolveCodexProviderBindAccountId(launchAccount);
        if ((instance.bindAccountId || null) !== nextBindId) {
          await instanceStore.updateInstance({
            instanceId: instance.id,
            bindAccountId: nextBindId,
            followLocalAccount: false,
          });
        }
      }
      pendingLaunchResolve.current = null;
      setLaunchPreview(null);
      resolve(true);
      return true;
    },
    [instanceStore, launchPreview, updateAccountInstanceAccess],
  );

  const defaultInstance = useMemo(
    () =>
      instanceStore.instances.find((instance) => instance.isDefault) ?? null,
    [instanceStore.instances],
  );

  const renderCodexQuotaPreview = (account: CodexAccount) => {
    if (isCodexApiKeyAccount(account)) {
      const providerName = resolveApiProviderDisplayName(account);
      const text = t("codex.api.provider.inlineLabel", {
        provider: providerName,
        defaultValue: "供应商：{{provider}}",
      });
      return (
        <div className="account-quota-preview">
          <span className="account-quota-item account-provider-item">
            <span className="quota-dot" />
            <span className="quota-text account-provider-text" title={text}>
              {text}
            </span>
          </span>
        </div>
      );
    }

    const presentation = resolvePresentation(account);
    const lines = buildQuotaPreviewLines(presentation.quotaItems, 3);
    if (lines.length === 0) {
      return (
        <span className="account-quota-empty">
          {t("instances.quota.empty", "暂无配额缓存")}
        </span>
      );
    }
    return (
      <div className="account-quota-preview">
        {lines.map((line) => (
          <span className="account-quota-item" key={line.key}>
            <span className={`quota-dot ${line.quotaClass}`} />
            <span className={`quota-text ${line.quotaClass}`}>{line.text}</span>
          </span>
        ))}
      </div>
    );
  };

  const renderCodexPlanBadge = (account: CodexAccount) => {
    const presentation = resolvePresentation(account);
    return (
      <span className={`tier-badge codex-account-plan-badge ${presentation.planClass}`}>
        {presentation.planLabel}
      </span>
    );
  };

  const handleInstanceStarted = async (instance: InstanceProfile) => {
    if ((instance.launchMode ?? "app") !== "cli") {
      return;
    }

    const launchInfo = await codexInstanceService.getCodexInstanceLaunchCommand(
      instance.id,
      selectedTerminal,
    );
    const boundAccountId = instance.bindAccountId?.startsWith(
      CODEX_PROVIDER_GATEWAY_BIND_PREFIX,
    )
      ? instance.bindAccountId.slice(CODEX_PROVIDER_GATEWAY_BIND_PREFIX.length)
      : instance.bindAccountId;
    const boundAccount = boundAccountId
      ? accountMap.get(boundAccountId)
      : undefined;
    const instanceName = instance.isDefault
      ? t("instances.defaultName", "默认实例")
      : instance.name || t("instances.defaultName", "默认实例");

    setLaunchModal({
      instanceId: instance.id,
      instanceName,
      switchMessage: !boundAccount && instance.bindAccountId === CODEX_API_SERVICE_BIND_ID
        ? t("codex.localAccess.title") : "",
      baseLaunchCommand: launchInfo.launchCommand,
      workingDir: instance.workingDir,
      accountId: boundAccountId ?? undefined,
      preparing: false,
      copied: false,
      executing: false,
      executeMessage: null,
      executeError: null,
    });
  };

  const handleCopyLaunchCommand = async (customCommand?: string) => {
    if (!launchModal || launchModal.preparing) return;
    try {
      const command = customCommand?.trim()
        ? (await codexInstanceService.getCodexInstanceLaunchCommand(
            launchModal.instanceId, selectedTerminal, customCommand,
          )).launchCommand
        : launchModal.baseLaunchCommand;
      await navigator.clipboard.writeText(command);
      setLaunchModal((prev) => (prev ? { ...prev, copied: true } : prev));
      window.setTimeout(() => {
        setLaunchModal((prev) => (prev ? { ...prev, copied: false } : prev));
      }, 1200);
    } catch {
      setLaunchModal((prev) =>
        prev
          ? {
              ...prev,
              executeError: t(
                "common.shared.export.copyFailed",
                "复制失败，请手动复制",
              ),
            }
          : prev,
      );
    }
  };

  const handleExecuteInTerminal = async (customCommand?: string) => {
    if (!launchModal || launchModal.preparing || launchModal.executing) return;
    setLaunchModal((prev) =>
      prev
        ? { ...prev, executing: true, executeError: null, executeMessage: null }
        : prev,
    );
    try {
      const result =
        await codexInstanceService.executeCodexInstanceLaunchCommand(
          launchModal.instanceId,
          selectedTerminal,
          customCommand,
        );
      setLaunchModal((prev) =>
        prev
          ? {
              ...prev,
              executing: false,
              executeMessage: result,
            }
          : prev,
      );
    } catch (error) {
      setLaunchModal((prev) =>
        prev
          ? {
              ...prev,
              executing: false,
              executeError: String(error),
            }
          : prev,
      );
    }
  };

  useEffect(() => {
    const instanceId = launchModal?.instanceId;
    if (!instanceId || launchModal.executing) return;
    let disposed = false;
    setLaunchModal((prev) =>
      prev
        ? {
            ...prev,
            preparing: true,
            copied: false,
            executeMessage: null,
            executeError: null,
          }
        : prev,
    );
    void codexInstanceService
      .getCodexInstanceLaunchCommand(instanceId, selectedTerminal)
      .then((launchInfo) => {
        if (disposed) return;
        setLaunchModal((prev) =>
          prev && prev.instanceId === instanceId
            ? {
                ...prev,
                baseLaunchCommand: launchInfo.launchCommand,
                preparing: false,
              }
            : prev,
        );
      })
      .catch((error) => {
        if (disposed) return;
        setLaunchModal((prev) =>
          prev && prev.instanceId === instanceId
            ? {
                ...prev,
                preparing: false,
                executeError: String(error).replace(/^Error:\s*/, ""),
              }
            : prev,
        );
      });
    return () => {
      disposed = true;
    };
  }, [launchModal?.instanceId, selectedTerminal]);

  const handleSyncAllLocalRecords = async () => {
    if (syncingAllRecords) return;

    try {
      const latestInstances = await instanceStore.refreshInstances();
      if (latestInstances.length < 2) {
        setSyncRecordsMessage({
          text: t(
            "codex.instances.syncAllRecords.needTwo",
            "至少需要两个实例才能同步记录",
          ),
          tone: "error",
        });
        return;
      }

      const runningCount = latestInstances.filter(
        (instance) => instance.running,
      ).length;
      if (runningCount > 0) {
        setSyncRecordsMessage({
          text: t(
            "codex.instances.syncAllRecords.closeFirst",
            "请先关闭所有 Codex 实例后再同步记录，避免运行中的实例把旧记录写回。",
          ),
          tone: "error",
        });
        return;
      }

      const confirmed = await confirmDialog(
        t("codex.instances.syncAllRecords.confirmMessage"),
        {
          title: t("codex.instances.syncAllRecords.title", "同步所有实例记录"),
          okLabel: t("common.confirm", "确认"),
          cancelLabel: t("common.cancel", "取消"),
        },
      );
      if (!confirmed) return;

      setSyncingAllRecords(true);
      setSyncRecordsMessage(null);
      const summary = await instanceStore.syncThreadsAcrossInstances();
      setSyncRecordsMessage({ text: summary.message });
    } catch (error) {
      setSyncRecordsMessage({ text: String(error), tone: "error" });
    } finally {
      setSyncingAllRecords(false);
    }
  };

  const handleToggleAutoSyncAllRecords = async () => {
    if (!defaultInstance || autoSyncUpdating) return;

    const nextAutoSyncThreads = !Boolean(defaultInstance.autoSyncThreads);
    setAutoSyncUpdating(true);
    setSyncRecordsMessage(null);
    try {
      await instanceStore.updateInstance({
        instanceId: defaultInstance.id,
        autoSyncThreads: nextAutoSyncThreads,
      });
      setSyncRecordsMessage({
        text: nextAutoSyncThreads
          ? t(
              "codex.instances.syncAllRecords.autoEnabled",
              "已开启自动同步所有实例记录",
            )
          : t(
              "codex.instances.syncAllRecords.autoDisabled",
              "已关闭自动同步所有实例记录",
            ),
      });
    } catch (error) {
      setSyncRecordsMessage({ text: String(error), tone: "error" });
    } finally {
      setAutoSyncUpdating(false);
    }
  };

  const syncAllRecordsSettingsButton = (
    <div className="codex-sync-records-actions">
      {storeAccounts.length > 0 && (
        <button type="button" className="btn btn-secondary icon-only"
          title={t("codex.accountAlias.edit")} aria-label={t("codex.accountAlias.edit")}
          aria-expanded={editingAlias} onClick={() => setEditingAlias(open => !open)}>
          <Pencil size={16} />
        </button>
      )}
      <button type="button" className="btn btn-secondary icon-only"
        disabled={!instanceStore.instances.length}
        onClick={() => setShowResumeSettings(true)}
        title={t("codex.instances.sessionResume.title")}
        aria-label={t("codex.instances.sessionResume.title")}>
        <Play size={16} />
      </button>
      <button
        type="button"
        className="btn btn-secondary icon-only"
        onClick={() => setShowSyncSettingsModal(true)}
        title={t(
          "codex.instances.syncAllRecords.settingsTitle",
          "实例记录设置",
        )}
        aria-label={t(
          "codex.instances.syncAllRecords.settingsTitle",
          "实例记录设置",
        )}
      >
        <Settings size={16} />
      </button>
    </div>
  );

  // An unbound default profile still has a local desktop sign-in. Display it
  // separately from the binding so this never changes launch behavior.
  const showLocalDefaultAccount = defaultInstance &&
    (defaultInstance.followLocalAccount || !defaultInstance.bindAccountId);
  const localDisplayAccount = (localDisplayId
    ? storeAccounts.find((account) => account.id === localDisplayId)
    : null) ?? (defaultInstance?.followLocalAccount ? currentAccount : null);

  const localName = localDisplayAccount && showLocalDefaultAccount
    ? maskSensitiveValue(resolvePresentation(localDisplayAccount).displayName || localDisplayAccount.email, isPrivacyModeEnabledByDefault())
    : null;

  const cliLaunchAccount = launchModal?.accountId ? accountMap.get(launchModal.accountId) : undefined;
  const cliLaunchAccountLabel = cliLaunchAccount
    ? maskSensitiveValue(
        resolvePresentation(cliLaunchAccount).displayName || cliLaunchAccount.email,
        isPrivacyModeEnabledByDefault(),
      )
    : undefined;

  return (
    <>
      <div className="codex-instances-content">
        {syncRecordsMessage && (
          <div
            className={`action-message${syncRecordsMessage.tone ? ` ${syncRecordsMessage.tone}` : ""}`}
          >
            <span className="action-message-text">
              {syncRecordsMessage.text}
            </span>
            <button
              className="action-message-close"
              onClick={() => setSyncRecordsMessage(null)}
              aria-label={t("common.close", "关闭")}
            >
              <X size={14} />
            </button>
          </div>
        )}
        {(editingAlias || localName) && (
          <div className="codex-alias-toolbar">
            {editingAlias && (
              <CodexAccountAliasEditor accounts={storeAccounts} renderBadge={renderCodexPlanBadge}
                onClose={() => setEditingAlias(false)}
                mask={value => maskSensitiveValue(value, isPrivacyModeEnabledByDefault())} />
            )}
            {localName && localDisplayAccount && (
              <div className="codex-instance-signin">
                <span>{t(defaultInstance?.followLocalAccount ? 'codex.instances.followingLocal' : 'codex.instances.localSignIn')}</span>
                <strong title={localName}>{localName}</strong>
                {renderCodexPlanBadge(localDisplayAccount)}
              </div>
            )}
          </div>
        )}
        <PlatformInstancesContent
          instanceStore={instanceStore}
          accounts={accountsWithDisplayName}
          serviceModelScope={serviceModelScope}
          fetchAccounts={fetchAccounts}
          renderAccountQuotaPreview={renderCodexQuotaPreview}
          renderAccountBadge={renderCodexPlanBadge}
          getAccountSearchText={(account) => {
            const presentation = resolvePresentation(account);
            const providerText = isCodexApiKeyAccount(account)
              ? resolveApiProviderDisplayName(account)
              : "";
            return `${presentation.displayName} ${presentation.planLabel} ${providerText} ${account.api_base_url || ''}`;
          }}
          appType="codex"
          isSupported={isSupportedPlatform}
          unsupportedTitleKey="common.shared.instances.unsupported.title"
          unsupportedTitleDefault="暂不支持当前系统"
          unsupportedDescKey="codex.instances.unsupported.desc"
          unsupportedDescDefault="Codex 应用多开仅支持 macOS 和 Windows。"
          onInstanceStarted={handleInstanceStarted}
          onBeforeStart={handleBeforeStart}
          resolveStartSuccessMessage={(instance) =>
            (instance.launchMode ?? "app") === "cli"
              ? t("instances.messages.launchPrepared", "启动命令已准备")
              : t("instances.messages.started", "实例已启动")
          }
          toolbarExtraActions={syncAllRecordsSettingsButton}
        />
      </div>

      {showResumeSettings && (
        <CodexSessionResumeDialog instances={instanceStore.instances} onClose={() => setShowResumeSettings(false)} />
      )}

      {showSyncSettingsModal && (
        <div className="codex-sync-settings-overlay">
          <div
            className="codex-sync-settings-modal"
            onClick={(event) => event.stopPropagation()}
          >
            <div className="codex-sync-settings-header">
              <div>
                <div className="codex-sync-settings-title">
                  {t(
                    "codex.instances.syncAllRecords.settingsTitle",
                    "实例记录设置",
                  )}
                </div>
                <div className="codex-sync-settings-subtitle">
                  {t(
                    "codex.instances.syncAllRecords.settingsSubtitle",
                    "管理 Codex 多实例记录同步方式",
                  )}
                </div>
              </div>
              <button
                className="codex-sync-settings-close"
                onClick={() => setShowSyncSettingsModal(false)}
                aria-label={t("common.close", "关闭")}
              >
                <X size={16} />
              </button>
            </div>
            <div className="codex-sync-settings-body">
              <div className="codex-sync-settings-section">
                <div className="codex-sync-settings-section-header">
                  <Settings size={15} />
                  <span>
                    {t(
                      "codex.instances.syncAllRecords.settingsSection",
                      "同步设置",
                    )}
                  </span>
                </div>
                <div className="codex-sync-settings-row">
                  <div className="codex-sync-settings-row-label">
                    <span>
                      {t(
                        "codex.instances.syncAllRecords.action",
                        "同步所有实例记录",
                      )}
                    </span>
                  </div>
                  <div className="codex-sync-settings-row-control">
                    <button
                      className="codex-sync-settings-action"
                      onClick={handleSyncAllLocalRecords}
                      disabled={syncingAllRecords}
                    >
                      <RefreshCw
                        size={14}
                        className={syncingAllRecords ? "icon-spin" : ""}
                      />
                      <span>
                        {syncingAllRecords
                          ? t("common.syncing")
                          : t(
                              "codex.instances.syncAllRecords.action",
                              "同步所有实例记录",
                            )}
                      </span>
                    </button>
                  </div>
                </div>
                <div className="codex-sync-settings-row">
                  <div className="codex-sync-settings-row-label">
                    <span>
                      {t(
                        "codex.instances.syncAllRecords.autoAction",
                        "自动同步所有实例记录",
                      )}
                    </span>
                  </div>
                  <div className="codex-sync-settings-row-control">
                    <label className="codex-sync-settings-switch">
                      <input
                        type="checkbox"
                        checked={Boolean(defaultInstance?.autoSyncThreads)}
                        disabled={!defaultInstance || autoSyncUpdating}
                        onChange={handleToggleAutoSyncAllRecords}
                      />
                      <span className="codex-sync-settings-switch-slider" />
                    </label>
                  </div>
                </div>
                <div className="codex-sync-settings-hint">
                  {t("codex.instances.syncAllRecords.autoDesc")}
                </div>
              </div>
            </div>
          </div>
        </div>
      )}

      {launchModal && (
        <CodexCliLaunchDialog
          subjectLabel={t("instances.columns.instance", "实例")}
          subjectValue={launchModal.instanceName}
          statusMessage={launchModal.switchMessage}
          account={cliLaunchAccount && cliLaunchAccountLabel ? {
            label: cliLaunchAccountLabel,
            badge: renderCodexPlanBadge(cliLaunchAccount),
          } : undefined}
          displayWorkingDir={launchModal.workingDir ?? undefined}
          terminal={selectedTerminal}
          terminalOptions={terminalOptions}
          onTerminalChange={setSelectedTerminal}
          command={launchModal.baseLaunchCommand}
          preparing={launchModal.preparing}
          copied={launchModal.copied}
          executing={launchModal.executing}
          successMessage={launchModal.executeMessage}
          errorMessage={launchModal.executeError}
          onBack={() => setLaunchModal(null)}
          onClose={() => setLaunchModal(null)}
          onCopy={handleCopyLaunchCommand}
          onExecute={(command) => void handleExecuteInTerminal(command)}
        />
      )}
      {launchPreview && (
        <CodexLaunchPreviewModal
          account={activeLaunchPreviewAccount}
          accountLabel={launchPreview.accountLabel}
          accountMetaLabel={
            launchPreview.instance.bindAccountId === CODEX_API_SERVICE_BIND_ID
              ? t("codex.apiSwitchNotice.type.apiKey", "API 密钥")
              : undefined
          }
          summary={
            activeLaunchPreviewAccount
              ? resolveLaunchPreviewSummary?.(activeLaunchPreviewAccount)
              : launchPreview.instance.bindAccountId ===
                  CODEX_API_SERVICE_BIND_ID
                ? localAccessLaunchPreviewSummary
                : undefined
          }
          actions={
            activeLaunchPreviewAccount
              ? resolveLaunchPreviewActions?.(activeLaunchPreviewAccount)
              : launchPreview.instance.bindAccountId ===
                  CODEX_API_SERVICE_BIND_ID
                ? localAccessLaunchPreviewActions
                : undefined
          }
          instanceId={launchPreview.instance.id}
          instanceLabel={
            launchPreview.instance.isDefault
              ? t("instances.defaultName", "默认实例")
              : launchPreview.instance.name || launchPreview.instance.id
          }
          mode="instance"
          serviceModelScope={serviceModelScope}
          onClose={closeLaunchPreview}
          onExecute={executeLaunchPreview}
        />
      )}
    </>
  );
}
