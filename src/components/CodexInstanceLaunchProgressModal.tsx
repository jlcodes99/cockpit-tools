import { DialogSurface } from './DialogFrame';
import { useCodexCountryProgress } from './useCodexCountryProgress';
import { countryProgressLines } from '../utils/codexCountryProgress';
import { codexCountryErrorKey, codexCountryErrorValues } from '../utils/codexProxyCountry';
import { resolveCodexAccountDisplayName } from "../utils/codexAccountDisplayName";
import { codexPathRecoveryKey, withCodexPathRecovery } from '../stores/useCodexPathRecoveryStore';
import { isCodexLaunchCancelled } from '../utils/codexLaunchCancellation';
import { codexLaunchExcludedPids, isCodexLaunchUnconfirmed } from "../utils/codexLaunchConfirmation";
import { useCodexLaunchConfirmation } from "./useCodexLaunchConfirmation";
import { useCallback, useEffect, useMemo, useRef, useState, type SetStateAction } from "react";
import { updateLaunchProgress } from "./codex/launchProgressStack";
import { createPortal } from "react-dom";
import {
  AlertTriangle,
  Check,
  Circle,
  Info,
  Minus,
  RefreshCw,
  X,
} from "lucide-react";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import { CODEX_API_SERVICE_BIND_ID, buildCodexProviderGatewayBindId, type CodexInstanceModelRouting, type InstanceLaunchMode } from "../types/instance";
import * as codexInstanceService from "../services/codexInstanceService";
import * as codexLocalAccessService from "../services/codexLocalAccessService";
import { useCodexAccountStore } from "../stores/useCodexAccountStore";
import { useCodexInstanceStore } from "../stores/useCodexInstanceStore";
import type {
  CodexInstanceAccountConflict,
  CodexInstanceRuntimeOwner,
} from "../utils/codexInstanceLaunchConflict";
import { conciseCodexCredentialFailure } from "../utils/codexCredentialProgress";
import { presentProxyEnginePrerequisite, proxyEnginePrerequisiteKey } from "../utils/codexProxyEnginePrerequisite";
import { requestCodexOpenAddAccount } from "../utils/codexAddAccountRequest";
import type { CodexSwitchAuthFailure } from "../utils/codexSwitchAuthFailure";
import { parseCodexSwitchAuthFailure } from "../utils/codexSwitchAuthFailure";
import { presentWindowsOperationError } from "../utils/windowsOperationDialog";
import { parseWindowsOperationError } from "../utils/windowsOperationError";
import {
  mapCodexSwitchProgressToLaunch,
  shouldDispatchSwitchedCli,
  codexLaunchCanEditProxy,
  codexLaunchErrorKey,
  type CodexLaunchOperation,
  type CodexLaunchStepId,
  type CodexLaunchStepStatus,
} from "../utils/codexLaunchProgress";
import { CodexProxyCountryReset } from "./codex/CodexProxyCountryReset";
import { CodexRecoveryResults, type DesktopResumeResult } from "./codex/CodexRecoveryResults";
import { openProxyManagement } from "../utils/proxyManagementNavigation";
import "./CodexSwitchProgressModal.css";
import "./CodexInstanceLaunchProgressModal.css";

type LaunchStepId = CodexLaunchStepId;
type LaunchStepStatus = CodexLaunchStepStatus;
type LaunchStatus =
  | "running"
  | "conflict"
  | "completed"
  | "cancelled"
  | "auth-required"
  | "unconfirmed"
  | "error";

interface LaunchProgressPayload {
  type?: "start" | "conflict" | "complete" | "cancelled" | "error" | "resumeObserved";
  instanceId?: string;
  instanceName?: string;
  isDefault?: boolean;
  progress?: number;
  step?: LaunchStepId;
  stepStatus?: LaunchStepStatus;
  details?: Record<string, unknown>;
  conflict?: CodexInstanceAccountConflict;
  error?: string;
  authFailure?: CodexSwitchAuthFailure | null;
  canRetry?: boolean;
  transferConflictingAccount?: boolean;
  expectedSwitchBinding?: string;
  pendingSwitch?: codexInstanceService.PendingCodexSwitch;
  accountId?: string;
  operation?: CodexLaunchOperation;
  launchMode?: InstanceLaunchMode;
  modelRouting?: CodexInstanceModelRouting;
  source?: "switch-service";
  cancelled?: boolean;
}

interface LaunchStepState {
  id: LaunchStepId;
  status: LaunchStepStatus;
  details: Record<string, unknown> & { desktopResumeResults?: DesktopResumeResult[] };
}

function isDesktopResumeWarning(status: unknown): boolean {
  if (Array.isArray(status)) {
    return status.some(row => !["native", "started", "observed", "changed", "approval", "skipped"].includes(row.status));
  }
  return typeof status === "string" && !["started", "deduplicated", "waiting", "batch"].includes(status);
}

interface LaunchProgressState {
  instanceId: string;
  instanceName: string;
  isDefault: boolean;
  progress: number;
  status: LaunchStatus;
  steps: LaunchStepState[];
  conflict?: CodexInstanceAccountConflict;
  error?: string;
  canEditProxy?: boolean;
  countryPolicyDamaged?: boolean;
  authFailure?: CodexSwitchAuthFailure | null;
  canRetry?: boolean;
  transferConflictingAccount?: boolean;
  expectedSwitchBinding?: string;
  pendingSwitch?: codexInstanceService.PendingCodexSwitch;
  accountId?: string;
  operation?: CodexLaunchOperation;
  launchMode?: InstanceLaunchMode;
  modelRouting?: CodexInstanceModelRouting;
  cancelled?: boolean;
  source?: "switch-service";
  excludedPids?: number[];
}

const STEP_IDS: LaunchStepId[] = [
  "checkInstance",
  "checkAccount",
  "checkOccupancy",
  "stopPrevious",
  "prepareCredentials",
  "writeProfile",
  "checkProxyCountry",
  "startClient",
];

function createState(payload: LaunchProgressPayload): LaunchProgressState {
  return {
    instanceId: payload.instanceId || "",
    instanceName: payload.instanceName || "",
    isDefault: payload.isDefault === true,
    progress: payload.progress ?? 2,
    status: "running",
    steps: STEP_IDS.map((id) => ({ id, status: id === "checkProxyCountry" ? "skipped" : "pending", details: {} })),
    transferConflictingAccount: payload.transferConflictingAccount === true,
    expectedSwitchBinding: payload.expectedSwitchBinding,
    pendingSwitch: payload.pendingSwitch,
    accountId: payload.accountId,
    operation: payload.operation || "instance-launch",
    launchMode: payload.launchMode,
    modelRouting: payload.modelRouting,
    source: payload.source,
  };
}

function optionalTimestamp(value: unknown): number | null {
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

function optionalBoolean(value: unknown): boolean | null {
  return typeof value === "boolean" ? value : null;
}

export function CodexInstanceLaunchProgressModal() {
  const { t, i18n } = useTranslation();
  const [entries, setEntries] = useState<LaunchProgressState[]>([]);
  const state = entries[entries.length - 1] ?? null;
  const setState = useCallback((update: SetStateAction<LaunchProgressState | null>, id?: string) => {
    setEntries((current) => updateLaunchProgress(current, update, id));
  }, []);
  useCodexCountryProgress(setState);
  const [actionBusy, setActionBusy] = useState<"locate" | "transfer" | "cancel" | null>(
    null,
  );
  const [retryBusy, setRetryBusy] = useState<"retry" | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [apiActionBusy, setApiActionBusy] = useState(false);
  const accounts = useCodexAccountStore((store) => store.accounts);
  const switchAndStartAccountId = useRef<string | null>(null);

  useEffect(() => {
    let disposed = false;
    let unlistenInstance: (() => void) | undefined;
    let unlistenSwitch: (() => void) | undefined;
    const applyPayload = (payload: LaunchProgressPayload) => {
      if (disposed || !payload.instanceId) return;
      const canEditProxy = payload.type === "error" && codexLaunchCanEditProxy(payload.error);
      const countryPolicyDamaged = codexCountryErrorKey(payload.error) === "codex.proxy.country.policyDamaged";
      if (payload.type === "error" && codexCountryErrorKey(payload.error)) {
        payload = { ...payload, step: "checkProxyCountry", stepStatus: "error",
          details: { ...payload.details, error: payload.error } };
      }
      const prerequisiteKey = payload.type === "error" ? proxyEnginePrerequisiteKey(payload.error) : null;
      if (prerequisiteKey) {
        presentProxyEnginePrerequisite(payload.error);
        payload = { ...payload, error: t(prerequisiteKey) };
      }
      const lifecycleKey = payload.type === "error" ? codexLaunchErrorKey(payload.error) : null;
      if (lifecycleKey) payload = { ...payload, error: t(lifecycleKey, codexCountryErrorValues(payload.error)) };
      if (payload.type === "complete") setActionError(null);
      setState((previous) => {
        if (payload.type === "resumeObserved") {
          const batch = payload.details?.desktopResumeBatch;
          const observed = payload.details?.observed;
          if (!previous || previous.instanceId !== payload.instanceId || !batch || !Array.isArray(observed)) return previous;
          const step = previous.steps.find(item => item.id === "startClient");
          if (step?.details.desktopResumeBatch !== batch || !step.details.desktopResumeResults) return previous;
          const ids = new Set(observed);
          const rows = step.details.desktopResumeResults.map(row =>
            ids.has(row.threadId) && ["submitted", "uncertain"].includes(row.status)
              ? { ...row, status: "observed", actionId: null } : row);
          return {
            ...previous,
            steps: previous.steps.map(item => item !== step ? item : {
              ...item,
              status: item.status === "warning" && !item.details.cliResumeError && !isDesktopResumeWarning(rows)
                ? "completed" : item.status,
              details: { ...item.details, desktopResumeResults: rows },
            }),
          };
        }
        // Terminal updates can arrive after the user dismissed the dialog.
        if (!previous && (payload.type === "complete" || (
          payload.step === "startClient" && payload.type !== "error" &&
          (payload.stepStatus === "completed" || payload.details?.desktopResumeStatus === "cancelled"
            || payload.details?.desktopResumeResults)
        ))) return previous;
        if (payload.type === "cancelled" || payload.cancelled === true) {
          if (!previous || previous.instanceId !== payload.instanceId) return previous;
          // Wait for the actual resume outcome. A request already sent to the
          // running desktop may have started before the cancellation arrived.
          if (previous.steps.some((step) => step.details.desktopResumeStatus)) return previous;
        }
        if (payload.type === "start") {
          setActionError(null);
          setRetryBusy(null);
          if (
            previous?.status === "running" && previous.operation === "switch-and-start" &&
            payload.instanceId === "__default__" &&
            payload.operation === "switch-and-start" &&
            payload.source !== "switch-service" &&
            (!payload.accountId ||
              !previous.accountId ||
              payload.accountId === previous.accountId ||
              payload.accountId === buildCodexProviderGatewayBindId(previous.accountId))
          ) {
            return {
              ...previous,
              progress: Math.max(previous.progress, payload.progress ?? 2),
              status: "running",
              source: payload.source,
            };
          }
          return createState(payload);
        }
        const base: LaunchProgressState =
          previous && previous.instanceId === payload.instanceId
            ? previous
            : createState(payload);
        const steps = payload.step
          ? base.steps.map((step) =>
              step.id === payload.step
                ? {
                    ...step,
                    status: (step.details.cliResumeError ||
                      (step.status === "warning" && step.details.desktopResumeResults && !payload.details?.desktopResumeResults) ||
                      isDesktopResumeWarning(payload.details?.desktopResumeStatus ?? step.details.desktopResumeStatus)) &&
                      payload.stepStatus === "completed"
                      ? "warning"
                      : payload.stepStatus || "running",
                    details: { ...step.details, ...(payload.details || {}) },
                  }
                : step,
            )
          : base.steps;
        if (payload.type === "conflict") {
          return {
            ...base,
            progress: payload.progress ?? base.progress,
            status: "conflict",
            steps,
            conflict: payload.conflict,
          };
        }
        if (payload.type === "complete") {
          return {
            ...base,
            progress: 100,
            status: "completed",
            steps: steps.map((step) => step.id === "startClient" && step.status !== "warning" && !step.details.cliResumeError
              ? { ...step, status: "completed", details: { ...step.details, error: undefined } } : step),
            error: undefined,
            authFailure: null,
          };
        }
        if (payload.type === "cancelled" || payload.cancelled === true) {
          return {
            ...base,
            status: "cancelled",
            error: undefined,
            cancelled: true,
          };
        }
        if (payload.type === "error") {
          const authFailure =
            payload.authFailure ?? parseCodexSwitchAuthFailure(payload.error);
          const isAuthRequired = authFailure !== null;
          const unconfirmed = isCodexLaunchUnconfirmed(payload.error);
          const countryFailed = steps.some(step => step.id === "checkProxyCountry" && step.status === "error");
          const markedSteps = steps.map((step) =>
            countryFailed && step.id !== "checkProxyCountry" && step.status === "running"
              ? { ...step, status: "pending" as const } :
            step.status === "running"
              ? {
                  ...step,
                  status: isAuthRequired || unconfirmed
                    ? ("warning" as const)
                    : ("error" as const),
                  details: {
                    ...step.details,
                    error: payload.error || t("common.failed", "失败"),
                  },
                }
              : step,
          );
          return {
            ...base,
            status: unconfirmed ? "unconfirmed" : isAuthRequired ? "auth-required" : "error",
            excludedPids: unconfirmed ? codexLaunchExcludedPids(payload.error) : undefined,
            steps: markedSteps,
            error: unconfirmed ? undefined : payload.error || t("common.failed", "失败"),
            authFailure,
            canEditProxy: canEditProxy || (payload.error === undefined && base.canEditProxy),
            countryPolicyDamaged,
            canRetry: payload.canRetry ?? base.canRetry,
            transferConflictingAccount:
              payload.transferConflictingAccount ??
              base.transferConflictingAccount,
            expectedSwitchBinding: payload.expectedSwitchBinding ?? base.expectedSwitchBinding,
            pendingSwitch: payload.pendingSwitch ?? base.pendingSwitch,
            launchMode: payload.launchMode ?? base.launchMode,
            modelRouting: payload.modelRouting ?? base.modelRouting,
            cancelled: false,
          };
        }
        return {
          ...base,
          progress: payload.progress ?? base.progress,
          status: "running",
          steps,
        };
      }, payload.instanceId);
    };
    const handleWindowLaunchProgress = (event: Event) => {
      const payload = (event as CustomEvent<LaunchProgressPayload>).detail;
      if (!payload?.instanceId) return;
      if (payload.operation === "switch-and-start") {
        if (payload.type === "start") {
          switchAndStartAccountId.current = payload.accountId || null;
        } else if (payload.type === "complete" || payload.type === "error" || payload.type === "cancelled") {
          switchAndStartAccountId.current = null;
        }
      }
      applyPayload(payload);
    };
    window.addEventListener(
      "codex:instance-launch-progress",
      handleWindowLaunchProgress as EventListener,
    );
    void listen<LaunchProgressPayload>("codex:instance-launch-progress", (event) => {
      const payload = event.payload;
      applyPayload(payload);
      // A launch can stop after writing the new credentials and binding.
      if (!disposed && payload.pendingSwitch && (payload.type === "error" || payload.type === "cancelled")) {
        void useCodexInstanceStore.getState().refreshInstances();
      }
    }).then((cleanup) => {
      if (disposed) cleanup();
      else unlistenInstance = cleanup;
    });
    void listen<Record<string, unknown>>("codex:switch-progress", (event) => {
      const accountId =
        typeof event.payload.accountId === "string" ? event.payload.accountId : null;
      if (!accountId || switchAndStartAccountId.current !== accountId) return;
      const payload = mapCodexSwitchProgressToLaunch(event.payload);
      if (payload?.type === "cancelled") switchAndStartAccountId.current = null;
      if (payload) applyPayload(payload);
    }).then((cleanup) => {
      if (disposed) cleanup();
      else unlistenSwitch = cleanup;
    });
    return () => {
      disposed = true;
      window.removeEventListener(
        "codex:instance-launch-progress",
        handleWindowLaunchProgress as EventListener,
      );
      unlistenInstance?.();
      unlistenSwitch?.();
    };
  }, [t]);

  const confirmation = useCodexLaunchConfirmation(state?.status === "unconfirmed" ? state : null, (target) => {
    setActionError(null);
    setState((previous) => previous !== target ? previous : {
      ...previous, status: "completed", progress: 100, error: undefined, authFailure: null,
      steps: previous.steps.map((step) => step.id === "startClient"
        ? { ...step, status: "completed", details: {} } : step),
    }, target.instanceId);
  });

  const desktopDetails = state?.steps.find((step) => step.id === "startClient")?.details;
  const desktopResumeStatus = desktopDetails?.desktopResumeStatus;
  const keepDesktopResumeResult = typeof desktopResumeStatus === "string" && desktopResumeStatus !== "deduplicated";
  const [desktopResumeRetrying, setDesktopResumeRetrying] = useState<string | null>(null);
  const recoveryResults = useRef<HTMLDivElement>(null);
  const hasResults = !!desktopDetails?.desktopResumeResults;
  useEffect(() => {
    if (hasResults) recoveryResults.current?.scrollIntoView({ block: "start" });
  }, [hasResults, state?.instanceId]);

  const retryDesktopResume = async (retryId?: string) => {
    if (!state || desktopResumeRetrying) return;
    setDesktopResumeRetrying(retryId ?? "single");
    setActionError(null);
    try {
      const instanceId = state.instanceId;
      const outcome = await invoke<string>("codex_retry_desktop_resume", { instanceId, retryId });
      // A background observation can change a sibling row during a retry.
      // Only accept the result for the same outstanding action.
      setState((previous) => !previous || (previous !== state && (!retryId || previous.instanceId !== instanceId ||
        !previous.steps.some(step => step.details.desktopResumeResults?.some(row => row.actionId === retryId)))) ? previous : {
        ...previous,
        steps: previous.steps.map((step) => {
          if (step.id !== "startClient") return step;
          if (retryId && step.details.desktopResumeResults) {
            const retryable = ["clientNotReady", "turnNotReady", "notReady", "unavailableThread", "rejected"].includes(outcome);
            const rows = step.details.desktopResumeResults.map(row => row.actionId === retryId
              ? { ...row, status: outcome, actionId: retryable ? retryId : null } : row);
            const warning = step.details.cliResumeError || isDesktopResumeWarning(rows);
            return { ...step, status: warning ? "warning" : "completed",
              details: { ...step.details, desktopResumeResults: rows } };
          }
          return {
            ...step,
            status: isDesktopResumeWarning(outcome) ? "warning" : "completed",
            details: { ...step.details, desktopResumeStatus: outcome },
          };
        }),
      }, instanceId);
    } catch {
      setActionError(t("codex.desktopResume.unavailable"));
    } finally {
      setDesktopResumeRetrying(null);
    }
  };

  useEffect(() => {
    if (state?.status !== "completed") return;
    setActionBusy(null);
    void useCodexInstanceStore.getState().refreshInstances();
    if (keepDesktopResumeResult) return;
    const timer = window.setTimeout(() => setState(null, state.instanceId), 1600);
    return () => window.clearTimeout(timer);
  }, [state?.status, state?.instanceId, keepDesktopResumeResult, setState]);

  const relativeTime = useMemo(
    () =>
      new Intl.RelativeTimeFormat(i18n.resolvedLanguage || i18n.language, {
        numeric: "auto",
      }),
    [i18n.language, i18n.resolvedLanguage],
  );

  if (!state) return null;

  const instanceLabel = state.isDefault
    ? t("instances.defaultName", "默认实例")
    : state.instanceName || state.instanceId;
  const formatExpiry = (expiresAt: number | null) => {
    if (expiresAt === null) {
      return t("codex.switchProgress.detail.expiryUnknown");
    }
    const diffSeconds = expiresAt - Math.floor(Date.now() / 1000);
    const absoluteSeconds = Math.abs(diffSeconds);
    let unit: Intl.RelativeTimeFormatUnit = "minute";
    let divisor = 60;
    if (absoluteSeconds >= 36 * 60 * 60) {
      unit = "day";
      divisor = 24 * 60 * 60;
    } else if (absoluteSeconds >= 90 * 60) {
      unit = "hour";
      divisor = 60 * 60;
    }
    const relativeValue =
      diffSeconds < 0
        ? Math.floor(diffSeconds / divisor)
        : Math.max(1, Math.ceil(diffSeconds / divisor));
    return t("codex.switchProgress.detail.expiresAt", {
      time: new Date(expiresAt * 1000).toLocaleString(),
      relative: relativeTime.format(relativeValue, unit),
    });
  };
  const ownerLabel = (owner: CodexInstanceRuntimeOwner) =>
    owner.isDefault
      ? t("instances.defaultName", "默认实例")
      : owner.instanceName || owner.instanceId;
  const authFailure =
    state.status === "auth-required" ? state.authFailure : null;
  const windowsOperationError = state.error
    ? parseWindowsOperationError(state.error)
    : null;
  const isApiOnlyAuthFailure = authFailure?.apiOnlyAvailable === true;
  const accountId =
    authFailure?.accountId ||
    state.accountId ||
    (typeof state.steps.find((step) => step.id === "checkAccount")?.details
      .accountId === "string"
      ? String(
          state.steps.find((step) => step.id === "checkAccount")?.details
            .accountId,
        )
      : null);
  const account = accountId
    ? accounts.find((item) => item.id === accountId)
    : null;
  const accountLabel = resolveCodexAccountDisplayName(account ?? { id: accountId ?? "" }, t("common.apiKeyAccount"));
  const authReason = authFailure
    ? authFailure.reasonCode === "refresh_token_expired"
        ? t("codex.authError.refreshTokenExpired")
        : authFailure.reasonCode === "refresh_token_invalidated"
          ? t("codex.authError.refreshTokenInvalidated")
          : authFailure.reasonCode === "id_token_unavailable"
            ? t("codex.switchAuth.idTokenUnavailable")
            : t("codex.authError.invalidGrant")
    : "";
  const authTechnicalReason = authFailure
    ? conciseCodexCredentialFailure(authFailure.message)
    : "";
  const stepDetails = (step: LaunchStepState): string[] => {
    if (step.status === "pending") {
      return [t("codex.switchProgress.detail.waiting")];
    }
    switch (step.id) {
      case "checkProxyCountry":
        return step.status === "skipped" ? [t("codex.proxy.country.notRequired")] : countryProgressLines(step.details, t);
      case "checkInstance":
        return step.details.userDataDir
          ? [String(step.details.userDataDir)]
          : [t("instances.accountLease.detail.checkingInstance")];
      case "checkAccount": {
        if (step.status === "skipped") {
          return [t("instances.accountLease.detail.noOAuthAccount")];
        }
        const lines = step.details.accountEmail
          ? [resolveCodexAccountDisplayName(account ?? { id: accountId ?? "", email: String(step.details.accountEmail) }, t("common.apiKeyAccount"))]
          : [t("instances.accountLease.detail.checkingAccount")];
        const accessExpiry = optionalTimestamp(
          step.details.accessTokenExpiresAt,
        );
        if (accessExpiry !== null) {
          lines.push(`access_token：${formatExpiry(accessExpiry)}`);
        }
        if (optionalBoolean(step.details.accessTokenRefreshDue) === true) {
          lines.push(
            `access_token：${t("codex.switchProgress.detail.refreshNeeded")}`,
          );
        }
        if (optionalBoolean(step.details.knownRefreshFailure) === true) {
          lines.push(t("codex.switchProgress.detail.refreshFailed"));
          const failure = conciseCodexCredentialFailure(
            step.details.refreshFailure,
          );
          if (failure) {
            lines.push(`${t("codex.switchAuth.reasonLabel")}：${failure}`);
          }
        }
        return lines;
      }
      case "checkOccupancy":
        return step.status === "warning"
          ? [t("instances.accountLease.detail.accountInUse")]
          : [t("instances.accountLease.detail.accountAvailable")];
      case "stopPrevious": {
        const owners = Array.isArray(step.details.owners)
          ? (step.details.owners as CodexInstanceRuntimeOwner[])
          : [];
        if (step.status === "skipped") {
          return [t("instances.accountLease.detail.transferSkipped")];
        }
        return owners.length
          ? [
              t("instances.accountLease.detail.stoppingOwners", {
                owners: owners.map(ownerLabel).join(" · "),
              }),
            ]
          : [t("instances.accountLease.detail.stoppingPrevious")];
      }
      case "prepareCredentials": {
        const refreshRequired =
          optionalBoolean(step.details.refreshRequired) === true;
        const knownRefreshFailure =
          optionalBoolean(step.details.knownRefreshFailure) === true;
        const failure = conciseCodexCredentialFailure(
          step.details.error || step.details.refreshFailure,
        );
        if (step.status === "error" || knownRefreshFailure) {
          return [
            t("codex.switchProgress.detail.refreshFailed"),
            ...(failure
              ? [`${t("codex.switchAuth.reasonLabel")}：${failure}`]
              : []),
          ];
        }
        if (step.status === "running") {
          return [
            refreshRequired
              ? t("codex.switchProgress.detail.refreshingTokens")
              : t("codex.switchProgress.detail.tokenValid"),
          ];
        }
        return [
          refreshRequired
            ? optionalBoolean(step.details.tokenGenerationChanged) === true
              ? t("codex.switchProgress.detail.refreshCompleted")
              : t("codex.switchProgress.detail.refreshResultReused")
            : t("codex.switchProgress.detail.tokenValid"),
        ];
      }
      case "writeProfile":
        return [t("instances.accountLease.detail.profileReady"),
          ...(step.details.sessionMaintenanceDeferred ? [
            typeof step.details.projectRecoveryDeferredMessage === "string"
              ? step.details.projectRecoveryDeferredMessage
              : t("codex.launchConfirmation.maintenanceDeferred"),
          ] : [])];
      case "startClient":
        if (state.status === "unconfirmed") return [t("codex.launchConfirmation.description")];
        if (step.details.desktopResumeResults) return [t("codex.activeSwitch.results")];
        if (typeof step.details.desktopResumeStatus === "string") {
          return [t(`codex.desktopResume.${desktopResumeRetrying ? "waiting" : step.details.desktopResumeStatus}`)];
        }
        if (step.details.cliResumeStarted) return [t("instances.accountLease.detail.cliResumeStarted")];
        if (typeof step.details.cliResumeError === "string")
          return [t("codex.switchProgress.detail.clientStartWarning"), step.details.cliResumeError];
        return step.details.launchMode === "cli"
          ? [t("instances.accountLease.detail.cliPrepared")]
          : [t("instances.accountLease.detail.startingClient")];
    }
  };
  const statusIcon = (status: LaunchStepStatus) => {
    if (status === "running")
      return <RefreshCw size={13} className="loading-spinner" />;
    if (status === "completed") return <Check size={14} />;
    if (status === "warning") return <AlertTriangle size={13} />;
    if (status === "error") return <X size={13} />;
    if (status === "skipped") return <Minus size={13} />;
    return <Circle size={9} />;
  };
  const title = authFailure
    ? authFailure.apiOnlyAvailable
      ? t("codex.authError.badge")
      : t("codex.switchAuth.reauthorizeTitle")
    : state.status === "unconfirmed"
      ? t("codex.launchConfirmation.title")
    : state.status === "conflict"
      ? t("instances.accountLease.conflictTitle")
      : state.status === "completed"
        ? t("instances.accountLease.completedTitle")
        : state.status === "cancelled"
          ? t("instances.accountLease.cancelledTitle")
        : state.status === "error"
          ? t("instances.accountLease.failedTitle")
          : t("instances.accountLease.title");

  const performLocateOwner = async () => {
    const owner = state.conflict?.owners[0];
    if (!owner) return;
    if (owner.managed) {
      await codexInstanceService.openInstanceWindow(owner.instanceId);
    } else {
      const args = {
        pid: owner.pid,
        userDataDir: owner.userDataDir,
        isDefault: owner.isDefault,
      };
      await withCodexPathRecovery(() => invoke("codex_focus_runtime_owner", args), {
        key: codexPathRecoveryKey("codex_focus_runtime_owner", args),
      });
    }
  };
  const locateOwner = async () => {
    setActionBusy("locate");
    setActionError(null);
    try {
      await performLocateOwner();
    } catch (error) {
      if (isCodexLaunchCancelled(error)) return;
      if (
        presentWindowsOperationError({
          error,
          operation: "open_path",
          retry: performLocateOwner,
        })
      ) {
        return;
      }
      setActionError(String(error));
    } finally {
      setActionBusy(null);
    }
  };
  const continueInstanceLaunch = async (
    transferConflictingAccount = state.transferConflictingAccount,
    skipFailedStep?: LaunchStepId,
  ) => {
    const instance = await codexInstanceService.startInstance(state.instanceId, {
      transferConflictingAccount,
      expectedSwitchBinding: state.expectedSwitchBinding,
      pendingSwitch: state.pendingSwitch,
      skipFailedStep,
    });
    if (shouldDispatchSwitchedCli(instance, state)) {
      await codexInstanceService.executeCodexInstanceLaunchCommand(state.instanceId, undefined, undefined, { afterSwitch: true });
    } else {
      window.dispatchEvent(
        new CustomEvent("codex:instance-launch-transferred", { detail: { instance } }),
      );
    }
  };
  const performTransferAccount = () => continueInstanceLaunch(true);
  const transferAccount = async () => {
    setActionBusy("transfer");
    setActionError(null);
    try {
      await performTransferAccount();
    } catch (error) {
      setActionBusy(null);
      if (isCodexLaunchUnconfirmed(error)) return;
      if (
        presentWindowsOperationError({
          error,
          operation: "launch_app",
          summary: t("instances.accountLease.failedTitle"),
          retry: performTransferAccount,
          manualContinue: performTransferAccount,
        })
      ) {
        return;
      }
      setActionError(String(error).replace(/^Error:\s*/, ""));
    }
  };
  const retryLaunch = async () => {
    if (retryBusy) return;
    setRetryBusy("retry");
    setActionError(null);
    try {
      if (state.operation === "switch-and-start" && state.accountId) {
        await useCodexAccountStore.getState().switchAccount(state.accountId, {
          launchAfterSwitch: true,
          launchMode: state.launchMode,
          modelRouting: state.modelRouting,
        });
        if (state.launchMode === "cli") {
          await codexInstanceService.executeCodexInstanceLaunchCommand(state.instanceId, undefined, undefined, { afterSwitch: true });
        }
      } else {
        await continueInstanceLaunch();
      }
    } catch (error) {
      if (isCodexLaunchUnconfirmed(error)) return;
      const errorKey = codexLaunchErrorKey(error);
      setActionError(errorKey ? t(errorKey, codexCountryErrorValues(error)) : String(error).replace(/^Error:\s*/, ""));
    } finally {
      setRetryBusy(null);
    }
  };

  const failedStepId = state.source === "switch-service" || state.canEditProxy
    || state.steps.some(step =>
      (step.id === "checkProxyCountry" && step.status === "error")
      || (step.id === "prepareCredentials" && (step.status === "error" || step.status === "warning")
        && (state.pendingSwitch || state.accountId === CODEX_API_SERVICE_BIND_ID
          || state.expectedSwitchBinding === CODEX_API_SERVICE_BIND_ID))
    )
    ? undefined
    : state.steps.find((step) =>
        step.status === "error" || (step.status === "warning" && !step.details.sessionMaintenanceDeferred),
      )?.id;

  const cancelLaunch = async () => {
    if (!state || actionBusy === "cancel") return false;
    setActionBusy("cancel");
    setActionError(null);
    try {
      if (state.operation === "switch-and-start" && state.accountId && !desktopResumeStatus) {
        // 用户确认取消后立即结束页面卡片的 loading；后端命令继续负责在事务的
        // 安全检查点停止，避免 UI 必须等待慢任务完全返回才恢复可操作状态。
        window.dispatchEvent(
          new CustomEvent("codex-switch-progress", {
            detail: {
              type: "cancelled",
              accountId: state.accountId,
              cancelled: true,
            },
          }),
        );
        await invoke("codex_cancel_account_switch", { accountId: state.accountId });
      }
      await codexInstanceService.cancelInstanceStart(state.instanceId);
      return true;
    } catch (error) {
      setActionError(String(error).replace(/^Error:\s*/, ""));
      return false;
    } finally {
      setActionBusy(null);
    }
  };

  const closeLaunch = async () => {
    if (state.status === "running" && !(await cancelLaunch())) return;
    setState(null, state.instanceId);
  };

  const skipAndLaunch = async () => {
    if (!failedStepId || retryBusy) return;
    setRetryBusy("retry");
    setActionError(null);
    try {
      await continueInstanceLaunch(state.transferConflictingAccount, failedStepId);
    } catch (error) {
      if (isCodexLaunchUnconfirmed(error)) return;
      const errorKey = codexLaunchErrorKey(error);
      setActionError(errorKey ? t(errorKey, codexCountryErrorValues(error)) : String(error).replace(/^Error:\s*/, ""));
    } finally {
      setRetryBusy(null);
    }
  };


  const selectOtherAccount = () => {
    const instanceId = state.instanceId;
    setState(null, state.instanceId);
    window.dispatchEvent(
      new CustomEvent("codex:edit-instance-account", {
        detail: { instanceId },
      }),
    );
  };

  const reauthorizeAccount = () => {
    if (!accountId) return;
    setState(null, state.instanceId);
    window.dispatchEvent(
      new CustomEvent("app-request-navigate", { detail: "codex" }),
    );
    requestCodexOpenAddAccount(
      state.operation === "switch-and-start"
        ? {
            tab: "oauth",
            targetAccountId: accountId,
            retrySwitchAfterOAuth: true,
            retrySwitchAccountId: state.accountId,
            retrySwitchLaunchMode: state.launchMode,
            retrySwitchModelRouting: state.modelRouting,
            retrySwitchLaunchAfterSwitch: true,
          }
        : {
            tab: "oauth",
            targetAccountId: accountId,
            retryInstanceLaunchAfterOAuth: true,
            retryInstanceId: state.instanceId,
            retryInstanceLaunchPendingSwitch: state.pendingSwitch,
            retryInstanceExpectedSwitchBinding: state.expectedSwitchBinding,
          },
    );
  };

  const addAccountToApiService = async () => {
    if (!authFailure?.apiOnlyAvailable || !accountId || apiActionBusy) return;
    setApiActionBusy(true);
    setActionError(null);
    try {
      const result =
        await codexLocalAccessService.appendCodexLocalAccessAccounts([
          accountId,
        ]);
      if (!result.syncedAccountIds.includes(accountId)) {
        const skipped = result.skippedAccounts.find(
          (item) => item.accountId === accountId,
        );
        throw new Error(skipped?.reason || "not_available");
      }
      setState(null, state.instanceId);
      window.dispatchEvent(
        new CustomEvent("app-request-navigate", {
          detail: "codex-api-service",
        }),
      );
    } catch (error) {
      setActionError(
        t("codex.switchAuth.apiServiceAddFailed", {
          error: String(error).replace(/^Error:\s*/, ""),
        }),
      );
    } finally {
      setApiActionBusy(false);
    }
  };

  return createPortal(
    <div className="modal-overlay codex-switch-progress-overlay">
      <DialogSurface aria-labelledby="codex-launch-progress-title" className="modal-content codex-switch-progress-modal codex-instance-launch-modal">
        <div className="codex-switch-progress-header">
          <div
            className={`codex-switch-progress-icon ${
              state.status === "auth-required" || state.status === "unconfirmed"
                ? "warning"
                : state.status === "error"
                  ? "error"
                : state.status === "completed"
                  ? "completed"
                  : state.status === "cancelled"
                    ? "error"
                  : ""
            }`}
          >
            {state.status === "error" ||
            state.status === "conflict" ||
            state.status === "unconfirmed" ||
            state.status === "auth-required" ? (
              state.status === "error" && !isApiOnlyAuthFailure ? (
                <X size={19} />
              ) : (
                <AlertTriangle size={19} />
              )
            ) : state.status === "completed" ? (
              <Check size={19} />
            ) : state.status === "cancelled" ? (
              <X size={19} />
            ) : (
              <RefreshCw size={18} className="loading-spinner" />
            )}
          </div>
          <div className="codex-switch-progress-heading">
            <h2 id="codex-launch-progress-title">{title}</h2>
            <p>{authFailure ? accountLabel : instanceLabel}</p>
          </div>
          <button
            type="button"
            className="codex-switch-progress-close"
            onClick={() => void closeLaunch()}
            disabled={retryBusy !== null || actionBusy !== null || apiActionBusy}
            aria-label={t("common.close", "关闭")}
            title={t("common.close", "关闭")}
          >
            <X size={18} />
          </button>
        </div>

        <div className="codex-switch-progress-overview">
          <div className="codex-switch-progress-stage-row">
            <span>{t("instances.accountLease.progress")}</span>
            <span>{Math.round(state.progress)}%</span>
          </div>
          <div className="codex-switch-progress-track">
            <div
              className={`codex-switch-progress-bar ${state.status === "auth-required" || state.status === "unconfirmed" ? "warning" : state.status === "error" ? "error" : ""}`}
              style={{ width: `${state.progress}%` }}
            />
          </div>
        </div>

        <div className="codex-switch-progress-body">
          {state.status === "conflict" && state.conflict && (
            <div className="codex-instance-account-conflict">
              <Info size={16} />
              <div>
                <strong>
                  {t("instances.accountLease.conflictAccount", {
                    account: state.conflict.accountEmail,
                  })}
                </strong>
                <p>
                  {t("instances.accountLease.conflictDescription", {
                    owners: state.conflict.owners.map(ownerLabel).join(" · "),
                  })}
                </p>
              </div>
            </div>
          )}
          <div className="codex-switch-step-list">
            {state.steps.map((step) => {
              const detailLines = stepDetails(step);
              const failureValue = step.details.error || state.error;
              const failureKey = codexLaunchErrorKey(failureValue);
              const failure =
                step.status === "error"
                  ? failureKey ? t(failureKey, codexCountryErrorValues(failureValue)) : conciseCodexCredentialFailure(failureValue)
                  : null;
              const renderedDetailLines =
                failure && !detailLines.some((line) => line.includes(failure))
                  ? [
                      ...detailLines,
                      `${t("codex.switchAuth.reasonLabel")}：${failure}`,
                    ]
                  : detailLines;
              return (
                <div
                  key={step.id}
                  className={`codex-switch-step ${step.status}`}
                >
                  <div className="codex-switch-step-rail">
                    <span className="codex-switch-step-icon">
                      {statusIcon(step.status)}
                    </span>
                  </div>
                  <div className="codex-switch-step-content">
                    <div className="codex-switch-step-title-row">
                      <strong>
                        {t(`instances.accountLease.steps.${step.id}`)}
                      </strong>
                      <span>
                        {step.id === "startClient" && step.status === "warning" && step.details.desktopResumeStatus
                          ? t(step.details.desktopResumeResults?.some(row =>
                            ["uncertain", "submitted", "turnNotReady", "notReady", "clientNotReady", "unavailable"].includes(row.status))
                            ? "codex.activeSwitch.pendingSessions" : "codex.activeSwitch.attention")
                          : t(`codex.switchProgress.status.${step.status}`)}
                      </span>
                    </div>
                    <div className="codex-switch-step-details" ref={step.details.desktopResumeResults ? recoveryResults : undefined}>
                      {renderedDetailLines.map((line, index) => (
                        <span key={`${step.id}-${index}`}>{line}</span>
                      ))}
                      {step.details.desktopResumeResults && (
                        <CodexRecoveryResults
                          rows={step.details.desktopResumeResults}
                          completed={state.status === "completed"}
                          retrying={desktopResumeRetrying}
                          onRetry={retryDesktopResume}
                        />
                      )}
                    </div>
                  </div>
                </div>
              );
            })}
          </div>
          {state.status === "unconfirmed" && confirmation.error && (
            <div className="codex-switch-progress-error" role="alert">
              {t(`codex.launchConfirmation.${confirmation.error}`)}
            </div>
          )}
          {authFailure && (
            <div className="codex-switch-auth-summary">
              <p>
                {authFailure.apiOnlyAvailable
                  ? t("codex.switchAuth.apiTokenUsableDescription")
                  : t("codex.switchAuth.reauthorizeDescription")}
              </p>
              <div className="codex-switch-auth-reason" role="alert">
                <strong>{t("codex.switchAuth.reasonLabel")}</strong>
                <span>{authReason}</span>
                {authTechnicalReason && (
                  <small className="codex-switch-auth-technical-reason">
                    {authTechnicalReason}
                  </small>
                )}
              </div>
              {authFailure.apiOnlyAvailable &&
                authFailure.accessTokenExpiresAt && (
                  <div className="codex-switch-auth-expiry">
                    {t("codex.switchAuth.accessTokenExpiry", {
                      time: new Date(
                        authFailure.accessTokenExpiresAt * 1000,
                      ).toLocaleString(),
                    })}
                  </div>
                )}
              {actionError && (
                <div className="codex-switch-progress-error" role="alert">
                  {actionError}
                </div>
              )}
            </div>
          )}
          {!authFailure && (state.error || actionError) && (
            <div className="codex-switch-progress-error">
              {actionError ||
                windowsOperationError?.originalReason ||
                state.error}
            </div>
          )}
          {state.countryPolicyDamaged && state.status === "error" && <CodexProxyCountryReset />}
        </div>

        {state.status === "running" && (
          <div className="codex-switch-progress-footer codex-instance-launch-footer">
            <button type="button" className="btn btn-secondary" onClick={() => void cancelLaunch()} disabled={actionBusy !== null}>
              {actionBusy === "cancel" && <RefreshCw size={14} className="loading-spinner" />}
              {desktopResumeStatus === "waiting" ? t("codex.desktopResume.cancel") : t("common.cancel", "取消")}
            </button>
            <button type="button" className="btn btn-secondary" onClick={() => void closeLaunch()} disabled={actionBusy !== null}>
              {t("common.close", "关闭")}
            </button>
          </div>
        )}

        {state.status === "cancelled" && (
          <div className="codex-switch-progress-footer codex-instance-launch-footer">
            <button type="button" className="btn btn-primary" onClick={() => setState(null, state.instanceId)}>
              {t("common.close", "关闭")}
            </button>
          </div>
        )}

        {state.status === "completed" && keepDesktopResumeResult && (
          <div className="codex-switch-progress-footer codex-instance-launch-footer">
            <button type="button" className="btn btn-secondary" onClick={() => setState(null, state.instanceId)}>
              {t("common.close")}
            </button>
            {["notReady", "clientNotReady", "turnNotReady"].includes(String(desktopResumeStatus)) && (
              <button type="button" className="btn btn-primary" onClick={() => void retryDesktopResume()} disabled={!!desktopResumeRetrying}>
                {desktopResumeRetrying && <RefreshCw size={14} className="loading-spinner" />}
                {t("codex.desktopResume.retry")}
              </button>
            )}
          </div>
        )}

        {state.status === "unconfirmed" && (
          <div className="codex-switch-progress-footer codex-instance-launch-footer">
            <button type="button" className="btn btn-secondary" onClick={() => setState(null, state.instanceId)}>
              {t("common.close")}
            </button>
            <button type="button" className="btn btn-primary" onClick={() => void confirmation.check()} disabled={confirmation.checking}>
              {confirmation.checking && <RefreshCw size={14} className="loading-spinner" />}
              {t("codex.launchConfirmation.check")}
            </button>
          </div>
        )}
        {state.status === "error" && !authFailure && (
          <div className="codex-switch-progress-footer codex-instance-launch-footer">
                <button
                  type="button"
                  className="btn btn-secondary"
                  onClick={() => void closeLaunch()}
                  disabled={retryBusy !== null}
                >
                  {t("common.close", "关闭")}
                </button>
                {state.canEditProxy && (
                  <button type="button" className="btn btn-secondary" disabled={retryBusy !== null}
                    onClick={() => {
                      setState(null, state.instanceId);
                      openProxyManagement({ section: "accounts", platform: "codex", accountId: state.accountId });
                    }}>{t("codex.more.proxyManagement")}</button>
                )}
                {state.canRetry !== false && (
                  <button
                    type="button"
                    className="btn btn-primary"
                    onClick={() => void retryLaunch()}
                    disabled={retryBusy !== null}
                  >
                    {retryBusy === "retry" && (
                      <RefreshCw size={14} className="loading-spinner" />
                    )}
                    {t("common.retry", "重试")}
                  </button>
                )}
                {failedStepId && (
                  <button type="button" className="btn btn-secondary" onClick={() => void skipAndLaunch()} disabled={retryBusy !== null}>
                    {t("instances.accountLease.skipAndLaunch")}
                  </button>
                )}
          </div>
        )}

        {(state.status === "conflict" ||
          state.status === "auth-required") && (
          <div className="codex-switch-progress-footer codex-instance-launch-footer">
            {authFailure ? (
              <>
                <button
                  type="button"
                  className="btn btn-secondary"
                  onClick={() => void closeLaunch()}
                  disabled={apiActionBusy}
                >
                  {t("common.cancel", "取消")}
                </button>
                {authFailure.apiOnlyAvailable && (
                  <button
                    type="button"
                    className="btn btn-secondary"
                    onClick={() => void addAccountToApiService()}
                    disabled={apiActionBusy}
                  >
                    {apiActionBusy
                      ? t("common.loading", "加载中...")
                      : t("codex.localAccess.entryAction", "添加至 API 服务")}
                  </button>
                )}
                <button
                  type="button"
                  className="btn btn-primary"
                  onClick={reauthorizeAccount}
                  disabled={apiActionBusy || retryBusy !== null || !accountId}
                >
                  {t("common.reauthorize", "重新授权")}
                </button>
                {failedStepId && (
                  <button type="button" className="btn btn-secondary" onClick={() => void skipAndLaunch()} disabled={apiActionBusy || retryBusy !== null}>
                    {t("instances.accountLease.skipAndLaunch")}
                  </button>
                )}
              </>
            ) : state.status === "conflict" ? (
              <>
                <button
                  type="button"
                  className="btn btn-secondary"
                  onClick={() => void closeLaunch()}
                  disabled={actionBusy !== null}
                >
                  {t("common.close", "关闭")}
                </button>
                <button
                  type="button"
                  className="btn btn-secondary"
                  onClick={() => void locateOwner()}
                  disabled={actionBusy !== null}
                >
                  {actionBusy === "locate" && (
                    <RefreshCw size={14} className="loading-spinner" />
                  )}
                  {t("instances.accountLease.locate")}
                </button>
                <button
                  type="button"
                  className="btn btn-secondary"
                  onClick={selectOtherAccount}
                  disabled={actionBusy !== null}
                >
                  {t("instances.accountLease.selectOther")}
                </button>
                <button
                  type="button"
                  className="btn btn-primary"
                  onClick={() => void transferAccount()}
                  disabled={actionBusy !== null}
                >
                  {actionBusy === "transfer" && (
                    <RefreshCw size={14} className="loading-spinner" />
                  )}
                  {t("instances.accountLease.transfer")}
                </button>
              </>
            ) : (
              <button
                type="button"
                className="btn btn-secondary"
                onClick={() => void closeLaunch()}
              >
                {t("common.close", "关闭")}
              </button>
            )}
          </div>
        )}
      </DialogSurface>
    </div>,
    document.body,
  );
}
