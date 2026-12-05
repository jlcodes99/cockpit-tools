import { resolveCodexAccountReferenceDisplayName } from "../../utils/codexAccountDisplayName";
import { useCallback, useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { useTranslation } from 'react-i18next';
import { Activity, CheckCircle2, ChevronDown, CircleAlert, Clock3, Copy, FileJson, Gauge, Info, RefreshCw, Route, X, XCircle } from 'lucide-react';
import type { CodexLocalAccessRequestDetail, CodexLocalAccessUsageEvent, CodexResponsesHistoryRejection } from '../../types/codexLocalAccess';
import { getCodexLocalAccessRequestDetail } from '../../services/codexLocalAccessService';
import { formatRequestDiagnosticError, formatRequestPayloadBody, hasRequestFirstResponse, recordedServiceTierAdaptation, requestAuthorizationRouteKey, requestDiagnosticErrorSource, requestDiagnosticPhaseKey, requestedServiceTierLabelKey } from '../../utils/codexRequestDiagnostics';
import { useEscCloseTopmost } from '../../hooks/useEscClose';
import { useModalFocusTrap } from '../../hooks/useModalFocusTrap';
import { useModalScrollLock } from '../../hooks/useModalScrollLock';
import { ModalErrorMessage } from '../ModalErrorMessage';
import { SingleSelectDropdown } from '../SingleSelectDropdown';
import { CodexRequestTimeoutHint } from './CodexRequestTimeoutHint';
import { CodexCapabilityFallbackTrace } from './CodexCapabilityFallbackTrace';
import { CodexAuthorizationFallbackTrace } from './CodexAuthorizationFallbackTrace';
import type { RequestTimeoutField } from '../../utils/codexRequestDiagnostics';
import { CodexOutputSpeed } from './CodexOutputSpeed';
import { CodexRequestIdentityHeaders } from './CodexRequestIdentityHeaders';
import { formatTrafficBytes } from '../../utils/codexProxyTraffic';
import './CodexRequestIdentityHeaders.css';
import './CodexRequestDiagnostics.css';
import { DiagnosticStatus, DiagnosticText } from '../DiagnosticDialog';

const historyShapeFields = ['inputItems', 'messages', 'toolCalls', 'toolOutputs', 'compactionItems', 'hasPreviousResponse', 'hasCompactionControl'] as const;
const historyRejectionFlags = ['compactionRequest', 'rebuiltHistory', 'recoveredContinuation'] as const;

function CodexHistoryRejectionTrace({ rejection, title, hint }: {
  rejection: CodexResponsesHistoryRejection;
  title: string;
  hint: string;
}) {
  return <details className="codex-request-history-rejection">
    <summary>{title}</summary>
    <p className="codex-request-diagnostics-hint">{hint}</p>
    {(['client', 'upstream'] as const).map((side) => <div key={side} className="codex-request-attempt-meta">
      {historyShapeFields.map((field) => <span key={field}>
        <code>{side}.{field}</code>: <strong>{String(rejection[side][field])}</strong>
      </span>)}
    </div>)}
    <div className="codex-request-attempt-meta">
      {historyRejectionFlags.map((flag) => <span key={flag}>
        <code>{flag}</code>: <strong>{String(rejection[flag])}</strong>
      </span>)}
    </div>
  </details>;
}

export function CodexRequestDetailModal({ event, accountDisplayNames = new Map(), maskAccountText, onOpenTimeoutSettings, onClose }: {
  event: CodexLocalAccessUsageEvent;
  accountDisplayNames?: ReadonlyMap<string, string>;
  maskAccountText: (value?: string | null) => string;
  onOpenTimeoutSettings?: (field: RequestTimeoutField) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const dialog = useRef<HTMLDivElement>(null);
  const active = useRef(true);
  const version = useRef(0);
  const [detail, setDetail] = useState<CodexLocalAccessRequestDetail | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState('');
  const [errorScrollKey, setErrorScrollKey] = useState(0);
  const [selectedPayload, setSelectedPayload] = useState('0');
  const [showHeaders, setShowHeaders] = useState(false);
  const [notice, setNotice] = useState('');
  useEscCloseTopmost(true, onClose, dialog);
  useModalFocusTrap(dialog, true);
  useModalScrollLock(true);
  const load = useCallback(async () => {
    const requestVersion = ++version.current;
    setLoading(true); setError(''); setNotice('');
    try {
      const value = await getCodexLocalAccessRequestDetail(event.requestId);
      if (active.current && version.current === requestVersion) { setDetail(value); setSelectedPayload('0'); setShowHeaders(false); }
    } catch (cause) {
      if (active.current && version.current === requestVersion) { setError(formatRequestDiagnosticError(cause, t)); setErrorScrollKey((value) => value + 1); }
    } finally {
      if (active.current && version.current === requestVersion) setLoading(false);
    }
  }, [event.requestId, t]);
  useEffect(() => {
    active.current = true;
    setDetail(null);
    void load();
    return () => { active.current = false; version.current++; };
  }, [load]);
  const copy = async (value: string) => {
    const currentVersion = version.current;
    setError(''); setNotice('');
    try {
      await navigator.clipboard.writeText(value);
      if (active.current && version.current === currentVersion) setNotice(t('common.success'));
    } catch (cause) {
      if (active.current && version.current === currentVersion) { setError(formatRequestDiagnosticError(cause, t)); setErrorScrollKey((value) => value + 1); }
    }
  };
  const payload = detail?.payloads[Number(selectedPayload)];
  const firstResponseMs = detail?.firstResponseMs ?? event.firstResponseMs;
  const requestSize = detail?.attempts.find((attempt) => attempt.requestSize)?.requestSize;
  const upstreamSize = detail?.attempts.find((attempt) => attempt.upstreamRequestBytes != null);
  const recordedRequestBytes = Math.max(
    requestSize?.totalBytes ?? 0,
    ...(detail?.attempts.map((attempt) => attempt.upstreamRequestBytes ?? 0) ?? []),
  ) || null;
  const overloadRetry = detail?.attempts.filter((attempt) => attempt.overloadRetry).pop()?.overloadRetry;
  const hasOutcomeDetails = Boolean(overloadRetry || (!event.success && (detail || event.errorCategory)));
  const tierLabel = (tier: string) => {
    const key = requestedServiceTierLabelKey(tier);
    return key ? t(key) : tier;
  };
  const finalAttempt = detail?.attempts.filter((attempt) => attempt.authorizationRoute && attempt.transport !== 'preflight').pop();
  const adaptation = recordedServiceTierAdaptation(event.serviceTierAdaptation ?? finalAttempt?.serviceTierAdaptation);
  const originalTier = adaptation?.requestedTier ?? event.requestedServiceTier?.trim() ?? '';
  const requestedTierLabel = tierLabel(originalTier);
  const sentTier = adaptation?.sentTier ?? event.requestedServiceTier ?? '';
  const hasRecordedRates = event.modelPricingVersion > 0 && (event.cachedInputUsdPerMillion != null
    || event.inputUsdPerMillion > 0 || event.outputUsdPerMillion > 0);
  const pricingTier = hasRecordedRates
    ? tierLabel(event.serviceTier && event.serviceTier !== 'auto' ? event.serviceTier : 'standard') : '—';
  const priceFormat = new Intl.NumberFormat(undefined, { style: 'currency', currency: 'USD', maximumFractionDigits: 10 });
  return createPortal(<div className="modal-overlay codex-request-detail-overlay">
    <div className="modal codex-request-detail-modal" ref={dialog} role="dialog" aria-modal="true" aria-labelledby="codex-request-detail-title" tabIndex={-1}>
      <div className="modal-header">
        <div className="codex-request-detail-heading"><span className="codex-request-detail-icon"><Activity size={19} aria-hidden="true" /></span><h3 id="codex-request-detail-title">{t('codex.requestDiagnostics.title')}</h3></div>
        <button type="button" className="modal-close" aria-label={t('common.close')} onClick={onClose}><X size={20} /></button>
      </div>
      <div className="modal-body codex-request-detail-body">
        <div className="codex-request-detail-outcome">
          <DiagnosticStatus
            title={t(event.success ? 'codex.localAccess.requestLogSuccess' : 'codex.localAccess.requestLogFailed')}
            success={event.success}
          >
            {hasOutcomeDetails && (
              <div className="codex-request-outcome-meta">
                {!event.success && <>
                  {detail && <span>{t('codex.requestDiagnostics.errorSource')} <strong>{t(`codex.requestDiagnostics.sources.${requestDiagnosticErrorSource(detail)}`)}</strong></span>}
                  {detail?.failurePhase && <span>{t('codex.requestDiagnostics.failurePhase')} <strong>{t(requestDiagnosticPhaseKey(detail.failurePhase))}</strong></span>}
                  {event.errorCategory && <code>{event.errorCategory}</code>}
                </>}
                {overloadRetry && <>
                  <span>{t('codex.requestDiagnostics.overloadRetry')} <strong>{overloadRetry.retry}</strong></span>
                  <span>{t('codex.requestDiagnostics.overloadRecovery')} <strong>{overloadRetry.recoveryMs} ms</strong></span>
                </>}
              </div>
            )}
          </DiagnosticStatus>
          {!event.success && event.errorMessage && (
            <DiagnosticText label={t('common.diagnosticOriginal')} text={event.errorMessage} />
          )}
          <CodexRequestTimeoutHint event={event} requestBytes={recordedRequestBytes} onOpenSettings={onOpenTimeoutSettings} />
        </div>
        <div className="codex-request-detail-id">
          <span>{t('common.requestId')}</span><code>{event.requestId}</code>
          <button type="button" className="btn btn-secondary btn-sm" onClick={() => void copy(event.requestId)}><Copy size={12} />{t('common.copy')}</button>
        </div>
        <div className="codex-request-detail-summary">
          <div className="codex-request-metric"><span><Clock3 size={14} aria-hidden="true" />{t('codex.requestDiagnostics.totalLatency')}</span><strong>{event.latencyMs} ms</strong></div>
          <div className="codex-request-metric"><span><Activity size={14} aria-hidden="true" />{t('codex.requestDiagnostics.firstResponse')}</span><strong>{hasRequestFirstResponse(firstResponseMs) ? `${firstResponseMs} ms` : '—'}</strong></div>
          <div className="codex-request-metric"><span><Gauge size={14} aria-hidden="true" />{t('common.outputSpeed.label')}</span><strong><CodexOutputSpeed event={event} t={t} hideLabel /></strong></div>
          {event.inputTextCharacters != null && <div className="codex-request-metric" title={t('codex.apiService.logs.inputTextCharactersHint')}>
            <span>{t('codex.apiService.logs.inputTextCharacters')}</span><strong>{event.inputTextCharacters.toLocaleString()}</strong>
          </div>}
        </div>
        <p className="codex-request-diagnostics-hint codex-request-detail-explanation"><Info size={14} aria-hidden="true" /><span>{t('codex.requestDiagnostics.firstResponseHint')}</span></p>
        {requestSize && <section className="codex-request-detail-section">
          <h4>{t('codex.requestDiagnostics.requestSizeTitle')}</h4>
          <div className="codex-request-detail-summary">
            {([
              ['requestBytes', requestSize.totalBytes], ['historyBytes', requestSize.inputBytes],
              ['toolsBytes', requestSize.toolsBytes], ['instructionsBytes', requestSize.instructionsBytes],
            ] as const).map(([key, bytes]) => <div className="codex-request-metric" key={key}><span>{t(`codex.requestDiagnostics.${key}`)}</span><strong>{formatTrafficBytes(bytes)}</strong></div>)}
            {upstreamSize?.upstreamRequestBytes != null && <div className="codex-request-metric"><span>{t('codex.requestDiagnostics.upstreamPayload', { sequence: upstreamSize.sequence })}</span><strong>{formatTrafficBytes(upstreamSize.upstreamRequestBytes)}</strong></div>}
          </div>
          <p className="codex-request-diagnostics-hint">{t('codex.requestDiagnostics.requestSizeHint')}</p>
        </section>}
        <p className="codex-request-diagnostics-hint">{t('codex.requestDiagnostics.authorizationRoute')}: {t(requestAuthorizationRouteKey(event.accountId, event.authorizationRoute))}</p>
        <section className="codex-request-detail-section" aria-labelledby="codex-request-tier-title">
          <h4 id="codex-request-tier-title"><Gauge size={16} aria-hidden="true" />{t('codex.apiService.logs.serviceTier')}</h4>
          <p>{t(adaptation ? 'codex.apiService.logs.originalTier' : 'codex.apiService.logs.requestedTier', { tier: requestedTierLabel || '—' })}</p>
          <p>{t('codex.apiService.logs.sentTier', { tier: tierLabel(sentTier) || '—' })}</p>
          <p>{t('codex.apiService.logs.responseTier', { tier: event.responseServiceTier?.trim() || '—' })}</p>
          <p>{t('codex.apiService.logs.billingTier', { tier: pricingTier })}</p>
          {adaptation?.reason === 'official_default_only' && <p className="codex-request-diagnostics-hint">{t('codex.apiService.logs.officialDefaultSpeed')}</p>}
          {adaptation?.reason === 'member_speed' && <p className="codex-request-diagnostics-hint">{t('codex.apiService.routing.memberSpeedHint')}</p>}
          {hasRecordedRates && <>
            <div className="codex-request-detail-summary">
              {([
                ['pricingInput', event.inputUsdPerMillion],
                ['pricingCache', event.cachedInputUsdPerMillion],
                ['pricingOutput', event.outputUsdPerMillion],
              ] as const).map(([key, price]) => <div className="codex-request-metric" key={key}>
                <span>{t('codex.apiService.models.' + key)}</span><strong>{price == null ? '—' : priceFormat.format(price)}</strong>
              </div>)}
            </div>
            <p className="codex-request-diagnostics-hint">{t('codex.apiService.models.pricingDesc')}</p>
          </>}
        </section>
        {!event.success && <p className="codex-request-diagnostics-hint">{t('codex.requestDiagnostics.toolExecutionHint')}</p>}
        {loading && <p className="codex-request-diagnostics-hint" role="status">{t('common.loading')}</p>}
        {!loading && !detail && !error && <p>{t('codex.requestDiagnostics.unavailable')}</p>}
        {detail && <>
          <CodexRequestIdentityHeaders detail={detail} t={t} accountDisplayNames={accountDisplayNames} maskAccountText={maskAccountText} onCopy={copy} />
          <section className="codex-request-detail-section" aria-labelledby="codex-request-attempts-title">
            <h4 id="codex-request-attempts-title"><Route size={16} aria-hidden="true" />{t('codex.requestDiagnostics.attempts')}<span className="codex-request-section-count">{detail.attempts.length}</span></h4>
            {detail.attempts.length === 0 ? <p className="codex-request-diagnostics-hint">{t('codex.requestDiagnostics.noAttempts')}</p> : <ol className="codex-request-attempts">
              {detail.attempts.map((attempt) => <li key={attempt.sequence}>
                <span className="codex-request-attempt-number">{attempt.sequence}</span>
                <div className="codex-request-attempt-content">
                  <div className="codex-request-attempt-heading">
                    <strong>{maskAccountText(resolveCodexAccountReferenceDisplayName(attempt.accountId, attempt.accountEmail, accountDisplayNames, t("common.apiKeyAccount")))}</strong>
                    <span className={`codex-request-attempt-status ${attempt.success ? 'success' : 'error'}`}>
                      {attempt.success ? <CheckCircle2 size={13} aria-hidden="true" /> : <XCircle size={13} aria-hidden="true" />}
                      {t(attempt.success ? 'codex.localAccess.requestLogSuccess' : 'codex.localAccess.requestLogFailed')}
                    </span>
                  </div>
                  {attempt.imageRequest && <div className="codex-request-attempt-meta">
                    {attempt.imageRequest.requestedModel && <span>{t('codex.apiService.accountModelMappings.clientModel')} <code>{attempt.imageRequest.requestedModel}</code></span>}
                    <span>{t('codex.localAccess.imageAccounts.upstreamModel')} <code>{attempt.imageRequest.upstreamModel}</code></span>
                    {attempt.imageRequest.responsesModel && <span>{t('codex.localAccess.imageGenerationMainModel.label')} <code>{attempt.imageRequest.responsesModel}</code></span>}
                    {attempt.imageRequest.upstreamStatus != null && attempt.imageRequest.upstreamStatus !== attempt.status &&
                      <span>{t('codex.requestDiagnostics.phases.upstream_response')} HTTP {attempt.imageRequest.upstreamStatus}</span>}
                  </div>}
                  <div className="codex-request-attempt-meta">{!attempt.imageRequest && <code>{attempt.modelId}</code>}<span className="codex-request-transport">{attempt.transport}</span>
                    <span>{t(requestAuthorizationRouteKey(attempt.accountId, attempt.authorizationRoute))}</span>
                    {attempt.transport === 'preflight'
                      ? <span>{t('codex.requestDiagnostics.authorizationFallback.localPreflight')}</span>
                      : attempt.status != null && attempt.status >= 100 && attempt.status <= 599 && <span>HTTP {attempt.status}</span>}
                    <span className="codex-request-attempt-latency"><Clock3 size={12} aria-hidden="true" />{attempt.latencyMs} ms</span>
                  </div>
                  {attempt.startedAtMs > 0 && <time dateTime={new Date(attempt.startedAtMs).toISOString()}>{new Date(attempt.startedAtMs).toLocaleString()}</time>}
                  {attempt.failurePhase && <p className="codex-request-attempt-error">{t(requestDiagnosticPhaseKey(attempt.failurePhase))}</p>}
                  {attempt.errorMessage && <p className="codex-request-attempt-error">{attempt.errorMessage}</p>}
                  {attempt.responsesHistoryRejection && <CodexHistoryRejectionTrace
                    rejection={attempt.responsesHistoryRejection}
                    title={t('codex.requestDiagnostics.historyRejectionTitle')}
                    hint={t('codex.requestDiagnostics.historyRejectionHint')} />}
                  {attempt.errorCategory && <p className="codex-request-diagnostics-hint"><code>{attempt.errorCategory}</code></p>}
                  {attempt.upstreamRequestId && <p className="codex-request-diagnostics-hint">{t('codex.requestDiagnostics.upstreamRequestId')}: <code>{attempt.upstreamRequestId}</code></p>}
                  {attempt.responseModel && <>
                    <p className="codex-request-attempt-meta"><span>{t('codex.requestDiagnostics.responseModel')} <code>{attempt.responseModel}</code></span></p>
                    {attempt.modelId && attempt.responseModel !== attempt.modelId && <p className="codex-request-diagnostics-hint">
                      <CircleAlert size={13} aria-hidden="true" /> {t('codex.requestDiagnostics.responseModelDiffers')}
                    </p>}
                  </>}
                  <CodexAuthorizationFallbackTrace trace={attempt.authorizationFallback} />
                  {recordedServiceTierAdaptation(attempt.serviceTierAdaptation)?.reason === 'official_default_only' && <div className="codex-request-diagnostics-hint">
                    <p>{t('codex.apiService.logs.speedAdjusted', { tier: tierLabel(attempt.serviceTierAdaptation!.requestedTier) })}</p>
                    <p>{t('codex.apiService.logs.officialDefaultSpeed')}</p>
                  </div>}
                  <CodexCapabilityFallbackTrace trace={attempt.capabilityFallback} accountDisplayNames={accountDisplayNames} maskAccountText={maskAccountText} />
                </div>
              </li>)}
            </ol>}
            {detail.truncated && <p className="codex-request-diagnostics-hint">{t('codex.requestDiagnostics.detailTruncated')}</p>}
          </section>
          <section className="codex-request-detail-section" aria-labelledby="codex-request-payloads-title">
            <h4 id="codex-request-payloads-title"><FileJson size={16} aria-hidden="true" />{t('codex.requestDiagnostics.payloads')}</h4>
            {detail.payloads.length === 0 ? <div className="codex-request-payload-empty"><FileJson size={24} aria-hidden="true" /><p>{t('codex.requestDiagnostics.noPayloads')}</p></div> : <div className="codex-request-payload-panel">
              <SingleSelectDropdown value={selectedPayload} options={detail.payloads.map((item, index) => ({ value: String(index), label: item.stage === 'client'
                ? t('codex.requestDiagnostics.clientPayload')
                : t('codex.requestDiagnostics.upstreamPayload', { sequence: item.attemptSequence ?? index }) }))}
                ariaLabel={t('codex.requestDiagnostics.payloads')} onChange={(value) => { setSelectedPayload(value); setShowHeaders(false); setError(''); setNotice(''); }} />
              {payload && <>
                <div className="codex-request-payload-meta"><span>{payload.transport}</span><span>{payload.contentType}</span><span>{payload.originalBytes} B</span>
                  <button type="button" className="btn btn-secondary btn-sm" onClick={() => void copy(payload.body)}><Copy size={12} />{t('common.copy')}</button></div>
                {payload.headers && Object.keys(payload.headers).length > 0 && <>
                  <button type="button" className="btn btn-ghost btn-sm codex-request-headers-toggle" aria-expanded={showHeaders} onClick={() => setShowHeaders((value) => !value)}>
                    <ChevronDown size={14} />{t('codex.requestDiagnostics.headers')}
                  </button>
                  {showHeaders && <pre>{JSON.stringify(payload.headers, null, 2)}</pre>}
                </>}
                <pre className="codex-request-payload-body">{formatRequestPayloadBody(payload)}</pre>
                {payload.truncated && <p className="codex-request-diagnostics-hint">{t('codex.requestDiagnostics.payloadTruncated')}</p>}
                {payload.sha256 && <p className="codex-request-payload-hash">SHA-256: <code>{payload.sha256}</code></p>}
              </>}
              <p className="codex-request-diagnostics-hint">{t('codex.requestDiagnostics.privacyHint')}</p>
            </div>}
          </section>
        </>}
        <ModalErrorMessage message={error} position="bottom" scrollKey={errorScrollKey} />
        {notice && <p className="codex-request-detail-notice" role="status">{notice}</p>}
      </div>
      <div className="modal-footer">
        <button type="button" className="btn btn-secondary" disabled={loading} onClick={() => void load()}><RefreshCw size={14} />{t('common.refresh')}</button>
        <button type="button" className="btn btn-primary" onClick={onClose}>{t('common.close')}</button>
      </div>
    </div>
  </div>, document.body);
}
