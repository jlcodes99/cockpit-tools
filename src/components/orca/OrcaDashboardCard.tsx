import { useCallback, useEffect, useState, type ReactNode } from 'react';
import { listen } from '@tauri-apps/api/event';
import { CheckCircle2, Layers, RotateCw } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import * as service from '../../services/orcaService';
import { useAccountStore } from '../../stores/useAccountStore';
import { useClaudeAccountStore } from '../../stores/useClaudeAccountStore';
import { useCodexAccountStore } from '../../stores/useCodexAccountStore';
import type { Page } from '../../types/navigation';
import type { OrcaProviderBindingView, OrcaWorkspaceView } from '../../types/orca';
import { formatCodexProviderQuota } from '../../utils/codexProviderPoolQuota';
import { getPlatformLabel, renderPlatformIcon } from '../../utils/platformMeta';
import { OrcaIcon } from '../icons/OrcaIcon';
import {
  formatT3codeQuotaWindow,
  getQuotaTone,
  normalizeWindowResetText,
  pickSummaryWindows,
  T3codeAccountPlanBadge,
} from '../t3code/t3codePresentation';
import { getOrcaPlatformSpec } from './orcaPlatformRegistry';

interface OrcaDashboardCardProps {
  maskAccountText: (value?: string | null) => string;
  hideCardButton: ReactNode;
  onNavigate: (page: Page) => void;
}

export function OrcaDashboardCard({
  maskAccountText,
  hideCardButton,
  onNavigate,
}: OrcaDashboardCardProps) {
  const { t } = useTranslation();
  const [workspace, setWorkspace] = useState<OrcaWorkspaceView | null>(null);
  const [refreshing, setRefreshing] = useState(false);

  const antigravityAccounts = useAccountStore((state) => state.accounts);
  const codexAccounts = useCodexAccountStore((state) => state.accounts);
  const claudeAccounts = useClaudeAccountStore((state) => state.accounts);

  const loadWorkspace = useCallback(async () => {
    try {
      const next = await service.getOrcaWorkspace();
      setWorkspace(next);
    } catch {
      // Non-blocking background read for dashboard summary
    }
  }, []);

  useEffect(() => {
    const ag = useAccountStore.getState();
    if (ag.accounts.length === 0) void ag.fetchAccounts().catch(() => {});
    const codex = useCodexAccountStore.getState();
    if (codex.accounts.length === 0) void codex.fetchAccounts().catch(() => {});
    const claude = useClaudeAccountStore.getState();
    if (claude.accounts.length === 0) void claude.fetchAccounts().catch(() => {});

    void loadWorkspace();
    let active = true;
    const stop = listen<string>('orca-provider-binding-changed', () => {
      if (active) void loadWorkspace();
    }).catch(() => undefined);
    return () => {
      active = false;
      void stop.then((unlisten) => unlisten?.());
    };
  }, [loadWorkspace]);

  const handleRefreshCard = async () => {
    if (refreshing) return;
    setRefreshing(true);
    try {
      const fresh = await service.getOrcaWorkspace();
      setWorkspace(fresh);
      const targets = fresh.bindings.filter((item) => item.isActiveDefault);
      for (const item of targets) {
        try {
          const updated = await service.refreshOrcaBindingQuota(item.bindingId);
          setWorkspace(updated);
        } catch {
          // Continue refreshing remaining active bindings
        }
      }
    } finally {
      setRefreshing(false);
    }
  };

  const gatewayName = t('common.apiBudget.gatewayName');
  const activeBindings = (workspace?.bindings ?? []).filter((item) => item.isActiveDefault);
  const primarySlot = activeBindings[0] ?? null;
  const secondarySlot = activeBindings[1] ?? null;

  const renderSlotContent = (binding: OrcaProviderBindingView | null, emptyText: string) => {
    if (!binding) {
      return <div className="empty-slot">{emptyText}</div>;
    }
    const spec = getOrcaPlatformSpec(binding.driver);
    const authExpired = workspace?.extraAccounts[binding.driver]?.some(
      (account) => account.id === binding.boundAccountId && account.authExpired,
    );
    const displayEmail = binding.boundIsApiService
      ? gatewayName
      : maskAccountText(binding.boundAccountEmail || binding.displayName);
    const windows = pickSummaryWindows(
      binding.driver,
      binding.windows,
      2,
      binding.quotaSummaryGroups,
    );
    const providerQuota = binding.providerQuota
      ? formatCodexProviderQuota(binding.providerQuota, t)
      : '';

    const agAccount =
      binding.driver === 'antigravity'
        ? antigravityAccounts.find((item) => item.id === binding.boundAccountId)
        : undefined;
    const codexAccount =
      binding.driver === 'codex'
        ? codexAccounts.find((item) => item.id === binding.boundAccountId)
        : undefined;
    const claudeAccount =
      binding.driver === 'claudeAgent'
        ? claudeAccounts.find((item) => item.id === binding.boundAccountId)
        : undefined;

    return (
      <div className="account-mini-card">
        <div className="account-mini-header">
          <div className="account-info-row">
            <span style={{ display: 'inline-flex', flexShrink: 0 }} title={spec.label}>
              {renderPlatformIcon(spec.platformId, 15)}
            </span>
            <span className="account-email" title={`${spec.label} · ${displayEmail}`}>
              {displayEmail}
            </span>
            <T3codeAccountPlanBadge
              driver={binding.driver}
              accountId={binding.boundAccountId}
              plan={binding.boundAccountPlan}
              apiService={binding.boundIsApiService}
              antigravity={agAccount}
              codex={codexAccount}
              claude={claudeAccount}
            />
          </div>
        </div>

        <div className="account-mini-quotas">
          {authExpired && (
            <div className="mini-quota-row-stacked">
              <span className="quota-value critical" title={t('common.shared.quota.authExpiredHint')}>
                {t('common.shared.quota.authExpired')}
              </span>
              {windows.length > 0 && <span className="mini-reset-time">{t('common.shared.quota.cachedData')}</span>}
            </div>
          )}
          {windows.length > 0 ? (
            windows.map((win) => {
              const { label, value, percent } = formatT3codeQuotaWindow(binding.driver, win, t);
              const tone = percent == null ? '' : getQuotaTone(percent);
              const quotaClass = tone === 'critical' ? 'low' : tone;
              const resetText = normalizeWindowResetText(win.resetTime, t);
              return (
                <div key={win.id} className="mini-quota-row-stacked">
                  <div className="mini-quota-header">
                    <span className="model-name" title={label}>
                      {label}
                    </span>
                    <span className={`model-pct ${quotaClass}`}>{value}</span>
                  </div>
                  {percent != null && (
                    <div className="mini-progress-track">
                      <div
                        className={`mini-progress-bar ${quotaClass}`}
                        style={{ width: `${Math.min(100, percent)}%` }}
                      />
                    </div>
                  )}
                  {resetText && <div className="mini-reset-time">{resetText}</div>}
                </div>
              );
            })
          ) : providerQuota ? (
            <div className="mini-quota-row-stacked">
              <div className="mini-quota-header">
                <span className="model-name">{spec.label}</span>
                <span className="model-pct high">{providerQuota}</span>
              </div>
            </div>
          ) : (
            <div className="empty-slot-text">{t('t3code.quotaQuery.empty')}</div>
          )}
        </div>
      </div>
    );
  };

  return (
    <div className="main-card windsurf-card orca-dashboard-card">
      <div className="main-card-header">
        <div className="header-title">
          <OrcaIcon size={18} />
          <h3>{getPlatformLabel('orca', t)}</h3>
        </div>
        <div className="header-action-group">
          <button
            className="header-action-btn"
            onClick={() => void handleRefreshCard()}
            disabled={refreshing}
            title={t('common.refresh')}
          >
            <RotateCw size={14} className={refreshing ? 'loading-spinner' : ''} />
            <span>{t('common.refresh')}</span>
          </button>
          {hideCardButton}
        </div>
      </div>

      <div className="split-content">
        <div className="split-half current-half">
          <span className="half-label">
            <CheckCircle2 size={12} /> {t('orca.dashboard.primaryAgent')}
          </span>
          {renderSlotContent(primarySlot, t('orca.dashboard.noActiveProviders'))}
        </div>

        <div className="split-divider" />

        <div className="split-half recommend-half">
          <span className="half-label">
            <Layers size={12} />
            {t('orca.dashboard.secondaryAgent')}
            {activeBindings.length > 2 ? ` (+${activeBindings.length - 2})` : ''}
          </span>
          {renderSlotContent(secondarySlot, t('orca.dashboard.noMoreProviders'))}
        </div>
      </div>

      <button className="card-footer-action" onClick={() => onNavigate('orca')}>
        {t('orca.dashboard.manageProviders')}
      </button>
    </div>
  );
}
