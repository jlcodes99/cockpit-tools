import { ExternalLink } from 'lucide-react';
import { openUrl } from '@tauri-apps/plugin-opener';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import {
  formatGeminiCredits,
  formatGeminiResetTime,
  GEMINI_USAGE_URL,
  getGeminiTierPresentation,
  type GeminiAccountPresentation,
} from '../../presentation/geminiAccountPresentation';

export function GeminiTierBadge({ tier, workspace = false }: {
  tier: GeminiAccountPresentation['tier'];
  workspace?: boolean;
}) {
  const { t } = useTranslation();
  const { label, className } = getGeminiTierPresentation(tier, t);
  return (
    <>
      <span className={`tier-badge ${className}`} title={label}>{label}</span>
      {workspace && <span className="tier-badge raw-value gemini-desktop-tier" title="Workspace">Workspace</span>}
    </>
  );
}

function mapUsedToneToBarClass(tone: string): 'high' | 'medium' | 'low' | 'neutral' {
  switch (tone) {
    case 'low':
      return 'high';
    case 'medium':
      return 'medium';
    case 'high':
      return 'low';
    default:
      return 'neutral';
  }
}

export function GeminiQuotaSection({ presentation, compact = false, detailed = false, onAuthorize, onOpenError }: {
  presentation: GeminiAccountPresentation;
  compact?: boolean;
  detailed?: boolean;
  onAuthorize?: () => void;
  onOpenError?: (message: string | null) => void;
}) {
  const { t, i18n } = useTranslation();
  const [openError, setOpenError] = useState(false);
  const locale = i18n.resolvedLanguage ?? i18n.language;
  const { windows, credits, stale, status, usage } = presentation;
  const missing = '—';
  const creditLabel = t('geminiDesktop.aiCredits');
  const creditValue = t('geminiDesktop.remainingCredits', { credits: credits ?? missing });

  const openUsage = async () => {
    setOpenError(false);
    onOpenError?.(null);
    try {
      await openUrl(GEMINI_USAGE_URL);
    } catch {
      if (onOpenError) onOpenError(t('geminiDesktop.usageOpenFailed'));
      else setOpenError(true);
    }
  };

  return (
    <div className="gemini-desktop-quota-wrap">
      <div className={`ag-quota-grid${compact ? ' ag-quota-grid--list' : ''}`}>
        {windows.map(({ kind, percent, reset, tone, source }) => {
          const label = t(`geminiDesktop.${kind}`);
          const barClass = mapUsedToneToBarClass(tone);
          const pctText = percent === null ? missing : t('geminiDesktop.usedPercent', { percent });
          const resetText = t('geminiDesktop.resetTime', { time: reset ?? missing });
          const cellAlertClass = tone === 'high' ? ' low' : '';

          return (
            <div className={`ag-quota-cell${cellAlertClass}`} key={kind}>
              <span className="ag-quota-cell-label" title={label}>{label}</span>
              <div className="ag-quota-cell-meter">
                {percent != null && (
                  <div
                    className="ag-quota-bar-track"
                    role="progressbar"
                    aria-label={label}
                    aria-valuenow={percent}
                    aria-valuemin={0}
                    aria-valuemax={100}
                  >
                    <div className={`ag-quota-bar-fill ${barClass}`} style={{ width: `${percent}%` }} />
                  </div>
                )}
                <span className={`ag-quota-cell-pct ${barClass}`} title={pctText}>{pctText}</span>
              </div>
              <div className="ag-quota-cell-footer">
                <span className="ag-quota-cell-reset" title={resetText}>{resetText}</span>
              </div>
              {detailed && source?.remaining != null && (
                <div className="ag-quota-cell-reset">
                  {t('geminiDesktop.remainingUnits', {
                    remaining: formatGeminiCredits(source.remaining, locale),
                    cap: formatGeminiCredits(source.cap, locale) ?? missing,
                  })}
                </div>
              )}
              {detailed && source?.tooltip && (
                <div className="ag-quota-cell-reset" title={source.tooltip}>{source.tooltip}</div>
              )}
            </div>
          );
        })}

        <div className="ag-quota-cell ag-quota-cell--full gemini-desktop-credits-cell">
          <div className="ag-quota-cell-meter">
            <span className="ag-quota-cell-label" title={creditLabel}>{creditLabel}</span>
            <span className={`ag-quota-cell-pct ${credits === null ? 'neutral' : 'high'}`} title={creditValue}>
              {creditValue}
            </span>
          </div>
          {detailed && usage?.overage_credits?.expires_at != null && (
            <div className="ag-quota-cell-reset">
              {t('geminiDesktop.creditsExpire', {
                time: formatGeminiResetTime(usage.overage_credits.expires_at, locale, true) ?? missing,
              })}
            </div>
          )}
          {detailed && typeof usage?.overage_credits?.use_overage_ai_credits === 'boolean' && (
            <div className="ag-quota-cell-reset">
              {t('geminiDesktop.overageEnabled', {
                status: t(usage.overage_credits.use_overage_ai_credits ? 'common.enabled' : 'common.disabled'),
              })}
            </div>
          )}
          {detailed && usage?.overage_credits?.description && (
            <div className="ag-quota-cell-reset">{usage.overage_credits.description}</div>
          )}
        </div>
      </div>

      {stale && (
        <div className="gemini-desktop-quota-footnote">{t('geminiDesktop.staleUsage')}</div>
      )}

      {detailed && (
        <div className="gemini-desktop-detail-quota-actions">
          {(status === 'pending' || status === 'reauth') && onAuthorize && (
            <button className="btn btn-primary" type="button" onClick={onAuthorize}>
              {t(status === 'pending' ? 'geminiDesktop.authorize' : 'common.reauthorize')}
            </button>
          )}
          <button className="btn btn-secondary" type="button" onClick={() => void openUsage()}>
            <ExternalLink size={14} aria-hidden="true" />
            <span>{t('geminiDesktop.usagePage')}</span>
          </button>
          {openError && (
            <span role="alert" className="gemini-desktop-error-text">{t('geminiDesktop.usageOpenFailed')}</span>
          )}
        </div>
      )}
    </div>
  );
}
