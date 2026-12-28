import { CardCommands } from '../workspace/features/CardCommands';
import { AccountCard } from '../platform/AccountAppearance';
import { useEffect, useMemo, type ReactNode } from 'react';
import { Clock, Pin, Play, Trash2 } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import type { CodexAccount } from '../../types/codex';
import { useAccountStore } from '../../stores/useAccountStore';
import { useWorkbuddyAccountStore } from '../../stores/useWorkbuddyAccountStore';
import { getWorkbuddyAccountDisplayName, getAccountQuotaUpdatedAtMs, type WorkbuddyAccount } from '../../types/workbuddy';
import type { Account } from '../../types/account';
import { getCodebuddySuitePlanBadge, getCodebuddySuiteSnapshotPlanBadge } from '../../presentation/codebuddyPlanBadge';
import { getAntigravityTierBadge } from '../../utils/account';
import { getAntigravityQuotaDisplayItems, formatAntigravityAvailableCredits, antigravityAuthAction } from '../../presentation/platformAccountPresentation';
import { getWorkbuddyCredits } from '../../utils/workbuddyCredits';
import { getPlatformLabel, renderPlatformIcon } from '../../utils/platformMeta';
import { WorkbuddyCreditsSummary } from '../codebuddy-suite/WorkbuddyCredits';
import { AntigravityQuotaSection } from '../AntigravityQuotaSection';
import { acpSource, type AcpSource } from '../../services/acpCodexService';
import './AcpCodexLaunch.css';

// Load once per list, not once for every card.
export function usePlatformAccountData(accounts: readonly CodexAccount[]) {
  const workbuddy = accounts.some(a => acpSource(a)?.platform === 'workbuddy');
  const antigravity = accounts.some(a => acpSource(a)?.platform === 'antigravity');
  useEffect(() => {
    if (workbuddy) void useWorkbuddyAccountStore.getState().fetchAccounts();
    if (antigravity) void useAccountStore.getState().fetchAccounts({ background: true });
  }, [workbuddy, antigravity]);
}

function platformPlan(source: AcpSource, wb?: WorkbuddyAccount, ag?: Account, savedPlan?: string | null) {
  if (source.platform === 'workbuddy') {
    const badge = wb ? getCodebuddySuitePlanBadge('workbuddy', wb) : getCodebuddySuiteSnapshotPlanBadge('workbuddy', savedPlan);
    return { label: badge.label, title: badge.label, className: 'account-picker-plan ' + badge.className };
  }
  const tier = getAntigravityTierBadge(ag?.quota ?? { subscription_tier: savedPlan || undefined });
  return { label: tier.label, title: tier.rawTier ?? tier.label, className: 'codex-platform-antigravity ' + tier.className };
}

// The instance picker and its search index use the same live plan as the platform card.
export function useCodexInstanceAccountPlans(accounts: CodexAccount[]) {
  usePlatformAccountData(accounts);
  const workbuddy = useWorkbuddyAccountStore(s => s.accounts);
  const antigravity = useAccountStore(s => s.accounts);
  return useMemo(() => {
    if (!accounts.some(account => acpSource(account))) return accounts;
    const wb = new Map(workbuddy.map(account => [account.id, account]));
    const ag = new Map(antigravity.map(account => [account.id, account]));
    return accounts.map(account => {
      const source = acpSource(account);
      if (!source) return account;
      const { label, className } = platformPlan(source, wb.get(source.sourceId), ag.get(source.sourceId), account.plan_type);
      return { ...account, service_source_plan_badge: { label, className } };
    });
  }, [accounts, workbuddy, antigravity]);
}

export function usePlatformSummary(source?: AcpSource, savedPlan?: string | null) {
  const { t, i18n } = useTranslation();
  const wb = useWorkbuddyAccountStore(s => source?.platform === 'workbuddy' ? s.accounts.find(a => a.id === source.sourceId) : undefined);
  const ag = useAccountStore(s => source?.platform === 'antigravity' ? s.accounts.find(a => a.id === source.sourceId) : undefined);
  if (!source) return;
  const plan = platformPlan(source, wb, ag, savedPlan);
  const badge = <span className={'tier-badge ' + plan.className} title={plan.title}>{plan.label}</span>;
  const credits = wb && getWorkbuddyCredits(wb);
  const agCredits = ag && formatAntigravityAvailableCredits(ag);
  const agCreditsText = agCredits ? `${t('common.shared.credits.availableAiCredits')} · ${agCredits}` : '';
  const time = wb ? getAccountQuotaUpdatedAtMs(wb) : ag?.quota?.last_updated;
  const updated = time && time > 0 ? new Date(time < 1e12 ? time * 1000 : time).toLocaleString(i18n.language) : '';
  const quota = <div className="codex-platform-quota">
    {wb && credits && (credits.left != null || credits.groups.length > 0
      ? <WorkbuddyCreditsSummary account={wb} credits={credits} />
      : <div className="quota-empty">{t('overview.noQuotaData')}</div>)}
    {ag && <>
      {ag.quota?.is_forbidden ? <div className="quota-forbidden">{t('accounts.status.forbidden_msg')}</div>
        : <AntigravityQuotaSection
            items={getAntigravityQuotaDisplayItems(ag, [])}
            isNeedsReauth={antigravityAuthAction(ag) === 'verify'}
            quotaUnsupported={Boolean(ag.quota?.quota_unsupported || ag.agy_quota_check?.error?.reason === 'ANTIGRAVITY_QUOTA_UNSUPPORTED')}
            t={t}
          />}
      {agCreditsText && <div className="quota-credits-field">
        <span className="quota-credits-label" title={agCreditsText}>{agCreditsText}</span>
      </div>}
    </>}
    {!wb && !ag && <div className="quota-empty">{t('overview.noQuotaData')}</div>}
  </div>;
  const refresh = () => source.platform === 'workbuddy'
    ? useWorkbuddyAccountStore.getState().refreshToken(source.sourceId)
    : useAccountStore.getState().refreshQuota(source.sourceId);
  return {
    label: wb ? getWorkbuddyAccountDisplayName(wb) : ag?.email,
    icon: renderPlatformIcon(source.platform, 18), name: getPlatformLabel(source.platform, t),
    badge, quota, updated, refresh,
  };
}

type Props = {
  account: CodexAccount; view: 'grid' | 'table' | 'compact'; current: boolean; selected: boolean;
  mask: (v: string) => string; onToggle: () => void; onLaunch: () => void; onDelete: () => void;
  onTogglePin?: () => void; drag?: React.HTMLAttributes<HTMLDivElement>;
};

export function CodexSourceComparison({ account, mask, current }: Pick<Props, 'account' | 'mask'> & { current: ReactNode }) {
  const data = usePlatformSummary(acpSource(account), account.plan_type);
  if (!data) return null;
  const label = mask(data.label || account.account_name || account.email);
  return <>
    <div className="workspace-pair-name">
      <span className="workspace-account-name">
        {data.icon}<strong className="workspace-truncate" dir="auto" title={label}>{label}</strong>
        <span className="workspace-plan-surface">{data.badge}</span>
      </span>
      {current}
    </div>
    {data.quota}
  </>;
}

export function CodexPlatformAccount({ account, view, current, selected, mask, onToggle, onLaunch, onDelete, onTogglePin, drag }: Props) {
  const { t } = useTranslation();
  const data = usePlatformSummary(acpSource(account), account.plan_type);
  if (!data) return null;
  const label = mask(data.label || account.account_name || account.email);
  const state = [current && 'current', selected && 'selected'].filter(Boolean).join(' ');
  const checkbox = <input type="checkbox" checked={selected} onChange={onToggle} aria-label={label} />;
  const styles = {
    grid: { name: 'account-email', actions: 'card-actions', button: 'card-action-btn' },
    table: { name: 'account-email-text', actions: 'action-buttons', button: 'action-btn' },
    compact: { name: 'codex-compact-email', actions: 'codex-compact-actions', button: 'codex-compact-switch-btn' },
  }[view];
  const name = <><span className="codex-platform-icon" title={data.name} role="img" aria-label={data.name}>{data.icon}</span>
    <span className={styles.name + ' codex-platform-name'} title={label}>{label}</span></>;
  const actions = <CardCommands platform={`codex.${acpSource(account)?.platform}.${view}`} card={view === "grid"} label={t("instances.actions.start")} className={styles.actions}>
    {onTogglePin && (
      <button
        data-quick="pin"
        type="button"
        className={styles.button + (account.pinned ? ' active' : '')}
        title={account.pinned ? t('floatingCard.actions.unpin', '取消置顶') : t('floatingCard.actions.pin', '置顶')}
        aria-label={account.pinned ? t('floatingCard.actions.unpin', '取消置顶') : t('floatingCard.actions.pin', '置顶')}
        aria-pressed={Boolean(account.pinned)}
        onClick={onTogglePin}
      >
        <Pin size={14} fill={account.pinned ? 'currentColor' : 'none'} />
      </button>
    )}
    <button type="button" className={styles.button + (current ? '' : ' success')} title={t('instances.actions.start')} aria-label={t('instances.actions.start')} data-guide-use={account.id} onClick={onLaunch}><Play size={14} /></button>
    <button data-quick="delete" data-quick-menu type="button" className={styles.button + ' danger'} title={t('codex.acpLaunch.removeTitle')} aria-label={t('codex.acpLaunch.removeTitle')} onClick={onDelete}><Trash2 size={14} /></button>
  </CardCommands>;
  if (view === 'table') return <tr className={state}>
    <td>{checkbox}</td><td><div className="account-cell"><div className="account-main-line codex-platform-identity">{name}</div></div></td>
    <td>{data.badge}</td><td>{data.name}</td><td>{data.quota}</td>
    <td className="sticky-action-cell table-action-cell">{actions}</td>
  </tr>;
  if (view === 'compact') return <div className={`codex-compact-row ${state}`}>
    <div className="codex-compact-header"><div className="codex-compact-select">{checkbox}</div>{name}{data.badge}</div>
    {data.quota}{actions}
  </div>;
  return <AccountCard className={`codex-account-card codex-platform-card ${state}`} {...drag}>
    <div className="card-top"><div className="card-select">{checkbox}</div>{name}{data.badge}</div>
    <div className="codex-platform-meta">{data.name}</div>
    {account.tags?.length ? <div className="card-tags">{account.tags.map(tag => <span key={tag} className="tag-pill" title={mask(tag)}>{mask(tag)}</span>)}</div> : null}
    {data.quota}
    <div className="card-footer">
      {data.updated && <span className="card-date codex-platform-time" title={data.updated}><Clock size={12} /><span>{data.updated}</span></span>}
      {actions}
    </div>
  </AccountCard>;
}
