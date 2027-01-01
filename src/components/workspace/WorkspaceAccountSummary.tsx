import { useTranslation } from 'react-i18next';
import { ArrowRightLeft, Clock3, RotateCw, Tag } from 'lucide-react';
import { createContext, useContext, type ReactNode } from 'react';
import { formatResetTime } from '../../utils/account';
import { WorkspaceActionMode, WorkspaceQuickAction } from './WorkspaceQuickAction';
import type { PlatformId } from '../../types/platform';
import { platformPlanBadgeClasses } from '../../presentation/platformPlanBadge';
import { workspaceMessage } from './workspaceAccountModel';
import type { UnifiedAccountPresentation, UnifiedQuotaMetric } from '../../presentation/platformAccountPresentation';

export interface DashboardAccountContent {
  presentation: UnifiedAccountPresentation;
  onRefresh?: () => void;
  onSwitch: () => void;
  switchLabel?: string;
  isRefreshing: boolean;
  isSwitching: boolean;
  switchDisabled?: boolean;
  sublineText?: string;
  sublineTitle?: string;
  maxMetrics?: number;
  showMetrics?: boolean;
  onEditTags?: () => void;
  extraContent?: ReactNode;
}

// Provider-rendered previews get their source from the enclosing directory entry or detail row.
export const WorkspacePreviewPlatform = createContext<PlatformId | undefined>(undefined);

type IdentityProps = {
  platform?: PlatformId;
  info: UnifiedAccountPresentation;
  mask: (value: string) => string;
};

export function WorkspaceIdentity({ info, mask, platform }: IdentityProps) {
  const { t } = useTranslation();
  const preview = useContext(WorkspacePreviewPlatform);
  const name = mask(info.displayName) || t('common.unknown');
  return (
    <span className="workspace-account-name">
      <strong className="workspace-truncate" dir="auto" title={name}>{name}</strong>
      <span className="workspace-plan-surface">
        <span className={platformPlanBadgeClasses(info.planPlatform ?? platform ?? preview, info.planClass)}
          title={info.planTitle || info.planLabel}>{info.planLabel}</span>
      </span>
    </span>
  );
}

export function WorkspaceMeter({ item, reset = null, now = 0 }: {
  item: UnifiedQuotaMetric; reset?: number | null; now?: number;
}) {
  const { t } = useTranslation();
  const countdown = reset && reset > now
    ? formatResetTime(new Date(reset).toISOString(), t, now).split(' ', 2).join(' ') : '';
  const value = item.progressPercent ?? item.percentage;
  const label = item.localizedLabel ?? item.label;
  const resetHint = reset === null ? item.resetText
    : t('common.shared.quota.resetAt', { time: new Date(reset).toLocaleString() });
  const hint = [label, item.valueText, item.hintText, resetHint].filter(Boolean).join(' · ');
  return (
    <span className="workspace-meter" title={hint}>
      <span className="workspace-meter-text">
        <span className="workspace-truncate" title={label}>{label}</span>
        <strong className={`model-pct workspace-truncate ${item.quotaClass}`}>{item.valueText || '—'}</strong>
      </span>
      {countdown && <span className="workspace-countdown" aria-label={resetHint}><Clock3 size={11} aria-hidden />{countdown}</span>}
      {item.showProgress !== false && Number.isFinite(value) && (
        <span className="mini-progress-track" aria-hidden>
          <span className={`mini-progress-bar ${item.quotaClass}`} style={{ width: `${Math.min(100, Math.max(0, value))}%` }} />
        </span>
      )}
    </span>
  );
}

export function WorkspaceAccountSummary({
  presentation, mask, expanded, onRefresh, onSwitch, switchLabel, isRefreshing, isSwitching, switchDisabled,
  sublineText, sublineTitle, maxMetrics = 3, showMetrics = true, onEditTags, extraContent,
}: DashboardAccountContent & Pick<IdentityProps, 'mask'> & { expanded: boolean }) {
  const { t } = useTranslation();
  const mode = useContext(WorkspaceActionMode);
  if (mode === 'refresh') {
    return <WorkspaceQuickAction mode={mode} onActivate={onRefresh} disabled={isSwitching} busy={isRefreshing} />;
  }
  if (mode === 'switch') {
    return <WorkspaceQuickAction mode={mode} label={switchLabel} onActivate={onSwitch} disabled={switchDisabled} busy={isSwitching} />;
  }
  const detail = workspaceMessage(sublineText || presentation.sublineText || '', mask);
  const metrics = expanded ? presentation.quotaItems : presentation.quotaItems.slice(0, maxMetrics);
  return (
    <div className="workspace-account-summary">
      <WorkspaceIdentity info={presentation} mask={mask} />
      {detail && <span className="workspace-account-note" title={sublineTitle ? workspaceMessage(sublineTitle, mask) : detail}>{detail}</span>}
      <div className="workspace-account-actions">
        <button type="button" className="btn btn-primary" title={switchLabel ?? t('dashboard.switch')} onClick={onSwitch}
          aria-busy={isSwitching} disabled={isSwitching || switchDisabled}>
          {isSwitching ? <RotateCw size={15} className="loading-spinner" /> : <ArrowRightLeft size={15} />}
          <span className="workspace-truncate">{switchLabel ?? t('dashboard.switch')}</span>
        </button>
        {onRefresh && (
          <button type="button" className="btn btn-secondary" onClick={onRefresh} title={t('common.refresh')}
            aria-busy={isRefreshing} disabled={isRefreshing || isSwitching}>
            <RotateCw size={15} className={isRefreshing ? 'loading-spinner' : ''} />
            <span className="workspace-truncate">{t('common.refresh')}</span>
          </button>
        )}
        {onEditTags && (
          <button type="button" className="workspace-icon-btn" onClick={onEditTags}
            title={t('accounts.editTags')} aria-label={t('accounts.editTags')}><Tag size={16} /></button>
        )}
      </div>
      {showMetrics && (
        <div className="workspace-account-quotas">
          {metrics.length === 0 && <span className="workspace-account-note">{t('dashboard.noData')}</span>}
          {metrics.map(item => (
            <div className="workspace-full-metric" key={item.key}>
              <WorkspaceMeter item={item} />
              {item.resetText && <span className="workspace-account-note" title={item.resetText}>{item.resetText}</span>}
            </div>
          ))}
        </div>
      )}
      {extraContent}
    </div>
  );
}
