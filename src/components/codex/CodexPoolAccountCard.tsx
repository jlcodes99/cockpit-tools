import { useId, useState, type ReactNode } from 'react';
import { ArrowUpRight, ChartNoAxesColumn, ChevronDown, RefreshCw, SlidersHorizontal, Trash2 } from 'lucide-react';
import type { CodexApiServiceViewProps } from '../../pages/CodexApiServiceView';
import { buildCodexAccountPresentation } from '../../presentation/platformAccountPresentation';
import { isCodexChatgptPlanAccount, type CodexAccount } from '../../types/codex';
import type { CodexLocalAccessUsageStats } from '../../types/codexLocalAccess';
import { getCodexPoolAccountRevokedKind } from '../../utils/codexPoolRevokedStatus';
import { CodexApiServiceAccountLabel } from './CodexApiServiceFields';
import { SkydiveQuotaRow } from './CodexQuotaMiniRows';
import { getServiceAccountDetails, imageStatuses, poolStatus } from './CodexServiceAccountDetails';
import './CodexPoolAccountCard.css';

type Props = {
  page: Pick<CodexApiServiceViewProps,
    't' | 'busy' | 'maskAccountText' | 'collection' | 'healthByAccountId' | 'handleRemoveMember'
    | 'selectedStatsWindow' | 'statsRangeError' | 'formatCompactNumber' | 'formatUsdCost' | 'formatRequestResultDetail'>;
  account: CodexAccount;
  usage?: CodexLocalAccessUsageStats;
  inputText: ReactNode;
  disabledModelCount: number;
  overloadCount?: number;
  onOverload: (id: string, name: string) => void;
  onReauthorize?: (accountId: string) => void;
  children?: ReactNode;
};

export function CodexPoolAccountCard({ page, account, usage, inputText, disabledModelCount,
  overloadCount, onOverload, onReauthorize, children }: Props) {
  const { t, maskAccountText: mask, collection, formatCompactNumber, formatUsdCost } = page;
  const [section, setSection] = useState<'details' | 'settings' | null>(null);
  const id = useId();
  const presentation = buildCodexAccountPresentation(account, t);
  const info = getServiceAccountDetails(account, mask, t);
  const displayName = mask(presentation.displayName);
  const email = info.email !== displayName ? info.email : undefined;
  const tags = info.tags?.join(' · ');
  const health = page.healthByAccountId.get(account.id);
  const officialBound = !!collection?.officialAccountBindings?.[account.id];
  const revokedKind = getCodexPoolAccountRevokedKind(account, { officialBound });
  const status = poolStatus(t, !!collection?.pausedAccountIds?.includes(account.id), health, account, officialBound);
  const ready = !!page.selectedStatsWindow;
  const requests = usage?.requestCount ?? 0;
  const tokens = usage?.totalTokens ?? 0;
  const cost = formatUsdCost(usage?.estimatedCostUsd ?? 0);
  const mappings = account.api_model_mappings?.length ?? 0;
  const locked = isCodexChatgptPlanAccount(account) || officialBound;
  const showReauthorize = Boolean(
    onReauthorize &&
      !locked &&
      (revokedKind !== null || (!health?.available && health?.schedulerReason === 'unauthorized')),
  );
  const quota = info.windows.map(window => `${window.label} ${window.value}`).join(' · ');
  const quotaText = info.sourceQuota && quota ? `${info.sourceQuota} · ${quota}` : quota;
  const metrics = [
    [t('codex.localAccess.stats.requests'), formatCompactNumber(requests), requests.toLocaleString()],
    [t('common.codexUsage.token'), formatCompactNumber(tokens), tokens.toLocaleString()],
    [t('codex.apiService.logs.columns.cost'), cost, cost],
  ];
  const toggle = (name: 'details' | 'settings', label: string, Icon: typeof SlidersHorizontal) => (
    <button type="button" className="workspace-plain-btn" aria-expanded={section === name}
      aria-controls={`${id}-${name}`} onClick={() => setSection(section === name ? null : name)}>
      <Icon size={15} /><span className="workspace-truncate" title={label}>{label}</span><ChevronDown size={14} />
    </button>
  );

  return (
    <article className="codex-pool-card" data-revoked={revokedKind ? 'true' : undefined} aria-label={displayName}>
      <div className="codex-pool-card-heading">
        <CodexApiServiceAccountLabel presentation={presentation} mask={mask} />
        <span className="codex-pool-card-status" data-tone={status.tone} title={status.text}>
          <span>{status.text}</span>
        </span>
        <div className="codex-pool-card-subtitle">
          {email && <span className="workspace-truncate" title={email}>{email}</span>}
          {quotaText && <span className="workspace-truncate codex-pool-card-quota" title={quotaText}>{quotaText}</span>}
          {!email && info.subscription && <span className="workspace-truncate" title={info.subscription.titleText}>
            {info.subscription.valueText}
          </span>}
        </div>
      </div>
      <dl className="codex-pool-card-metrics">
        {metrics.map(([label, value, exact]) => (
          <div key={label}>
            <dt className="workspace-truncate" title={label}>{label}</dt>
            <dd className="workspace-truncate" title={ready ? exact : undefined}><bdi dir="ltr">{ready ? value : '—'}</bdi></dd>
          </div>
        ))}
      </dl>
      <div className="codex-pool-card-outcomes">
        {ready ? (
          <>
            <span>{t('codex.localAccess.requestLogSuccess')} <b>{formatCompactNumber(usage?.successCount ?? 0)}</b></span>
            <span data-alert={!!usage?.failureCount}>{t('workspaceUi.unsuccessful')} <b>{formatCompactNumber(usage?.failureCount ?? 0)}</b></span>
          </>
        ) : <span>{t(page.statsRangeError ? 'common.unknown' : 'common.loading')}</span>}
        {overloadCount != null && (
          <button type="button" className="workspace-plain-btn" title={t('codex.overload.countHint')}
            onClick={() => onOverload(account.id, presentation.displayName)}>
            {t('codex.overload.count', { count: overloadCount })}<ArrowUpRight size={13} />
          </button>
        )}
      </div>
      <div className="codex-pool-card-actions">
        {toggle('details', t('common.detail'), ChartNoAxesColumn)}
        {children && toggle('settings', t('nav.settings'), SlidersHorizontal)}
        {showReauthorize && (
          <button
            type="button"
            className="workspace-plain-btn codex-pool-card-reauth-btn"
            title={t(
              'codex.localAccess.accountPoolHealth.dialog.reauthorizeHint',
              '账号凭据已失效，需要重新走官方登录；仅恢复调度状态无法修复。',
            )}
            disabled={page.busy}
            onClick={() => onReauthorize?.(account.id)}
          >
            <RefreshCw size={14} />
            <span className="workspace-truncate">{t('common.reauthorize', '重新授权')}</span>
          </button>
        )}
        <button type="button" className="workspace-icon-btn" title={t('codex.localAccess.removeMember')}
          aria-label={t('codex.localAccess.removeMember')} disabled={page.busy}
          onClick={() => void page.handleRemoveMember(account.id)}>
          <Trash2 size={15} />
        </button>
      </div>
      <div className="codex-pool-card-details" id={`${id}-details`} hidden={section !== 'details'}>
        {section === 'details' && <>
          {ready && <span>{page.formatRequestResultDetail(usage)}</span>}
          {inputText}
          {info.skydiveUsage && <section aria-label="ChatGPT Skydive">
            <SkydiveQuotaRow usage={info.skydiveUsage} card={false} t={t} />
          </section>}
          <div>
            <span data-alert={!!health?.consecutiveFailures}>
              {t('codex.apiService.accountHealth.failures', { count: health?.consecutiveFailures ?? 0 })}
            </span>
            <span>{locked ? t('chatgptPlan.imagePolicyLocked') : t('codex.apiService.accountHealth.image', {
              status: t(imageStatuses[health?.imageGenerationStatus ?? 'unknown']),
            })}</span>
            {mappings > 0 && <span>{t('codex.apiService.accountModelMappings.cardCount', { count: mappings })}</span>}
            {disabledModelCount > 0 && <span>{t('codex.apiService.accountModelRules.cardCount', { count: disabledModelCount })}</span>}
          </div>
          {info.subscription && <span title={info.subscription.titleText}>
            {info.subscription.valueText} · {info.subscription.detailText}
          </span>}
          {info.proxy && <span className="workspace-truncate" title={info.proxy}>{info.proxy}</span>}
          {info.note && <span className="workspace-truncate" title={info.note}>{info.note}</span>}
          {tags && <span className="workspace-truncate" title={tags}>{tags}</span>}
        </>}
      </div>
      {children && <div className="codex-pool-card-settings" id={`${id}-settings`} hidden={section !== 'settings'}>
        {children}
      </div>}
    </article>
  );
}
