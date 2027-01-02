import { containsWithScrollbar } from '../utils/scrollbarContainment';
import { resolveCodexAccountReferenceDisplayName } from "../utils/codexAccountDisplayName";
import { getCodexAccountPlanPresentation, getSnapshotPlanBadge, platformPlanBadgeClasses } from "../presentation/platformPlanBadge";
import { useEffect, useMemo, useState } from "react";
import { useDurableUiSetting } from "../hooks/useDurableUiSetting";
import { previewDurableUiSetting, readDurableUiSetting } from "../utils/durableUiSettings";
import { CodexOutputSpeed } from "../components/codex/CodexOutputSpeed";
import { aggregateOutputSpeed, formatOutputSpeed } from "../utils/codexOutputSpeed";
import { AlertTriangle, Check, CircleAlert, Columns3, Route, SlidersHorizontal, X, Zap } from "lucide-react";
import { SingleSelectDropdown } from "../components/SingleSelectDropdown";
import { PaginationControls } from "../components/PaginationControls";
import { CodexRequestProxyLabel } from "../components/codex/CodexRequestProxyLabel";
import { CodexRequestDetailModal } from "../components/codex/CodexRequestDetailModal";
import { requestUsageStatus, authorizationFallbackReasonKey, authorizationFallbackSummaryKey, formatObservedTopP, hasRequestFirstResponse, hasTopPDriftWarning, recordedReasoningLabel, recordedServiceTierAdaptation, requestAuthorizationRouteKey, requestedServiceTierLabelKey } from "../utils/codexRequestDiagnostics";
import { resolveCodexApiServiceLogModelPair } from "../utils/codexApiServiceLogModel";
import type { CodexLocalAccessUsageEvent } from "../types/codexLocalAccess";
import type { RequestLogKindFilter, RequestLogStatusFilter } from "./CodexApiServicePage";
import type { CodexApiServiceViewProps } from "./CodexApiServiceView";
import "./CodexApiRequestLogs.css";
import "../components/codex/CodexAuthorizationFallback.css";

const INTERNAL_API_KEY_ID = "__cockpit_internal__";

const LOG_COLUMNS_STORAGE_KEY = "codex.apiService.logColumns.v1";
const LOG_COLUMNS = [
  { id: "time", width: 140 },
  { id: "model", width: 220 },
  { id: "result", width: 130 },
  { id: "source", width: 185 },
  { id: "account", width: 190 },
  { id: "tokens", width: 170 },
  { id: "cost", width: 115 },
  { id: "performance", width: 165 },
  { id: "proxy", width: 190 },
  { id: "requestId", width: 155 },
] as const;
type LogColumn = typeof LOG_COLUMNS[number]["id"];
// Two token readings per line leave space for account and source in desktop windows.
const SERVICE_LOG_WIDTHS: Partial<Record<LogColumn, number>> = {
  time: 116, model: 155, result: 112, source: 136, account: 155, tokens: 224, cost: 100, performance: 148,
};
const DEFAULT_LOG_COLUMNS: LogColumn[] = LOG_COLUMNS
  .filter(({ id }) => id !== "proxy" && id !== "requestId")
  .map(({ id }) => id);

function readLogColumns(raw: string | null): LogColumn[] {
  try {
    const stored: unknown = JSON.parse(raw || "null");
    if (Array.isArray(stored)) {
      const selected = LOG_COLUMNS.filter(({ id }) => stored.includes(id)).map(({ id }) => id);
      return selected.some((id) => id === "model" || id === "result") ? selected : ["model", ...selected];
    }
  } catch {
    // 偏好损坏或存储不可用时，列表仍按默认列展示。
  }
  return DEFAULT_LOG_COLUMNS;
}

type Props = Pick<CodexApiServiceViewProps,
  "localAccessAccounts" |
  "accountDisplayNames" |
  "openTimeoutSettings" |
  "cleanRequestLogErrorDetail" |
  "clearRequestLogFilters" |
  "codexInstances" |
  "formatCompactNumber" |
  "formatDateTime" |
  "formatLatencyMs" |
  "formatUsdCost" |
  "hasRequestLogFilters" |
  "maskAccountText" |
  "normalizeRequestLogPageSize" |
  "REQUEST_LOG_PAGE_SIZE_OPTIONS" |
  "requestKindLabel" |
  "requestLogAccountScope" |
  "requestLogHighTokensOnly" |
  "requestLogTokenThreshold" |
  "requestLogAccountQuery" |
  "requestLogApiKeyQuery" |
  "requestLogCurrentPage" |
  "requestLogError" |
  "requestLogErrorQuery" |
  "requestLogEvents" |
  "requestLogInstanceOptions" |
  "requestLogInstanceQuery" |
  "requestLogSourceKind" |
  "requestLogPeerIp" |
  "requestLogKindFilter" |
  "requestLogKindOptions" |
  "requestLogLoaded" |
  "requestLogLoading" |
  "requestLogModelQuery" |
  "requestLogSessionQuery" |
  "requestLogPageSize" |
  "requestLogRangeEnd" |
  "requestLogRangeStart" |
  "requestLogStatusFilter" |
  "requestLogStatusOptions" |
  "requestLogTotal" |
  "requestLogTotalPages" |
  "resolveClientInstanceLabel" |
  "setRequestLogAccountQuery" |
  "setRequestLogAccountScope" |
  "setRequestLogHighTokensOnly" |
  "setRequestLogTokenThreshold" |
  "setRequestLogApiKeyQuery" |
  "setRequestLogErrorQuery" |
  "setRequestLogInstanceQuery" |
  "setRequestLogSourceKind" |
  "setRequestLogPeerIp" |
  "setRequestLogKindFilter" |
  "setRequestLogModelQuery" |
  "setRequestLogSessionQuery" |
  "setRequestLogPage" |
  "setRequestLogPageSize" |
  "setRequestLogStatusFilter" |
  "t" |
  "truncateRequestLogErrorDetail"
> & { onOpenRouting: () => void };

export function CodexApiRequestLogs(props: Props) {
  const {
    accountDisplayNames,
    cleanRequestLogErrorDetail,
    clearRequestLogFilters,
    codexInstances,
    formatCompactNumber,
    formatDateTime,
    formatLatencyMs,
    formatUsdCost,
    hasRequestLogFilters,
    maskAccountText,
    normalizeRequestLogPageSize,
    REQUEST_LOG_PAGE_SIZE_OPTIONS,
    requestKindLabel,
    requestLogAccountScope,
    requestLogHighTokensOnly,
    requestLogTokenThreshold,
    requestLogAccountQuery,
    requestLogApiKeyQuery,
    requestLogCurrentPage,
    requestLogError,
    requestLogErrorQuery,
    requestLogEvents,
    requestLogInstanceOptions,
    requestLogInstanceQuery,
    requestLogSourceKind,
    requestLogPeerIp,
    requestLogKindFilter,
    requestLogKindOptions,
    requestLogLoaded,
    requestLogLoading,
    requestLogModelQuery,
    requestLogSessionQuery,
    requestLogPageSize,
    requestLogRangeEnd,
    requestLogRangeStart,
    requestLogStatusFilter,
    requestLogStatusOptions,
    requestLogTotal,
    requestLogTotalPages,
    resolveClientInstanceLabel,
    setRequestLogAccountQuery,
    setRequestLogAccountScope,
    setRequestLogHighTokensOnly,
    setRequestLogTokenThreshold,
    setRequestLogApiKeyQuery,
    setRequestLogErrorQuery,
    setRequestLogInstanceQuery,
    setRequestLogSourceKind,
    setRequestLogPeerIp,
    setRequestLogKindFilter,
    setRequestLogModelQuery,
    setRequestLogSessionQuery,
    setRequestLogPage,
    setRequestLogPageSize,
    setRequestLogStatusFilter,
    t,
    truncateRequestLogErrorDetail
  } = props;
  const accountIndex = useMemo(() => new Map(props.localAccessAccounts.map(account => [account.id, account])), [props.localAccessAccounts]);

  function logAccount(accountId: string, label: string) {
    const identity = <span className="codex-request-log-truncate" title={label}>{label}</span>;
    if (!accountIndex || !accountId) return identity;
    const live = accountIndex.get(accountId);
    // Usage records do not snapshot a plan. Only an exact current ID can supply a live badge.
    const plan = live ? getCodexAccountPlanPresentation(live, t) : getSnapshotPlanBadge('codex', accountId, undefined, t);
    return <div className="workspace-log-account">
      {identity}
      <span className={platformPlanBadgeClasses('codex', plan.className)}
        title={t('workspaceUi.currentPlan') + ' · ' + (live ? plan.label : t('common.unknown'))}>
        {plan.label}
      </span>
    </div>;
  }
  const sourceLabels = {
    all: t("codex.apiService.logs.allSources"),
    local: t("codex.apiService.logs.sourceLocal"),
    lan: t("codex.apiService.logs.sourceLan"),
    remote: t("codex.apiService.logs.sourceRemote"),
    unknown: t("common.unknown"),
  };
  const [selectedRequest, setSelectedRequest] = useState<CodexLocalAccessUsageEvent | null>(null);
  const visibleColumns = readLogColumns(useDurableUiSetting(LOG_COLUMNS_STORAGE_KEY));
  const [columnSettingsOpen, setColumnSettingsOpen] = useState(false);
  const [tokenThresholdText, setTokenThresholdText] = useState(() => String(requestLogTokenThreshold));
  useEffect(() => setTokenThresholdText(String(requestLogTokenThreshold)), [requestLogTokenThreshold]);
  const typedThreshold = /^\d+$/.test(tokenThresholdText) ? Number(tokenThresholdText) : 0;
  const validThreshold = Number.isSafeInteger(typedThreshold) && typedThreshold > 0;
  const thresholdHint = t("codex.apiService.logs.highTokenHint", { threshold: formatCompactNumber(requestLogTokenThreshold) });
  const activeAdvancedFilterCount = [
    (requestLogSessionQuery ?? "").trim(),
    (requestLogApiKeyQuery ?? "").trim(),
    requestLogInstanceQuery === "all" ? "" : (requestLogInstanceQuery ?? "").trim(),
    requestLogSourceKind && requestLogSourceKind !== "all" ? requestLogSourceKind : "",
    (requestLogPeerIp ?? "").trim(),
    (requestLogErrorQuery ?? "").trim(),
  ].filter(Boolean).length;
  const [advancedFiltersOpen, setAdvancedFiltersOpen] = useState(
    () => activeAdvancedFilterCount > 0,
  );
  useEffect(() => {
    if (activeAdvancedFilterCount > 0) {
      setAdvancedFiltersOpen(true);
    }
  }, [activeAdvancedFilterCount]);
  const columnVisible = (column: LogColumn) => visibleColumns.includes(column);
  const columnRequired = (column: LogColumn) => (column === "model" || column === "result") &&
    columnVisible(column) && !columnVisible(column === "model" ? "result" : "model");
  const actionWidth = 84;
  const activeColumns = LOG_COLUMNS.filter(({ id }) => columnVisible(id)).map(({ id, width }) => ({
    id, width: SERVICE_LOG_WIDTHS[id] ?? width,
  }));
  const toggleColumn = (column: LogColumn) => {
    const current = readLogColumns(readDurableUiSetting(LOG_COLUMNS_STORAGE_KEY));
    if ((column === "model" || column === "result") && current.includes(column) &&
        !current.includes(column === "model" ? "result" : "model")) return;
    const next = LOG_COLUMNS.filter(({ id }) => id === column ? !current.includes(id) : current.includes(id)).map(({ id }) => id);
    previewDurableUiSetting(LOG_COLUMNS_STORAGE_KEY, JSON.stringify(next));
  };
  const pageSpeed = aggregateOutputSpeed(requestLogEvents);
  const pageSpeedValue = formatOutputSpeed(pageSpeed.tokensPerSecond);
  const initialLoading = requestLogLoading && !requestLogLoaded;
  return (
              <>
                <div className="codex-api-service-log-filters-shell">
                  <div className="codex-api-service-log-filters codex-api-service-log-filters-primary">
                    <label>
                      <span>
                        {t("codex.apiService.logs.modelFilter", "模型")}
                      </span>
                      <input
                        value={requestLogModelQuery}
                        onChange={(event) =>
                          setRequestLogModelQuery(event.target.value)
                        }
                        placeholder={t(
                          "codex.apiService.logs.modelPlaceholder",
                          "Model ID",
                        )}
                      />
                    </label>
                    <label>
                      <span>
                        {t("codex.apiService.logs.accountFilter", "Account")}
                      </span>
                      <input
                        value={requestLogAccountQuery}
                        onChange={(event) =>
                          setRequestLogAccountQuery(event.target.value)
                        }
                        placeholder={t("codex.apiService.logs.accountPlaceholder")}
                      />
                    </label>
                    <label>
                      <span>{t("codex.apiService.logs.kindFilter", "Type")}</span>
                      <SingleSelectDropdown
                        value={requestLogKindFilter}
                        options={requestLogKindOptions}
                        onChange={(value) =>
                          setRequestLogKindFilter(value as RequestLogKindFilter)
                        }
                        ariaLabel={t("codex.apiService.logs.kindFilter", "Type")}
                      />
                    </label>
                    <label>
                      <span>
                        {t("codex.apiService.logs.statusFilter", "Status")}
                      </span>
                      <SingleSelectDropdown
                        value={requestLogStatusFilter}
                        options={requestLogStatusOptions}
                        onChange={(value) =>
                          setRequestLogStatusFilter(
                            value as RequestLogStatusFilter,
                          )
                        }
                        ariaLabel={t(
                          "codex.apiService.logs.statusFilter",
                          "Status",
                        )}
                      />
                    </label>
                    <div className="codex-request-log-filter-actions">
                      <button
                        type="button"
                        className={`btn btn-secondary btn-sm${advancedFiltersOpen ? " is-active" : ""}`}
                        onClick={() => setAdvancedFiltersOpen((open) => !open)}
                        aria-expanded={advancedFiltersOpen}
                      >
                        <SlidersHorizontal size={13} />
                        {t("codex.apiService.logs.moreFilters", "更多筛选")}
                        {activeAdvancedFilterCount > 0 && (
                          <span className="codex-request-log-filter-badge">
                            {activeAdvancedFilterCount}
                          </span>
                        )}
                      </button>
                      <button
                        type="button"
                        className="btn btn-secondary btn-sm"
                        onClick={clearRequestLogFilters}
                        disabled={!hasRequestLogFilters}
                      >
                        {t("codex.apiService.logs.clearFilters", "Clear Filters")}
                      </button>
                    </div>
                  </div>
                  {advancedFiltersOpen && (
                    <div className="codex-api-service-log-filters codex-api-service-log-filters-secondary">
                      <label>
                        <span>{t("codex.apiService.logs.sessionFilter")}</span>
                        <input
                          value={requestLogSessionQuery}
                          onChange={(event) => setRequestLogSessionQuery(event.target.value)}
                          placeholder={t("codex.apiService.logs.sessionPlaceholder")}
                        />
                      </label>
                      <label>
                        <span>
                          {t("codex.apiService.logs.apiKeyFilter", "API Key")}
                        </span>
                        <input
                          value={requestLogApiKeyQuery}
                          onChange={(event) =>
                            setRequestLogApiKeyQuery(event.target.value)
                          }
                          placeholder={t(
                            "codex.apiService.logs.apiKeyPlaceholder",
                            "Name or ID",
                          )}
                        />
                      </label>
                      <label>
                        <span>
                          {t("codex.apiService.logs.instanceFilter", "Instance")}
                        </span>
                        <SingleSelectDropdown
                          value={requestLogInstanceQuery}
                          options={requestLogInstanceOptions}
                          onChange={setRequestLogInstanceQuery}
                          ariaLabel={t(
                            "codex.apiService.logs.instanceFilter",
                            "Instance",
                          )}
                          placeholder={t(
                            "codex.apiService.logs.allInstances",
                            "All Instances",
                          )}
                        />
                      </label>
                      <label>
                        <span>{t("codex.apiService.logs.connectionSource")}</span>
                        <SingleSelectDropdown
                          value={requestLogSourceKind}
                          options={Object.entries(sourceLabels).map(([value, label]) => ({ value, label }))}
                          onChange={setRequestLogSourceKind}
                          ariaLabel={t("codex.apiService.logs.connectionSource")}
                        />
                      </label>
                      <label>
                        <span>{t("codex.apiService.logs.peerIp")}</span>
                        <input
                          value={requestLogPeerIp}
                          onChange={(event) => setRequestLogPeerIp(event.target.value)}
                          spellCheck={false}
                          placeholder="192.168.1.10"
                        />
                      </label>
                      <label>
                        <span>
                          {t("codex.apiService.logs.errorFilter", "Error")}
                        </span>
                        <input
                          value={requestLogErrorQuery}
                          onChange={(event) =>
                            setRequestLogErrorQuery(event.target.value)
                          }
                          placeholder={t(
                            "codex.apiService.logs.errorPlaceholder",
                            "Error category",
                          )}
                        />
                      </label>
                      <form className="codex-request-log-threshold" onSubmit={(event) => {
                        event.preventDefault();
                        if (validThreshold) setRequestLogTokenThreshold(typedThreshold);
                      }}>
                        <label>
                          <span>{t("codex.apiService.logs.tokenThreshold")}</span>
                          <input inputMode="numeric" value={tokenThresholdText}
                            aria-invalid={!validThreshold}
                            onChange={(event) => setTokenThresholdText(event.target.value)} />
                        </label>
                        <button type="submit" className="btn btn-secondary btn-sm"
                          disabled={!validThreshold || typedThreshold === requestLogTokenThreshold}>
                          {t("common.confirm")}
                        </button>
                      </form>
                    </div>
                  )}
                </div>
                <div className="codex-request-log-toolbar">
                  {requestLogAccountScope && (
                    <button type="button" className="btn btn-secondary btn-sm"
                      title={t("codex.apiService.logs.clearFilters")}
                      onClick={() => setRequestLogAccountScope(null)}>
                      {maskAccountText(requestLogAccountScope.name)} <X size={13} aria-hidden="true" />
                    </button>
                  )}
                  <button type="button" className="btn btn-secondary btn-sm codex-request-log-high-filter"
                    title={thresholdHint} aria-pressed={requestLogHighTokensOnly}
                    onClick={() => setRequestLogHighTokensOnly(!requestLogHighTokensOnly)}>
                    <Zap size={13} aria-hidden="true" />
                    {t("codex.apiService.logs.highTokenRequests")}
                  </button>
                  {requestLogEvents.length > 0 && <div className="codex-output-speed-summary" title={t("common.outputSpeed.pageHint")}>
                    <span>{t("common.outputSpeed.pageAverage")} {pageSpeedValue == null ? "—" : t("common.outputSpeed.value", { value: pageSpeedValue })}</span>
                    <span>{t("common.outputSpeed.pageSamples", { count: pageSpeed.samples })}</span>
                  </div>}
                  <div
                    className="codex-request-log-column-picker"
                    onBlur={(event) => {
                      if (!containsWithScrollbar(event.currentTarget, event.relatedTarget as Node | null)) setColumnSettingsOpen(false);
                    }}
                    onKeyDown={(event) => {
                      if (event.key === "Escape") {
                        setColumnSettingsOpen(false);
                        event.currentTarget.querySelector<HTMLButtonElement>("button")?.focus();
                      }
                    }}
                  >
                    <button type="button" className="btn btn-secondary btn-sm" aria-expanded={columnSettingsOpen} aria-haspopup="true" onClick={() => setColumnSettingsOpen((open) => !open)}>
                      <Columns3 size={14} />{t("codex.apiService.logs.columnSettings")}
                    </button>
                    {columnSettingsOpen && <div className="codex-request-log-column-options" role="group" aria-label={t("codex.apiService.logs.columnSettings")}>
                      {LOG_COLUMNS.map(({ id }) => <button
                        type="button"
                        key={id}
                        className="codex-request-log-column-option"
                        aria-pressed={columnVisible(id)}
                        disabled={columnRequired(id)}
                        onClick={() => toggleColumn(id)}
                      >
                        <span className={`codex-request-log-column-check ${columnVisible(id) ? "checked" : ""}`} aria-hidden="true">{columnVisible(id) && <Check size={12} />}</span>
                        {t(`codex.apiService.logs.columns.${id}`)}
                      </button>)}
                    </div>}
                  </div>
                </div>
                <div className="codex-api-service-log-list">
                  {requestLogError && (
                    <div className="codex-api-service-message error">
                      <CircleAlert size={15} />
                      <span>{requestLogError}</span>
                    </div>
                  )}
                  {initialLoading && requestLogEvents.length === 0 && (
                    <div className="codex-api-service-empty">
                      {t("codex.apiService.logs.loading", "正在加载请求日志")}
                    </div>
                  )}
                  {requestLogEvents.length > 0 && <div className="codex-request-log-scroll" tabIndex={0} role="region" aria-label={t("codex.localAccess.requestLogTitle")} aria-busy={requestLogLoading}>
                    <table className="codex-request-log-table" style={{ minWidth: activeColumns.reduce((width, column) => width + column.width, actionWidth) }}>
                      <colgroup>
                        {activeColumns.map(({ id, width }) => <col key={id} style={{ width }} />)}
                        <col style={{ width: actionWidth }} />
                      </colgroup>
                      <thead><tr>
                        {activeColumns.map(({ id }) => <th key={id} scope="col" title={t(`codex.apiService.logs.columns.${id}`)} className={id === "cost" ? "numeric" : undefined}>{t(`codex.apiService.logs.columns.${id}`)}</th>)}
                        <th scope="col" className="codex-request-log-actions" title={t("codex.apiService.logs.columns.actions")}>{t("codex.apiService.logs.columns.actions")}</th>
                      </tr></thead>
                      <tbody>{requestLogEvents.map((event, index) => {
                        const acp = event.tokenBreakdown?.acp;
                        const contextUsage = acp?.context_used != null
                          ? [acp.context_used, acp.context_window].filter((n): n is number => n != null).map(formatCompactNumber).join(" / ")
                          : null;
                        const usageStatus = requestUsageStatus(event);
                        const fullErrorDetail = cleanRequestLogErrorDetail(event.errorMessage);
                        const fallbackSummaryKey = authorizationFallbackSummaryKey(event.authorizationFallback);
                        const fallbackAccount = event.authorizationFallback ? maskAccountText(resolveCodexAccountReferenceDisplayName(event.authorizationFallback.fromAccountId, null, accountDisplayNames, t("common.apiKeyAccount"))) : "";
                        const errorDetail = truncateRequestLogErrorDetail(fullErrorDetail);
                        const accountDisplayName = resolveCodexAccountReferenceDisplayName(event.accountId, event.email, accountDisplayNames, t("common.apiKeyAccount")) || "—";
                        const maskedAccount = maskAccountText(accountDisplayName);
                        const adaptation = recordedServiceTierAdaptation(event.serviceTierAdaptation);
                        const originalTier = adaptation?.requestedTier ?? event.requestedServiceTier?.trim() ?? "";
                        const originalTierKey = requestedServiceTierLabelKey(originalTier);
                        const requestedTier = (adaptation?.sentTier ?? originalTier).toLowerCase();
                        const speed = ["priority", "fast"].includes(requestedTier) ? "fast"
                          : requestedTier === "ultrafast" ? "ultrafast"
                          : ["standard", "default"].includes(requestedTier) ? "standard" : null;
                        // 与请求模型相同时也保留实际上游模型；旧记录缺失时不推断。
                        const { requestedModel, upstreamModel } = resolveCodexApiServiceLogModelPair(event);
                        const apiKeyLabel = event.apiKeyId === INTERNAL_API_KEY_ID
                          ? t("codex.localAccess.internalSchedulerLabel", "Internal scheduler")
                          : event.apiKeyLabel || event.apiKeyId || "—";
                        const connectionLabel = event.connectionSource
                          ? `${sourceLabels[event.connectionSource.kind]} · ${event.connectionSource.peerIp}`
                          : sourceLabels.unknown;
                        const instanceLabel = resolveClientInstanceLabel(event.clientInstanceId, codexInstances, t);
                        const reasoning = event.reasoningEffort && recordedReasoningLabel(event.reasoningEffort, t);
                        const topPDriftValue = hasTopPDriftWarning(event) ? formatObservedTopP(event.observedTopP) : null;
                        return <tr key={`${event.timestamp}-${event.requestId || event.apiKeyId}-${index}`}>
                          {columnVisible("time") && <td><span className="codex-request-log-time">{formatDateTime(event.timestamp)}</span></td>}
                          {columnVisible("model") && <td>
                            <div className="codex-request-log-model">
                              <strong title={requestedModel}>{requestedModel}</strong>
                              {upstreamModel && <span className="codex-request-log-truncate codex-request-log-upstream" title={`${t("codex.apiService.logs.upstreamModel", "实际模型")}: ${upstreamModel}`}>↳ {upstreamModel}</span>}
                              <div className="codex-request-log-tags">
                                <span className="codex-api-service-pill muted">{requestKindLabel(event.requestKind, t)}</span>
                                {reasoning && <span className="codex-api-service-pill muted" title={t("codex.apiService.logs.reasoningEffort") + " · " + reasoning}>{reasoning}</span>}
                                {adaptation?.reason === 'official_default_only' ? <span className="codex-request-log-speed standard adjusted" title={t("codex.apiService.logs.officialDefaultSpeed")}>
                                  {t("codex.apiService.logs.speedAdjusted", { tier: originalTierKey ? t(originalTierKey) : originalTier })}
                                </span> : speed && <span className={`codex-request-log-speed ${speed}`} title={t(adaptation ? "codex.apiService.logs.sentTier" : "codex.apiService.logs.requestedTier", { tier: t(`codex.speed.${speed}`) })}>
                                  {speed !== "standard" && <Zap size={12} aria-hidden="true" />}
                                  {t(`codex.speed.${speed}`)}
                                </span>}
                              </div>
                            </div>
                          </td>}
                          {columnVisible("result") && <td>
                            <div className="codex-request-log-stack">
                              <span className={`codex-api-service-pill ${event.success ? "success" : "error"}`}>{event.success ? t("codex.localAccess.requestLogSuccess", "成功") : t("codex.localAccess.requestLogFailed", "失败")}</span>
                              {topPDriftValue && <span className="codex-api-service-pill codex-request-log-top-p-warning" title={t("codex.requestDiagnostics.topPDrift.detail", { value: topPDriftValue })}><AlertTriangle size={12} aria-hidden="true" />{t("codex.requestDiagnostics.topPDrift.badge", { value: topPDriftValue })}</span>}
                              {fallbackSummaryKey && <span className="codex-api-service-pill muted codex-request-log-fallback" title={`${fallbackAccount} · ${t(authorizationFallbackReasonKey(event.authorizationFallback!.reason))}`}><Route size={12} aria-hidden="true" />{t(fallbackSummaryKey)}</span>}
                              {event.httpStatus ? <span>{t("codex.apiService.logs.httpStatus", { status: event.httpStatus, defaultValue: "HTTP {{status}}" })}</span> : null}
                              {(event.errorCategory || errorDetail) && <span className="codex-request-log-truncate codex-request-log-error" title={fullErrorDetail || event.errorCategory}>{event.errorCategory || errorDetail}</span>}
                            </div>
                          </td>}
                          {columnVisible("source") && <td>{(
                            <details className="workspace-log-source">
                              <summary title={[apiKeyLabel, instanceLabel, connectionLabel].join(' · ')}>
                                <span className="workspace-truncate">{apiKeyLabel}</span>
                                <span className="workspace-truncate" title={event.clientInstanceId || instanceLabel}>{instanceLabel}</span>
                              </summary>
                              <span>{t('codex.apiService.logs.connectionSource')} · {connectionLabel}</span>
                              <span>{t('codex.requestDiagnostics.authorizationRoute')} · {t(requestAuthorizationRouteKey(event.accountId, event.authorizationRoute))}</span>
                            </details>
                          )}</td>}
                          {columnVisible("account") && <td>{logAccount(event.accountId, maskedAccount)}</td>}
                          {columnVisible("tokens") && <td><div className="codex-request-log-token-grid">
                            {usageStatus ? (
                              <span className="codex-request-log-truncate" title={t(usageStatus)}>{t(usageStatus)}</span>
                            ) : ([["tokenInput", event.inputTokens], ["tokenOutput", event.outputTokens], ["tokenCache", event.cachedTokens], ["tokenTotal", event.totalTokens]] as const).map(([key, count]) => <span key={key} className={key === "tokenTotal" ? "codex-request-log-token-total" : undefined}>
                              <span className="codex-request-log-label" title={t(`codex.apiService.logs.${key}`)}>{t(`codex.apiService.logs.${key}`)}</span><span className="codex-request-log-token-value" title={String(count)}>{formatCompactNumber(count)}</span>
                            </span>)}
                            {contextUsage && (
                              <span title={[acp?.context_used, acp?.context_window].filter((n) => n != null).join(" / ")}>
                                <span className="codex-request-log-label" title={t("codex.apiService.logs.acpContext")}>{t("codex.apiService.logs.acpContext")}</span>
                                <span className="codex-request-log-token-value">{contextUsage}</span>
                              </span>
                            )}
                            {acp?.credits != null && (
                              <span title={String(acp.credits)}>
                                <span className="codex-request-log-label" title={t("codex.apiService.logs.acpCredits")}>{t("codex.apiService.logs.acpCredits")}</span>
                                <span className="codex-request-log-token-value">{acp.credits.toLocaleString(undefined, { maximumFractionDigits: 6 })}</span>
                              </span>
                            )}
                            {event.inputTextCharacters != null && (
                              <span title={t("codex.apiService.logs.inputTextCharactersHint")}>
                                <span className="codex-request-log-label" title={t("codex.apiService.logs.inputTextCharacters")}>{t("codex.apiService.logs.inputTextCharacters")}</span>
                                <span className="codex-request-log-token-value">{event.inputTextCharacters.toLocaleString()}</span>
                              </span>
                            )}
                            {event.totalTokens >= requestLogTokenThreshold && (
                              <span className="codex-request-log-high-token" title={thresholdHint}>
                                <Zap size={12} aria-hidden="true" />
                                {t("codex.apiService.logs.highTokenBadge")}
                              </span>
                            )}
                          </div></td>}
                          {columnVisible("cost") && <td className="numeric">{acp?.cost
                            ? <span className="codex-request-log-truncate" title={String(acp.cost.amount) + " " + acp.cost.currency}>{acp.cost.amount.toLocaleString(undefined, { maximumFractionDigits: 6 })} {acp.cost.currency}</span>
                            : usageStatus && !event.estimatedCostUsd ? "—" : formatUsdCost(event.estimatedCostUsd)}</td>}
                          {columnVisible("performance") && <td><div className="codex-request-log-stack codex-request-log-performance">
                            <span title={t("codex.requestDiagnostics.firstResponseHint")}><span className="codex-request-log-label" title={t("codex.requestDiagnostics.firstResponse")}>{t("codex.requestDiagnostics.firstResponse")}</span><span>{hasRequestFirstResponse(event.firstResponseMs) ? formatLatencyMs(event.firstResponseMs) : "—"}</span></span>
                            <span><span className="codex-request-log-label" title={t("codex.requestDiagnostics.totalLatency")}>{t("codex.requestDiagnostics.totalLatency")}</span><span>{formatLatencyMs(event.latencyMs)}</span></span>
                            <span><span className="codex-request-log-label" title={t("common.outputSpeed.label")}>{t("common.outputSpeed.label")}</span><CodexOutputSpeed event={event} t={t} hideLabel /></span>
                          </div></td>}
                          {columnVisible("proxy") && <td><CodexRequestProxyLabel route={event.proxyRoute} t={t} /></td>}
                          {columnVisible("requestId") && <td><span className="codex-request-log-truncate codex-request-log-id" title={event.requestId}>{event.requestId || "—"}</span></td>}
                          <td className="codex-request-log-actions">{event.requestId && <button type="button" className="btn btn-secondary btn-sm" title={t("codex.requestDiagnostics.details")} onClick={() => setSelectedRequest(event)}><span className="codex-request-log-truncate">{t("codex.requestDiagnostics.details")}</span></button>}</td>
                        </tr>;
                      })}</tbody>
                    </table>
                  </div>}
                  {!initialLoading &&
                    !requestLogError &&
                    requestLogEvents.length === 0 && (
                      <div className="codex-api-service-empty">
                        {t("codex.localAccess.requestLogEmpty", "暂无请求日志")}
                      </div>
                    )}
                </div>
                <PaginationControls
                  totalItems={requestLogTotal}
                  currentPage={requestLogCurrentPage}
                  totalPages={requestLogTotalPages}
                  pageSize={requestLogPageSize}
                  pageSizeOptions={REQUEST_LOG_PAGE_SIZE_OPTIONS}
                  rangeStart={requestLogRangeStart}
                  rangeEnd={requestLogRangeEnd}
                  canGoPrevious={requestLogCurrentPage > 1}
                  canGoNext={requestLogCurrentPage < requestLogTotalPages}
                  onPageSizeChange={(pageSize) => {
                    setRequestLogPageSize(
                      normalizeRequestLogPageSize(pageSize),
                    );
                    setRequestLogPage(1);
                  }}
                  onPreviousPage={() =>
                    setRequestLogPage((page) => Math.max(1, page - 1))
                  }
                  onNextPage={() =>
                    setRequestLogPage((page) =>
                      Math.min(requestLogTotalPages, page + 1),
                    )
                  }
                />
                {selectedRequest && <CodexRequestDetailModal onOpenRouting={() => { setSelectedRequest(null); props.onOpenRouting(); }} accounts={props.localAccessAccounts} onOpenTimeoutSettings={(field) => { setSelectedRequest(null); props.openTimeoutSettings(field); }} accountDisplayNames={accountDisplayNames} event={selectedRequest} maskAccountText={maskAccountText} onClose={() => setSelectedRequest(null)} />}
              </>
  );
}
