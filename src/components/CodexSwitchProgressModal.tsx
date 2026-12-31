import { DialogSurface } from './DialogFrame';
import { useCodexCountryProgress } from './useCodexCountryProgress';
import { countryProgressLines } from '../utils/codexCountryProgress';
import { codexCountryErrorKey, codexCountryErrorValues } from '../utils/codexProxyCountry';
import { resolveCodexAccountDisplayName } from "../utils/codexAccountDisplayName";
import { useEffect, useMemo, useRef, useState } from "react";
import {
  AlertTriangle,
  Check,
  Circle,
  Minus,
  RefreshCw,
  X,
} from "lucide-react";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import { useCodexAccountStore } from "../stores/useCodexAccountStore";
import * as codexLocalAccessService from "../services/codexLocalAccessService";
import type { CodexInstanceModelRouting, InstanceLaunchMode } from "../types/instance";
import { requestCodexOpenAddAccount } from "../utils/codexAddAccountRequest";
import { conciseCodexCredentialFailure } from "../utils/codexCredentialProgress";
import { presentProxyEnginePrerequisite, proxyEnginePrerequisiteKey } from "../utils/codexProxyEnginePrerequisite";
import { CodexProxyCountryReset } from "./codex/CodexProxyCountryReset";
import { openProxyManagement } from "../utils/proxyManagementNavigation";
import { codexLaunchCanEditProxy, codexLaunchErrorKey } from "../utils/codexLaunchProgress";
import {
  parseCodexSwitchAuthFailure,
  type CodexSwitchAuthFailure,
} from "../utils/codexSwitchAuthFailure";
import { parseWindowsOperationError } from "../utils/windowsOperationError";
import "./CodexSwitchProgressModal.css";

type SwitchStage =
  "preparing" | "credentials" | "writing" | "starting" | "completed";
type SwitchStatus = "running" | "completed" | "auth-required" | "error";
type SwitchStepId =
  | "credentials"
  | "accessToken"
  | "stopRuntime"
  | "refreshTokens"
  | "writeCredentials"
  | "syncSettings"
  | "checkProxyCountry"
  | "startClient";
type SwitchStepStatus =
  "pending" | "running" | "completed" | "warning" | "skipped" | "error";
type SwitchStepDetails = Record<string, unknown>;

interface SwitchProgressPayload {
  type?: "start" | "error" | "complete" | "cancelled" | "countdown";
  countdownId?: string;
  seconds?: number;
  accountId?: string;
  stage?: SwitchStage;
  progress?: number;
  error?: string;
  authFailure?: CodexSwitchAuthFailure | null;
  step?: SwitchStepId;
  stepStatus?: SwitchStepStatus;
  details?: SwitchStepDetails;
  launchAfterSwitch?: boolean;
  retryLaunchAfterSwitch?: boolean;
  launchMode?: InstanceLaunchMode;
  modelRouting?: CodexInstanceModelRouting;
  canRetry?: boolean;
  cancelled?: boolean;
}

interface SwitchStepState {
  id: SwitchStepId;
  status: SwitchStepStatus;
  details: SwitchStepDetails;
}

interface SwitchProgressState {
  accountId: string;
  progress: number;
  status: SwitchStatus;
  steps: SwitchStepState[];
  error?: string;
  canEditProxy?: boolean;
  countryPolicyDamaged?: boolean;
  authFailure?: CodexSwitchAuthFailure | null;
  launchAfterSwitch?: boolean;
  retryLaunchAfterSwitch?: boolean;
  launchMode?: InstanceLaunchMode;
  modelRouting?: CodexInstanceModelRouting;
  canRetry?: boolean;
  projectStateDeferred?: boolean;
}

const EVENT_NAME = "codex-switch-progress";
const STEP_IDS: SwitchStepId[] = [
  "credentials",
  "accessToken",
  "refreshTokens",
  "stopRuntime",
  "writeCredentials",
  "syncSettings",
  "checkProxyCountry",
  "startClient",
];

function createProgressState(
  accountId: string,
  launchAfterSwitch?: boolean,
): SwitchProgressState {
  return {
    accountId,
    progress: 4,
    status: "running",
    steps: STEP_IDS.map((id) => ({ id, status: id === "checkProxyCountry" ? "skipped" : "pending", details: {} })),
    launchAfterSwitch,
  };
}

function normalizeProgress(value: unknown, fallback: number) {
  return typeof value === "number" && Number.isFinite(value)
    ? Math.max(0, Math.min(100, value))
    : fallback;
}

function optionalBoolean(value: unknown): boolean | null {
  return typeof value === "boolean" ? value : null;
}

function optionalTimestamp(value: unknown): number | null {
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

export function CodexSwitchProgressModal() {
  const { t, i18n } = useTranslation();
  const [state, setState] = useState<SwitchProgressState | null>(null);
  const [failedCountdown, setFailedCountdown] = useState<string | null>(null);
  const [countdown, setCountdown] = useState<{ id: string; seconds: number } | null>(null);
  useCodexCountryProgress(setState);
  const [actionBusy, setActionBusy] = useState<"api" | null>(null);
  const [retryBusy, setRetryBusy] = useState<"retry" | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const projectWarningRef = useRef<HTMLDivElement>(null);
  const accounts = useCodexAccountStore((store) => store.accounts);

  useEffect(() => {
    const handleWindowEvent = (event: Event) => {
      const detail = (event as CustomEvent<SwitchProgressPayload>).detail;
      if (!detail?.accountId || typeof detail.accountId !== "string") return;
      if (detail.type === "countdown") {
        setCountdown(detail.countdownId && detail.seconds
          ? { id: detail.countdownId, seconds: detail.seconds } : null);
        return;
      }
      const accountId = detail.accountId;
      const isEmptyBackendError =
        detail.type === "error" &&
        !detail.error &&
        detail.authFailure === undefined;
      if (!isEmptyBackendError) {
        if (detail.type === "error") presentProxyEnginePrerequisite(detail.error);
        setActionBusy(null);
        setActionError(null);
        setRetryBusy(null);
      }

      setState((previous) => {
        if (detail.type === "start") {
          return {
            ...createProgressState(accountId, detail.launchAfterSwitch),
            launchMode: detail.launchMode,
            modelRouting: detail.modelRouting,
          };
        }
        if (detail.type === "cancelled" || detail.cancelled === true) {
          return null;
        }
        const base =
          previous?.accountId === accountId
            ? previous
            : createProgressState(accountId);
        if (detail.type === "error") {
          const prerequisite = proxyEnginePrerequisiteKey(detail.error) || codexLaunchErrorKey(detail.error);
          const parsedAuthFailure =
            detail.authFailure === undefined
              ? (detail.error ? parseCodexSwitchAuthFailure(detail.error) : null)
              : detail.authFailure;
          const authFailure =
            parsedAuthFailure !== null || detail.authFailure === null
              ? parsedAuthFailure
              : base.authFailure;
          const isAuthRequired = authFailure != null;
          const errorText =
            parsedAuthFailure?.message ||
            (prerequisite ? t(prerequisite, codexCountryErrorValues(detail.error)) : detail.error || base.error || t("common.failed", "失败"));
          const steps = base.steps.map((step) => ({ ...step }));
          const countryFailed = Boolean(codexCountryErrorKey(detail.error)) || steps.some(step => step.id === "checkProxyCountry" && step.status === "error");
          if (countryFailed) for (const step of steps) {
            if (step.id !== "checkProxyCountry" && step.status === "running") step.status = "pending";
          }
          let targetIndex = countryFailed ? steps.findIndex(step => step.id === "checkProxyCountry") : steps.findIndex(
            (step) => step.status === "running",
          );
          if (targetIndex < 0) {
            targetIndex = steps.findIndex((step) => step.status === "error");
          }
          if (targetIndex < 0) {
            targetIndex = steps.findIndex((step) => step.status === "pending");
          }
          if (targetIndex >= 0) {
            const target = steps[targetIndex];
            steps[targetIndex] = {
              ...target,
              status: isAuthRequired ? "warning" : "error",
              details: {
                ...target.details,
                error: errorText,
              },
            };
          }
          return {
            ...base,
            accountId,
            steps,
            status: isAuthRequired ? "auth-required" : "error",
            error: errorText,
            canEditProxy: detail.error ? codexLaunchCanEditProxy(detail.error) : base.canEditProxy,
            countryPolicyDamaged: detail.error
              ? codexCountryErrorKey(detail.error) === "codex.proxy.country.policyDamaged"
              : base.countryPolicyDamaged,
            authFailure,
            canRetry:
              detail.canRetry ??
              (detail.details?.canRetry === true ? true : undefined) ??
              base.canRetry,
            retryLaunchAfterSwitch:
              typeof detail.retryLaunchAfterSwitch === "boolean"
                ? detail.retryLaunchAfterSwitch
                : base.retryLaunchAfterSwitch,
          };
        }
        if (detail.type === "complete" || detail.stage === "completed") {
          const hasStepError = base.steps.some(
            (step) => step.status === "error",
          );
          return {
            ...base,
            accountId,
            progress: 100,
            status: hasStepError ? "error" : "completed",
            projectStateDeferred: detail.details?.projectStateDeferred === true ||
              (detail.details?.projectStateDeferred === undefined && base.projectStateDeferred),
          };
        }
        const steps = detail.step
          ? base.steps.map((step) =>
              step.id === detail.step
                ? {
                    ...step,
                    status: detail.stepStatus || "running",
                    details: detail.details || step.details,
                  }
                : step,
            )
          : base.steps;
        const stepError =
          detail.stepStatus === "error" &&
          typeof detail.details?.error === "string"
            ? detail.details.error
            : undefined;
        const handoffToInstanceLaunch =
          detail.step === "startClient" &&
          detail.stepStatus === "running" &&
          detail.details?.handoffToInstanceLaunch === true;
        return {
          ...base,
          accountId,
          steps,
          progress: normalizeProgress(detail.progress, base.progress),
          status: "running",
          error: stepError || undefined,
          authFailure: undefined,
          launchAfterSwitch: handoffToInstanceLaunch
            ? true
            : base.launchAfterSwitch,
        };
      });
    };

    window.addEventListener(EVENT_NAME, handleWindowEvent as EventListener);
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void listen<SwitchProgressPayload>("codex:switch-progress", (event) => {
      if (!disposed) {
        window.dispatchEvent(
          new CustomEvent(EVENT_NAME, { detail: event.payload }),
        );
      }
    }).then((cleanup) => {
      if (disposed) cleanup();
      else unlisten = cleanup;
    });

    return () => {
      disposed = true;
      window.removeEventListener(
        EVENT_NAME,
        handleWindowEvent as EventListener,
      );
      unlisten?.();
    };
  }, [t]);

  useEffect(() => {
    if (!state || state.status !== "completed" || state.projectStateDeferred) return;
    const timer = window.setTimeout(() => setState(null), 1600);
    return () => window.clearTimeout(timer);
  }, [state]);

  useEffect(() => {
    if (state?.projectStateDeferred) {
      projectWarningRef.current?.scrollIntoView({ block: "nearest" });
    }
  }, [state?.projectStateDeferred]);

  const relativeTime = useMemo(
    () =>
      new Intl.RelativeTimeFormat(i18n.resolvedLanguage || i18n.language, {
        numeric: "auto",
      }),
    [i18n.language, i18n.resolvedLanguage],
  );

  if (countdown) {
    const defer = async (waitForIdle: boolean) => {
      const countdownId = countdown.id;
      const accepted = await invoke<boolean>("codex_defer_active_switch", { countdownId, waitForIdle })
        .catch(() => false);
      if (accepted) setCountdown(current => current?.id === countdownId ? null : current);
      else setFailedCountdown(countdownId);
    };
    return (
      <div className="modal-overlay codex-switch-progress-overlay">
        <DialogSurface className="modal codex-switch-progress-modal" role="alertdialog" aria-modal="true"
          aria-labelledby="codex-active-switch-title">
          <div className="codex-switch-progress-header">
            <h2 id="codex-active-switch-title">
              {t("codex.activeSwitch.countdown", { seconds: countdown.seconds })}
            </h2>
          </div>
          {failedCountdown === countdown.id && (
            <div className="codex-switch-progress-error" role="alert">{t("codex.activeSwitch.deferFailed")}</div>
          )}
          <div className="codex-switch-progress-footer">
            <button type="button" className="btn btn-secondary" onClick={() => void defer(false)}>
              {t("common.cancel")}
            </button>
            <button type="button" className="btn btn-primary" onClick={() => void defer(true)}>
              {t("codex.activeSwitch.wait")}
            </button>
          </div>
        </DialogSurface>
      </div>
    );
  }
  if (!state) return null;
  // “切号并启动”统一由实例启动弹框展示；本组件仅保留纯切号流程。
  if (state.launchAfterSwitch) return null;

  const account = accounts.find((item) => item.id === state.accountId);
  const accountLabel =
    resolveCodexAccountDisplayName(account ?? { id: state.accountId }, t("common.apiKeyAccount"));
  const isError = state.status === "error";
  const isAuthRequired = state.status === "auth-required";
  const windowsOperationError = isError
    ? parseWindowsOperationError(state.error)
    : null;
  const authFailure = isAuthRequired ? state.authFailure : null;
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

  const formatExpiry = (
    expiresAt: number | null,
    present: boolean | null,
    opaque = false,
  ) => {
    if (present === false) return t("codex.switchProgress.detail.missing");
    if (expiresAt === null) {
      return opaque
        ? t("codex.switchProgress.detail.opaqueToken")
        : t("codex.switchProgress.detail.expiryUnknown");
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

  const stepLabel = (id: SwitchStepId) => t(`codex.switchProgress.steps.${id}`);

  const stepDetailLines = (step: SwitchStepState): string[] => {
    const { details, status } = step;
    switch (step.id) {
      case "checkProxyCountry":
        return status === "skipped" ? [t("codex.proxy.country.notRequired")] : countryProgressLines(details, t);
      case "credentials": {
        if (status === "running") {
          return [t("codex.switchProgress.detail.readingCredentials")];
        }
        if (details.accountKind !== "oauth") {
          return [t("codex.switchProgress.detail.nonOAuthAccount")];
        }
        const available = [
          optionalBoolean(details.hasAccessToken) === true
            ? "access_token"
            : null,
          optionalBoolean(details.hasRefreshToken) === true
            ? "refresh_token"
            : null,
        ].filter(Boolean);
        return [
          t("codex.switchProgress.detail.credentialsFound", {
            tokens: available.length
              ? available.join(" · ")
              : t("common.none", "暂无"),
          }),
        ];
      }
      case "accessToken":
        if (status === "skipped") {
          return [t("codex.switchProgress.detail.notApplicable")];
        }
        return [
          formatExpiry(
            optionalTimestamp(details.expiresAt),
            optionalBoolean(details.present),
            details.opaque === true,
          ),
          details.refreshDue === true
            ? t("codex.switchProgress.detail.refreshNeeded")
            : t("codex.switchProgress.detail.tokenValid"),
        ];
      case "stopRuntime":
        return [
          status === "running"
            ? t("codex.switchProgress.detail.stoppingRuntime")
            : status === "completed"
              ? t("codex.switchProgress.detail.runtimeStopped")
              : t("codex.switchProgress.detail.waiting"),
        ];
      case "refreshTokens": {
        if (status === "pending")
          return [t("codex.switchProgress.detail.waiting")];
        if (status === "running") {
          return [t("codex.switchProgress.detail.refreshingTokens")];
        }
        if (status === "skipped") {
          return [t("codex.switchProgress.detail.refreshSkipped")];
        }
        if (status === "error") {
          const failure = conciseCodexCredentialFailure(
            details.error || state.error,
          );
          return [
            t("codex.switchProgress.detail.refreshFailed"),
            ...(failure
              ? [`${t("codex.switchAuth.reasonLabel")}：${failure}`]
              : []),
          ];
        }
        const lines = [
          details.tokenGenerationChanged === false
            ? t("codex.switchProgress.detail.refreshResultReused")
            : t("codex.switchProgress.detail.refreshCompleted"),
        ];
        const accessExpiry = optionalTimestamp(details.accessTokenExpiresAt);
        if (accessExpiry !== null) {
          lines.push(`access_token：${formatExpiry(accessExpiry, true)}`);
        }
        return lines;
      }
      case "writeCredentials":
        return [
          status === "completed"
            ? t("codex.switchProgress.detail.credentialsWritten")
            : status === "running"
              ? t("codex.switchProgress.detail.writingCredentials")
              : t("codex.switchProgress.detail.waiting"),
        ];
      case "syncSettings":
        return [
          status === "completed"
            ? t("codex.switchProgress.detail.settingsSynced")
            : status === "running"
              ? t("codex.switchProgress.detail.syncingSettings")
              : t("codex.switchProgress.detail.waiting"),
        ];
      case "startClient":
        if (status === "skipped") {
          if (details.desktopWasClosed === true) {
            return [t("codex.switchProgress.detail.desktopWasClosed")];
          }
          return [t("codex.switchProgress.detail.launchDisabled")];
        }
        if (status === "warning") {
          return [t("codex.switchProgress.detail.clientStartWarning")];
        }
        return [
          status === "completed"
            ? t("codex.switchProgress.detail.clientStarted")
            : status === "running"
              ? t("codex.switchProgress.detail.startingClient")
              : t("codex.switchProgress.detail.waiting"),
        ];
    }
  };

  const activeStep =
    state.steps.find(step => step.id === "checkProxyCountry" && step.status === "running") ||
    state.steps.find((step) => step.status === "running") ||
    [...state.steps].reverse().find((step) => step.status === "error") ||
    [...state.steps]
      .reverse()
      .find((step) => step.status === "completed" || step.status === "warning");
  const statusLabel =
    state.status === "completed"
      ? t("codex.switchProgress.completed")
      : state.status === "error"
        ? t("codex.switchProgress.needsAttention")
        : activeStep
          ? stepLabel(activeStep.id)
          : t("common.loading", "加载中...");

  const handleReauthorize = () => {
    const accountId = state.accountId;
    setState(null);
    window.dispatchEvent(
      new CustomEvent("app-request-navigate", { detail: "codex" }),
    );
    requestCodexOpenAddAccount({
      tab: "oauth",
      targetAccountId: authFailure?.accountId || accountId,
      retrySwitchAfterOAuth: true,
      retrySwitchAccountId: accountId,
      retrySwitchLaunchMode: state.launchMode,
      retrySwitchModelRouting: state.modelRouting,
      retrySwitchLaunchAfterSwitch:
        state.retryLaunchAfterSwitch ?? state.launchAfterSwitch,
    });
  };

  const handleUseForApiService = async () => {
    if (!authFailure?.apiOnlyAvailable || actionBusy) return;
    setActionBusy("api");
    setActionError(null);
    try {
      const result =
        await codexLocalAccessService.appendCodexLocalAccessAccounts([
          state.accountId,
        ]);
      if (!result.syncedAccountIds.includes(state.accountId)) {
        const skipped = result.skippedAccounts.find(
          (item) => item.accountId === state.accountId,
        );
        throw new Error(skipped?.reason || "not_available");
      }
      setState(null);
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
      setActionBusy(null);
    }
  };

  const retrySwitch = async () => {
    if (retryBusy) return;
    setRetryBusy("retry");
    setActionError(null);
    try {
      await useCodexAccountStore.getState().switchAccount(state.accountId, {
        launchAfterSwitch:
          state.retryLaunchAfterSwitch ?? state.launchAfterSwitch,
        launchMode: state.launchMode,
        modelRouting: state.modelRouting,
      });
    } catch (error) {
      const errorKey = codexLaunchErrorKey(error);
      setActionError(errorKey ? t(errorKey, codexCountryErrorValues(error)) : String(error).replace(/^Error:\s*/, ""));
    } finally {
      setRetryBusy(null);
    }
  };


  const renderStepIcon = (step: SwitchStepState) => {
    if (step.status === "running") {
      return <RefreshCw size={14} className="loading-spinner" />;
    }
    if (step.status === "completed") return <Check size={14} />;
    if (step.status === "warning") return <AlertTriangle size={14} />;
    if (step.status === "error") return <X size={14} />;
    if (step.status === "skipped") return <Minus size={14} />;
    return <Circle size={10} />;
  };

  return (
    <div className="modal-overlay codex-switch-progress-overlay">
      <DialogSurface
        className="modal codex-switch-progress-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="codex-switch-progress-title"
      >
        <div className="codex-switch-progress-header">
          <div
            className={`codex-switch-progress-icon ${isAuthRequired ? "warning" : isError ? "error" : ""} ${state.status === "completed" ? "completed" : ""}`}
          >
            {isAuthRequired ? (
              <AlertTriangle size={20} />
            ) : isError ? (
              <X size={20} />
            ) : state.status === "completed" ? (
              <Check size={20} />
            ) : (
              <RefreshCw size={20} className="loading-spinner" />
            )}
          </div>
          <div className="codex-switch-progress-heading">
            <h2 id="codex-switch-progress-title">
              {authFailure
                ? authFailure.apiOnlyAvailable
                  ? t("codex.authError.badge")
                  : t("codex.switchAuth.reauthorizeTitle")
                : t("codex.switch", "切换账号")}
            </h2>
            <p>{accountLabel}</p>
          </div>
        </div>

        <div className="codex-switch-progress-overview">
          <div className="codex-switch-progress-stage-row">
            <span>{statusLabel}</span>
            <span>{Math.round(state.progress)}%</span>
          </div>
          <div
            className="codex-switch-progress-track"
            role="progressbar"
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={state.progress}
          >
            <div
              className={`codex-switch-progress-bar ${isAuthRequired ? "warning" : isError ? "error" : ""}`}
              style={{ width: `${state.progress}%` }}
            />
          </div>
        </div>

        <div className="codex-switch-progress-body">
          <div className="codex-switch-step-list">
            {state.steps.map((step) => {
              const detailLines = stepDetailLines(step);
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
                  <div className="codex-switch-step-rail" aria-hidden="true">
                    <span className="codex-switch-step-icon">
                      {renderStepIcon(step)}
                    </span>
                  </div>
                  <div className="codex-switch-step-content">
                    <div className="codex-switch-step-title-row">
                      <strong>{stepLabel(step.id)}</strong>
                      <span>
                        {t(`codex.switchProgress.status.${step.status}`)}
                      </span>
                    </div>
                    {step.status !== "pending" && (
                      <div className="codex-switch-step-details">
                        {renderedDetailLines.map((line, index) => (
                          <span key={`${step.id}-${index}`}>{line}</span>
                        ))}
                      </div>
                    )}
                  </div>
                </div>
              );
            })}
          </div>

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
          {isError && !authFailure && (
            <div className="codex-switch-progress-error" role="alert">
              {windowsOperationError?.originalReason || state.error}
            </div>
          )}
          {state.countryPolicyDamaged && state.status === "error" && <CodexProxyCountryReset />}
          {state.projectStateDeferred && (
            <div ref={projectWarningRef} className="codex-switch-progress-error" role="alert">
              {t("codex.sessionManager.repairModal.switchProjectsDeferred")}
            </div>
          )}
        </div>

        {state.status === "completed" && state.projectStateDeferred && (
          <div className="codex-switch-progress-footer">
            <button type="button" className="btn btn-secondary" onClick={() => setState(null)}>
              {t("common.close")}
            </button>
          </div>
        )}

        {isAuthRequired && authFailure && (
          <div className="codex-switch-progress-footer codex-switch-auth-footer">
            <button
              type="button"
              className="btn btn-secondary"
              onClick={() => setState(null)}
              disabled={actionBusy !== null}
            >
              {t("common.cancel", "取消")}
            </button>
            {authFailure.apiOnlyAvailable && (
              <button
                type="button"
                className="btn btn-secondary"
                onClick={() => void handleUseForApiService()}
                disabled={actionBusy !== null}
              >
                {actionBusy === "api"
                  ? t("common.loading", "加载中...")
                  : t("codex.localAccess.entryAction", "添加至 API 服务")}
              </button>
            )}
                <button
                  type="button"
                  className="btn btn-primary"
                  onClick={handleReauthorize}
                  disabled={actionBusy !== null || retryBusy !== null}
                >
                  {t("common.reauthorize", "重新授权")}
                </button>
          </div>
        )}

        {isError && !authFailure && (
          <div className="codex-switch-progress-footer">
                <button
                  type="button"
                  className="btn btn-secondary"
                  onClick={() => setState(null)}
                  disabled={retryBusy !== null}
                >
                  {t("common.close", "关闭")}
                </button>
                {state.canEditProxy && (
                  <button type="button" className="btn btn-secondary" disabled={retryBusy !== null}
                    onClick={() => {
                      setState(null);
                      openProxyManagement({ section: "accounts", platform: "codex", accountId: state.accountId });
                    }}>{t("codex.more.proxyManagement")}</button>
                )}
                {state.canRetry !== false && (
                  <button
                    type="button"
                    className="btn btn-primary"
                    onClick={() => void retrySwitch()}
                    disabled={retryBusy !== null}
                  >
                    {retryBusy === "retry" && (
                      <RefreshCw size={14} className="loading-spinner" />
                    )}
                    {t("common.retry", "重试")}
                  </button>
                )}
          </div>
        )}
      </DialogSurface>
    </div>
  );
}
