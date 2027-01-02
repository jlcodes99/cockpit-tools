import { useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { useTranslation } from 'react-i18next';
import {
  AlertTriangle,
  CheckCircle2,
  Eye,
  HelpCircle,
  LoaderCircle,
  RefreshCw,
  ShieldAlert,
  Square,
} from 'lucide-react';
import {
  artifactPelican,
  fingerprintPrepareChallengesPelican,
  fingerprintStopProbePelican,
  retryPelican,
} from '../../../services/codexPelicanService';
import { useCodexPelicanStore } from '../../../stores/useCodexPelicanStore';
import type {
  CodexPelicanArtifact,
  CodexPelicanBatch,
  CodexPelicanItem,
  FingerprintCandidate,
  FingerprintSampleSummary,
  FingerprintSummary,
} from '../../../types/codexPelican';
import { ModalErrorMessage, useModalErrorState } from '../../ModalErrorMessage';
import { pelicanError } from './pelicanUtils';

export interface TokenUsageSummary {
  input: number;
  output: number;
  total?: number;
  reasoning?: number;
}

function readOptionalNumber(record: Record<string, unknown>, key: string): number | undefined {
  const value = record[key];
  return typeof value === 'number' && Number.isSafeInteger(value) && value >= 0 ? value : undefined;
}

function readNestedReasoningTokens(record: Record<string, unknown>, key: string): number | undefined {
  const nested = record[key];
  if (!nested || typeof nested !== 'object') return undefined;
  return readOptionalNumber(nested as Record<string, unknown>, 'reasoning_tokens')
    ?? readOptionalNumber(nested as Record<string, unknown>, 'reasoningTokens');
}

export function readTokenUsage(usage: unknown): TokenUsageSummary | null {
  if (!usage || typeof usage !== 'object') return null;
  const record = usage as Record<string, unknown>;
  const input = readOptionalNumber(record, 'input_tokens')
    ?? readOptionalNumber(record, 'inputTokens')
    ?? readOptionalNumber(record, 'prompt_tokens');
  const output = readOptionalNumber(record, 'output_tokens')
    ?? readOptionalNumber(record, 'outputTokens')
    ?? readOptionalNumber(record, 'completion_tokens');
  const total = readOptionalNumber(record, 'total_tokens')
    ?? readOptionalNumber(record, 'totalTokens');
  const reasoning = readOptionalNumber(record, 'reasoning_tokens')
    ?? readOptionalNumber(record, 'reasoningTokens')
    ?? readNestedReasoningTokens(record, 'output_tokens_details')
    ?? readNestedReasoningTokens(record, 'completion_tokens_details');
  if (input == null && output == null && total == null && reasoning == null) return null;
  const computedTotal = total ?? (input != null && output != null ? input + output : undefined);
  return {
    input: input ?? 0,
    output: output ?? 0,
    ...(computedTotal != null ? { total: computedTotal } : {}),
    ...(reasoning != null ? { reasoning } : {}),
  };
}

export function sumSampleReasoningTokens(
  artifact: CodexPelicanArtifact | null,
  summaries?: FingerprintSampleSummary[],
): number | undefined {
  // Older batches store usage only in the on-demand artifact. Never read it
  // just to paint a card, and never present a partial sum as the batch total.
  const details = artifact?.fingerprint?.samples ?? [];
  const samples = summaries?.length ? summaries : details;
  if (!samples.length) return undefined;
  let total = 0;
  for (const sample of samples) {
    const detail = details[sample.index];
    const count = ('reasoningTokens' in sample ? sample.reasoningTokens : undefined)
      ?? (detail?.index === sample.index ? readTokenUsage(detail.usage)?.reasoning : undefined);
    if (count == null || !Number.isSafeInteger(count) || count < 0) return undefined;
    total += count;
  }
  return total;
}

export function fingerprintOutputCounts(samples: FingerprintSampleSummary[]) {
  let accepted = 0;
  let expected = 0;
  for (const sample of samples) {
    if (sample.status !== 'completed' || !Number.isFinite(sample.acceptedCount)
      || !Number.isFinite(sample.expectedCount)) continue;
    accepted += sample.acceptedCount;
    expected += sample.expectedCount;
  }
  return accepted < expected ? { accepted, expected } : null;
}

function speedMetric(speed: number | undefined, estimated: boolean | undefined, hint: string, inSummary = false) {
  if (speed == null || !Number.isFinite(speed)) return null;
  const label = `${estimated ? '~' : ''}${Math.round(speed)} tok/s`;
  return (
    <span className="pelican-fp-metric-speed" role="note" tabIndex={inSummary ? undefined : 0}
      title={hint} aria-label={`${label}. ${hint}`}>
      {label}
    </span>
  );
}

function formatNumber(value: number): string {
  return new Intl.NumberFormat().format(Math.round(value));
}

function formatPercent(value: number): string {
  if (value > 0 && value < 0.1) return '<0.1';
  const rounded = Math.round(value * 10) / 10;
  return Number.isInteger(rounded) ? String(rounded) : rounded.toFixed(1);
}

function formatProbability(probability?: number | null): string {
  if (probability == null || !Number.isFinite(probability)) return '—';
  const pct = probability * 100;
  if (pct > 0 && pct < 0.1) return '<0.1%';
  return `${pct.toFixed(1)}%`;
}

function formatTtft(ms?: number): string | null {
  if (ms == null || !Number.isFinite(ms)) return null;
  if (ms < 1000) return `${Math.round(ms)}ms`;
  return `${(ms / 1000).toFixed(1)}s`;
}

function verdictTone(verdict?: string): 'ok' | 'warn' | 'danger' | 'neutral' {
  switch (verdict) {
    case 'match':
      return 'ok';
    case 'same_family':
    case 'low_confidence':
      return 'warn';
    case 'mismatch':
    case 'not_model':
      return 'danger';
    default:
      return 'neutral';
  }
}

export function extractFullCandidates(artifact: CodexPelicanArtifact | null, summary?: FingerprintSummary): FingerprintCandidate[] {
  const analysis = artifact?.fingerprint?.analysis as Record<string, unknown> | undefined;
  if (analysis && Array.isArray(analysis.candidates)) {
    const parsed: FingerprintCandidate[] = [];
    for (const entry of analysis.candidates) {
      if (!entry || typeof entry !== 'object') continue;
      const rec = entry as Record<string, unknown>;
      const modelId = String(rec.modelId ?? rec.model_id ?? rec.id ?? '');
      const name = String(rec.name ?? modelId);
      const family = String(rec.family ?? '');
      const score = typeof rec.score === 'number' ? rec.score : Number(rec.score ?? 0);
      const rawProb = rec.probability;
      const probability = typeof rawProb === 'number' && Number.isFinite(rawProb) ? rawProb : null;
      if (modelId) parsed.push({ modelId, name, family, score, probability });
    }
    if (parsed.length > 0) return parsed;
  }
  return summary?.candidates ?? [];
}

export function PelicanFingerprintCard({
  batch,
  item,
  label,
  mask,
}: {
  batch: CodexPelicanBatch;
  item: CodexPelicanItem;
  label: string;
  mask: (value: string) => string;
}) {
  const { t } = useTranslation();
  const fp = item.fingerprint;
  const [artifact, setArtifact] = useState<CodexPelicanArtifact | null>(null);
  const [detailsOpen, setDetailsOpen] = useState(false);
  const [detailTab, setDetailTab] = useState<'overview' | 'samples' | 'tokenizer'>('overview');
  const [busy, setBusy] = useState(false);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const error = useModalErrorState();

  const terminal = item.status !== 'running' && item.status !== 'queued';
  const retryable = ['failed', 'cancelled', 'interrupted'].includes(item.status);
  const probing = fp?.phase === 'probing' || fp?.tokenizer?.status === 'running';
  const elapsed = item.startedAt == null ? 0 : Math.max(0, (item.finishedAt ?? Date.now()) - item.startedAt) / 1000;
  const tokenUsage = readTokenUsage(item.usage);

  useEffect(() => {
    setArtifact(null);
  }, [batch.id, item.id, item.startedAt]);

  const runAction = async (operation: () => Promise<void>) => {
    if (busy) return;
    setBusy(true);
    error.clear();
    try {
      await operation();
    } catch (cause) {
      error.set(pelicanError(cause, t));
    } finally {
      setBusy(false);
    }
  };

  const openDetails = (tab: 'overview' | 'samples' | 'tokenizer') => {
    void runAction(async () => {
      if (!artifact && terminal) {
        const loaded = await artifactPelican(batch.id, item.id);
        setArtifact(loaded);
      }
      setDetailTab(tab);
      setDetailsOpen(true);
    });
  };

  const closeDetails = () => {
    setDetailsOpen(false);
    error.clear();
    triggerRef.current?.focus();
  };

  const handleRetry = () => {
    void runAction(async () => {
      let preparedChallenges = undefined;
      if (batch.fingerprint?.image) {
        const groups = await fingerprintPrepareChallengesPelican(1);
        const { renderFingerprintChallengeGroup } = await import('./pelicanFingerprintImage');
        preparedChallenges = await renderFingerprintChallengeGroup(groups[0] ?? []);
      }
      const next = await retryPelican(batch.id, item.id, preparedChallenges);
      useCodexPelicanStore.getState().resumeBatch(next);
      setArtifact(null);
    });
  };

  const handleStopProbe = () => {
    void runAction(async () => {
      const next = await fingerprintStopProbePelican(batch.id, item.id);
      useCodexPelicanStore.getState().receive(next);
    });
  };

  const claimedModel = fp?.claimedModel || item.provider?.model || batch.model;
  const responseModels = fp?.responseModels?.length
    ? fp.responseModels
    : item.responseModel
      ? [item.responseModel]
      : [];
  const topCandidates = (fp?.candidates ?? []).slice(0, 3);
  const tone = verdictTone(fp?.matchVerdict);
  const ttftLabel = formatTtft(fp?.medianTtftMs);
  const speedHint = t('pelican.fingerprint.speedTooltip');
  const speed = speedMetric(fp?.medianTokensPerSecond, fp?.speedEstimated, speedHint);
  const reasoningTokens = sumSampleReasoningTokens(artifact, fp?.samples)
    ?? (fp?.tokenizerEnabled ? undefined : tokenUsage?.reasoning);
  const quotaLabel = item.quota?.consumedPercent != null
    ? t('pelican.quotaUsed', { percent: formatPercent(item.quota.consumedPercent) })
    : item.quota?.remainingPercent != null
      ? t('pelican.quotaLeft', { percent: formatPercent(item.quota.remainingPercent) })
      : null;

  const samples = fp?.samples ?? [];
  const completedSamples = samples.filter((s) => s.status === 'completed').length;
  const counts = terminal ? fingerprintOutputCounts(samples) : null;
  const outputSignal = counts ? t('pelican.fingerprint.outputSamplesSummary', counts) : null;
  const hasPrimaryEvidence = Boolean(fp && (fp.predictionName || fp.decision || fp.matchVerdict));
  const verdict = fp?.matchVerdict && fp.decision !== 'not_model' && fp.decision !== 'unscorable'
    ? t(`pelican.fingerprint.verdict.${fp.matchVerdict}`, { defaultValue: fp.matchVerdict })
    : null;
  const hasAuxiliaryObservations = Boolean(
    ttftLabel
    || speed
    || tokenUsage?.total != null
    || reasoningTokens != null
    || outputSignal
    || quotaLabel
    || (item.startedAt != null && terminal),
  );
  const fullCandidates = extractFullCandidates(artifact, fp);

  return (
    <div className="pelican-fp-card-body">
      <div className="pelican-fp-meta-row">
        <span className="pelican-fp-model-pair" title={`${claimedModel}${responseModels.length ? ` → ${responseModels.join(', ')}` : ''}`}>
          <span>{t('pelican.fingerprint.requested')}: <strong>{claimedModel}</strong></span>
          {responseModels.length > 0 && (
            <span>{t('pelican.fingerprint.returned')}: <strong>{responseModels.join(', ')}</strong></span>
          )}
        </span>
        <span className={`pelican-status pelican-status-${item.status}`}>
          {t(`pelican.${item.status}`)}
          {samples.length > 0 && ` · ${completedSamples}/${samples.length}`}
        </span>
      </div>

      {!terminal && (
        <div className="pelican-fp-live">
          <div className="pelican-fp-phase">
            <LoaderCircle className="pelican-spinner" size={14} />
            <span>{t(`pelican.fingerprint.phase.${fp?.phase ?? 'preparing'}`, { defaultValue: fp?.phase ?? '' })}</span>
            <span className="pelican-elapsed">{elapsed.toFixed(0)}s</span>
          </div>
          {samples.length > 0 && (
            <div className="pelican-fp-sample-list">
              {samples.map((sample) => {
                const ratio = sample.expectedCount > 0
                  ? Math.min(100, Math.round((sample.acceptedCount / sample.expectedCount) * 100))
                  : 0;
                return (
                  <div className="pelican-fp-sample-row" key={sample.index}>
                    <span className="pelican-fp-sample-label">
                      {t('pelican.fingerprint.challengeIndex', { index: sample.index + 1 })}
                    </span>
                    <div className="pelican-fp-sample-bar">
                      <div className={`is-${sample.status}`} style={{ width: `${ratio}%` }} />
                    </div>
                    <span className="pelican-fp-sample-count">
                      {sample.acceptedCount}/{sample.expectedCount}
                    </span>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      )}

      {hasPrimaryEvidence && fp && (
        <div
          className="pelican-fp-prediction-box"
          data-evidence="primary"
          role="region"
          aria-label={t('pelican.fingerprint.primaryEvidence')}
        >
          <div className="pelican-fp-evidence-head">
            <span className="pelican-fp-evidence-tag is-primary" title={t('pelican.fingerprint.primaryEvidence')}>
              {t('pelican.fingerprint.primaryEvidence')}
            </span>
            {verdict && (
              <span className={`pelican-fp-chip is-${tone}`} title={verdict}>
                {tone === 'ok' ? <CheckCircle2 size={12} /> : <AlertTriangle size={12} />}
                <span>{verdict}</span>
              </span>
            )}
          </div>
          {fp.decision === 'not_model' ? (
            <div className="pelican-fp-verdict is-danger">
              <ShieldAlert size={15} />
              <span>{t('pelican.fingerprint.verdict.not_model')}</span>
            </div>
          ) : fp.decision === 'unscorable' ? (
            <div className="pelican-fp-verdict is-neutral">
              <HelpCircle size={15} />
              <span>{t('pelican.fingerprint.verdict.unscorable')}</span>
            </div>
          ) : (fp.predictionName || fp.decision) ? (
            <>
              <div className="pelican-fp-top1">
                <div className="pelican-fp-top1-title">
                  <span className="pelican-eyebrow">{t('pelican.fingerprint.prediction')}</span>
                  <strong>{fp.predictionName || fp.predictionId}</strong>
                </div>
                <span className="pelican-fp-prob">
                  {fp.probabilityStatus === 'reference_calibrated'
                    ? formatProbability(fp.probability)
                    : t('pelican.fingerprint.probUnavailable')}
                </span>
              </div>
              {fp.probabilityStatus === 'reference_calibrated' && fp.probability != null && (
                <div className="pelican-fp-prob-track">
                  <div className={`is-${tone}`} style={{ width: `${Math.max(2, Math.min(100, fp.probability * 100))}%` }} />
                </div>
              )}
              {topCandidates.length > 0 && (
                <ol className="pelican-fp-candidates">
                  {topCandidates.map((cand, idx) => (
                    <li key={cand.modelId}>
                      <span className="pelican-fp-cand-rank">{idx + 1}</span>
                      <span className="pelican-fp-cand-name" title={`${cand.name} (${cand.family})`}>{cand.name}</span>
                      <span className="pelican-fp-cand-prob">
                        {cand.probability != null ? formatProbability(cand.probability) : cand.score.toFixed(2)}
                      </span>
                    </li>
                  ))}
                </ol>
              )}
            </>
          ) : null}
        </div>
      )}

      {fp && (
        <div className="pelican-fp-badges">
          {fp.decision && fp.decision !== 'not_model' && fp.decision !== 'unscorable' && (
            <span className="pelican-fp-chip is-ok">
              <CheckCircle2 size={12} />
              {t('pelican.fingerprint.sequencePassed')}
            </span>
          )}
          {fp.imageMode && (
            <span className="pelican-fp-chip is-neutral">{t('pelican.fingerprint.imageModeBadge')}</span>
          )}
          {fp.warnings.map((warning) => (
            <span className="pelican-fp-chip is-warn" key={warning}>
              <AlertTriangle size={12} />
              {t(`pelican.fingerprint.warning.${warning}`, { defaultValue: warning })}
            </span>
          ))}
        </div>
      )}

      {fp?.tokenizer && (
        <div className="pelican-fp-tokenizer-strip">
          <div className="pelican-fp-tokenizer-head">
            <span>{t('pelican.fingerprint.tokenizerLabel')}</span>
            {fp.tokenizer.status === 'running' ? (
              <span className="pelican-fp-tokenizer-progress">
                <LoaderCircle className="pelican-spinner" size={12} />
                {t('pelican.fingerprint.tokenizerProbing', {
                  done: fp.tokenizer.completedProbes,
                  total: fp.tokenizer.totalProbes,
                })}
              </span>
            ) : fp.tokenizer.status === 'completed' && fp.tokenizer.topLabel ? (
              <strong title={fp.tokenizer.topLabel}>
                {fp.tokenizer.topLabel}
                {fp.tokenizer.topProbability != null ? ` (${formatProbability(fp.tokenizer.topProbability)})` : ''}
              </strong>
            ) : (
              <span className="pelican-muted">
                {t(`pelican.fingerprint.tokenizerStatus.${fp.tokenizer.status}`, {
                  defaultValue: fp.tokenizer.status,
                })}
              </span>
            )}
          </div>
          {fp.tokenizer.baselineDrift && (
            <div className="pelican-fp-drift-note">
              <AlertTriangle size={12} />
              <span>
                {t('pelican.fingerprint.baselineDriftHint', {
                  start: fp.tokenizer.baselineStartTokens ?? '?',
                  end: fp.tokenizer.baselineEndTokens ?? '?',
                })}
              </span>
            </div>
          )}
        </div>
      )}

      {item.error && (
        <p className="pelican-cell-error">{pelicanError(item.error, t)}</p>
      )}

      {hasAuxiliaryObservations && (
        <div
          className="pelican-fp-aux-box"
          data-evidence="auxiliary"
          role="region"
          aria-label={t('pelican.fingerprint.auxiliaryObservations')}
        >
          <span className="pelican-fp-evidence-tag is-auxiliary" title={t('pelican.fingerprint.auxiliaryObservations')}>
            {t('pelican.fingerprint.auxiliaryObservations')}
          </span>
          <div className="pelican-fp-metrics">
            {ttftLabel && <span>TTFT {ttftLabel}</span>}
            {speed}
            {tokenUsage?.total != null && <span>{t('pelican.usageTokens', { tokens: formatNumber(tokenUsage.total) })}</span>}
            {reasoningTokens != null && (
              <span>{t('pelican.fingerprint.reasoningTokens', { tokens: formatNumber(reasoningTokens) })}</span>
            )}
            {outputSignal && <span className="pelican-fp-metric-signal">{outputSignal}</span>}
            {quotaLabel && <span>{quotaLabel}</span>}
            {item.startedAt != null && terminal && <span>{elapsed.toFixed(1)}s</span>}
          </div>
        </div>
      )}

      <div className="pelican-fp-actions">
        {probing && (
          <button
            type="button"
            className="btn btn-secondary"
            disabled={busy || batch.status === 'cancelling'}
            onClick={handleStopProbe}
          >
            <Square size={12} />
            {t('pelican.fingerprint.stopProbe')}
          </button>
        )}
        {terminal && (item.startedAt != null || Boolean(fp?.samples?.length) || Boolean(fp?.candidates?.length) || Boolean(fp?.tokenizer)) && (
          <button
            ref={triggerRef}
            type="button"
            className="btn btn-secondary"
            disabled={busy}
            onClick={() => openDetails('overview')}
          >
            <Eye size={12} />
            {t('pelican.fingerprint.inspectDetails')}
          </button>
        )}
        {retryable && (
          <button
            type="button"
            className="btn btn-secondary"
            disabled={busy || batch.status === 'cancelling'}
            onClick={handleRetry}
          >
            <RefreshCw size={12} />
            {t(busy ? 'common.loading' : 'common.windowsOperation.retry')}
          </button>
        )}
      </div>

      {!detailsOpen && <ModalErrorMessage message={error.message} scrollKey={error.scrollKey} />}

      {detailsOpen && createPortal(
        <div className="pelican-detail-overlay">
          <section
            className="pelican-dialog pelican-detail-dialog pelican-fp-detail-dialog"
            role="dialog"
            aria-modal="true"
            aria-labelledby={`pelican-fp-detail-${item.id}`}
            onKeyDown={(event) => {
              event.stopPropagation();
              if (event.key === 'Escape') closeDetails();
            }}
          >
            <header className="pelican-detail-header">
              <div>
                <h3 id={`pelican-fp-detail-${item.id}`}>{label}</h3>
                {item.provider && (
                  <span className="pelican-muted">
                    {mask(item.provider.providerName)} · {item.provider.model}
                  </span>
                )}
              </div>
              <button type="button" className="btn btn-secondary" autoFocus onClick={closeDetails}>
                {t('common.close')}
              </button>
            </header>

            <nav className="pelican-tabs pelican-fp-detail-tabs">
              <button
                type="button"
                className={`btn pelican-tab${detailTab === 'overview' ? ' is-active' : ''}`}
                onClick={() => setDetailTab('overview')}
              >
                {t('pelican.fingerprint.detailOverview')}
              </button>
              <button
                type="button"
                className={`btn pelican-tab${detailTab === 'samples' ? ' is-active' : ''}`}
                onClick={() => setDetailTab('samples')}
              >
                {t('pelican.fingerprint.detailSamples')} ({artifact?.fingerprint?.samples.length ?? samples.length})
              </button>
              {(fp?.tokenizer || artifact?.fingerprint?.tokenizerReport != null) && (
                <button
                  type="button"
                  className={`btn pelican-tab${detailTab === 'tokenizer' ? ' is-active' : ''}`}
                  onClick={() => setDetailTab('tokenizer')}
                >
                  {t('pelican.fingerprint.detailTokenizer')}
                </button>
              )}
            </nav>

            <div className="pelican-detail-body">
              <ModalErrorMessage message={error.message} scrollKey={error.scrollKey} />
              {detailTab === 'overview' && (
                <div className="pelican-fp-detail-section">
                  <p className="pelican-muted">{speedHint}</p>
                  {artifact?.fingerprint && (
                    <div className="pelican-detail-meta">
                      <span>{t('pelican.fingerprint.transport')}: {artifact.fingerprint.transportProfile}</span>
                      <span>{t('pelican.fingerprint.bankModels', { count: artifact.fingerprint.modelCount })}</span>
                      <span>{t('pelican.fingerprint.bankBuiltAt')}: {artifact.fingerprint.bankBuiltAt}</span>
                      <span>SHA-256: {artifact.fingerprint.detectorSha256.slice(0, 12)}</span>
                    </div>
                  )}
                  <table className="pelican-fp-cand-table">
                    <thead>
                      <tr>
                        <th>#</th>
                        <th>{t('pelican.model')}</th>
                        <th>{t('pelican.fingerprint.family')}</th>
                        <th>{t('pelican.fingerprint.probability')}</th>
                        <th>{t('pelican.fingerprint.score')}</th>
                      </tr>
                    </thead>
                    <tbody>
                      {fullCandidates.slice(0, 20).map((cand, idx) => (
                        <tr key={cand.modelId}>
                          <td>{idx + 1}</td>
                          <td>{cand.name} <small className="pelican-muted">({cand.modelId})</small></td>
                          <td>{cand.family}</td>
                          <td>{cand.probability != null ? formatProbability(cand.probability) : '—'}</td>
                          <td>{cand.score.toFixed(4)}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              )}

              {detailTab === 'samples' && (
                <div className="pelican-fp-detail-section">
                  {(artifact?.fingerprint?.samples ?? []).map((sample) => {
                    const sampleSpeed = speedMetric(sample.tokensPerSecond, sample.speedEstimated, speedHint, true);
                    const sampleUsage = readTokenUsage(sample.usage);
                    return (
                      <details className="pelican-score" key={sample.index} open={sample.index === 0}>
                        <summary>
                          <span>
                            {t('pelican.fingerprint.challengeIndex', { index: sample.index + 1 })} · {sample.lang}
                            {sample.imageMode ? ` · ${t('pelican.fingerprint.imageModeBadge')}` : ''}
                          </span>
                          <span>
                            {sample.acceptedCount}/{sample.expectedCount}
                            {sample.ttftMs != null ? ` · TTFT ${formatTtft(sample.ttftMs)}` : ''}
                            {sampleSpeed && <>{' · '}{sampleSpeed}</>}
                          </span>
                        </summary>
                        {sample.error && <p className="pelican-cell-error">{pelicanError(sample.error, t)}</p>}
                        {sampleUsage && (sampleUsage.total != null || sampleUsage.reasoning != null) && (
                          <div className="pelican-fp-metrics">
                            {sampleUsage.total != null && (
                              <span>{t('pelican.usageTokens', { tokens: formatNumber(sampleUsage.total) })}</span>
                            )}
                            {sampleUsage.reasoning != null && (
                              <span>{t('pelican.fingerprint.reasoningTokens', { tokens: formatNumber(sampleUsage.reasoning) })}</span>
                            )}
                          </div>
                        )}
                        {sample.responseModel && (
                          <p className="pelican-muted">
                            {t('pelican.fingerprint.returned')}: {sample.responseModel}
                            {sample.responseId ? ` (${sample.responseId})` : ''}
                          </p>
                        )}
                        <p className="pelican-muted">{t('pelican.prompt')}:</p>
                        <pre className="pelican-detail-output pelican-fp-sample-pre">{sample.prompt}</pre>
                        <p className="pelican-muted">{t('pelican.rawReply')}:</p>
                        <pre className="pelican-detail-output pelican-fp-sample-pre">{sample.rawReply || t('pelican.noHtml')}</pre>
                      </details>
                    );
                  })}
                  {!artifact?.fingerprint?.samples?.length && (
                    <p className="pelican-muted">{t('pelican.noHtml')}</p>
                  )}
                </div>
              )}

              {detailTab === 'tokenizer' && (
                <div className="pelican-fp-detail-section">
                  {fp?.tokenizer && (
                    <>
                      <div className="pelican-detail-meta">
                        <span>{t('pelican.fingerprint.tokenizerLabel')}: {fp.tokenizer.topLabel ?? '—'}</span>
                        <span>
                          {t('pelican.fingerprint.tokenizerProbing', {
                            done: fp.tokenizer.completedProbes,
                            total: fp.tokenizer.totalProbes,
                          })}
                        </span>
                        {fp.tokenizer.baselineStartTokens != null && (
                          <span>
                            {t('pelican.fingerprint.baselineRange', {
                              start: fp.tokenizer.baselineStartTokens,
                              end: fp.tokenizer.baselineEndTokens ?? '—',
                            })}
                          </span>
                        )}
                      </div>
                      {fp.tokenizer.baselineDrift && (
                        <div className="pelican-fp-drift-note">
                          <AlertTriangle size={14} />
                          <span>
                            {t('pelican.fingerprint.baselineDriftHint', {
                              start: fp.tokenizer.baselineStartTokens ?? '?',
                              end: fp.tokenizer.baselineEndTokens ?? '?',
                            })}
                          </span>
                        </div>
                      )}
                      {fp.tokenizer.candidates.length > 0 && (
                        <table className="pelican-fp-cand-table">
                          <thead>
                            <tr>
                              <th>#</th>
                              <th>{t('pelican.fingerprint.tokenizerClass')}</th>
                              <th>{t('pelican.fingerprint.probability')}</th>
                            </tr>
                          </thead>
                          <tbody>
                            {fp.tokenizer.candidates.slice(0, 12).map((cand, idx) => (
                              <tr key={cand.classId}>
                                <td>{idx + 1}</td>
                                <td>{cand.label}</td>
                                <td>{formatProbability(cand.probability)}</td>
                              </tr>
                            ))}
                          </tbody>
                        </table>
                      )}
                    </>
                  )}
                  {artifact?.fingerprint?.tokenizerReport != null && (
                    <details className="pelican-notices">
                      <summary>{t('pelican.fingerprint.rawTokenizerReport')}</summary>
                      <pre>{JSON.stringify(artifact.fingerprint.tokenizerReport, null, 2)}</pre>
                    </details>
                  )}
                </div>
              )}
            </div>
          </section>
        </div>,
        window.document.body,
      )}
    </div>
  );
}
