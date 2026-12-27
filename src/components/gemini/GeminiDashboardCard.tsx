import { useContext, useEffect, useMemo, useState, type ReactNode } from 'react';
import { CheckCircle2, Play, RotateCw, Sparkles, UsersRound } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import {
  buildGeminiAccountPresentation,
  getGeminiAccountIdentity,
  getGeminiSwitchSessionNotice,
  getGeminiUsedPercent,
} from '../../presentation/geminiAccountPresentation';
import {
  openGeminiDesktopAccountPicker,
  refreshAllGeminiDesktopAccounts,
  refreshGeminiDesktopAccount,
} from '../../services/geminiDesktopService';
import { useGeminiAccountStore } from '../../stores/useGeminiAccountStore';
import type { GeminiDesktopAccount, GeminiUsageSnapshot } from '../../types/geminiDesktop';
import type { Page } from '../../types/navigation';
import { isPrivacyModeEnabledByDefault, maskSensitiveValue } from '../../utils/privacy';
import { WorkspaceActionMode, WorkspaceQuickAction } from '../workspace/WorkspaceQuickAction';
import { GeminiIcon } from '../icons/GeminiIcon';
import { GeminiQuotaSection, GeminiTierBadge } from './GeminiQuotaSection';
import '../../pages/GeminiDesktopPage.css';

interface GeminiDashboardCardProps {
  onNavigate: (page: Page) => void;
  maskAccountText?: (value: string) => string;
  hideCardButton?: ReactNode;
}

function scoreGeminiRecommendation(
  account: GeminiDesktopAccount,
  fallback?: GeminiUsageSnapshot,
): [number, number] {
  const snapshot = account.usage?.status === 'ok' ? account.usage : fallback;
  const fiveHour = getGeminiUsedPercent(snapshot?.five_hour?.pct_used);
  const weekly = getGeminiUsedPercent(snapshot?.weekly?.pct_used);
  return [fiveHour ?? 101, weekly ?? 101];
}

export function recommendedGeminiAccount(
  accounts: readonly GeminiDesktopAccount[],
  currentAccountId: string | null,
  lastSuccessfulUsage: Record<string, GeminiUsageSnapshot>,
) {
  const candidates = accounts.filter((account) => (
    account.id !== currentAccountId
    && !account.pending_oauth
    && !account.needs_reauth
    && (account.has_local_snapshot || account.has_refresh_token)
  ));
  if (candidates.length === 0) return null;
  return [...candidates].sort((left, right) => {
    const [l5, lw] = scoreGeminiRecommendation(left, lastSuccessfulUsage[left.id]);
    const [r5, rw] = scoreGeminiRecommendation(right, lastSuccessfulUsage[right.id]);
    return l5 !== r5 ? l5 - r5 : lw - rw;
  })[0] ?? null;
}

export function GeminiDashboardAccountContent({ account, maskAccountText }: {
  account: GeminiDesktopAccount;
  maskAccountText?: (value: string) => string;
}) {
  const { t, i18n } = useTranslation();
  const usage = useGeminiAccountStore((state) => state.lastSuccessfulUsage[account.id]);
  const clientInfo = useGeminiAccountStore((state) => state.clientInfo);
  const usesAccountPicker = clientInfo?.account_picker === true;
  const isWindowsClientAuth = clientInfo?.auth_flow === 'windows_client';
  const fetchClientInfo = useGeminiAccountStore((state) => state.fetchClientInfo);
  const switchAccount = useGeminiAccountStore((state) => state.switchAccount);
  const accountsChanged = useGeminiAccountStore((state) => state.accountsChanged);
  const [switching, setSwitching] = useState(false);
  const [refreshing, setRefreshing] = useState(false);

  useEffect(() => {
    if (!clientInfo) void fetchClientInfo();
  }, [clientInfo, fetchClientInfo]);

  const presentation = buildGeminiAccountPresentation(account, i18n.resolvedLanguage ?? i18n.language, usage);
  const identity = getGeminiAccountIdentity(account);
  const name = identity
    ? maskAccountText?.(identity) ?? maskSensitiveValue(identity, isPrivacyModeEnabledByDefault())
    : t('common.unknown');
  const canSwitchSnapshot = isWindowsClientAuth
    ? account.has_local_snapshot
    : (account.has_local_snapshot || account.has_refresh_token);
  const switchDisabled = switching
    || refreshing
    || (usesAccountPicker ? clientInfo?.status !== 'available'
      : clientInfo?.native_account_management !== true
        || presentation.status === 'pending'
        || !canSwitchSnapshot);
  const [switchNotice, setSwitchNotice] = useState<{ kind: 'error' | 'info'; text: string }>();
  const switchLabel = t(usesAccountPicker ? 'geminiDesktop.openAccountPicker'
    : clientInfo?.native_account_management === false ? 'geminiDesktop.nativeAccountManagementUnavailable' : 'dashboard.switch');

  const handleSwitch = async () => {
    if (switchDisabled) return;
    setSwitching(true);
    setSwitchNotice(undefined);
    try {
      if (usesAccountPicker) await openGeminiDesktopAccountPicker();
      else {
        const notice = getGeminiSwitchSessionNotice(await switchAccount(account.id));
        if (notice) setSwitchNotice({ kind: notice.kind, text: t(notice.key) });
      }
    } catch {
      setSwitchNotice({ kind: 'error', text: t(usesAccountPicker ? 'geminiDesktop.launchFailed' : 'geminiDesktop.switchFailed') });
    } finally {
      setSwitching(false);
    }
  };

  const handleRefresh = async () => {
    if (refreshing || switching || !account.has_refresh_token) return;
    setRefreshing(true);
    try {
      await refreshGeminiDesktopAccount(account.id);
      await accountsChanged('refresh');
    } catch {
      await accountsChanged('refresh').catch(() => {});
    } finally {
      setRefreshing(false);
    }
  };

  const mode = useContext(WorkspaceActionMode);
  const notice = switchNotice && (
    <p className={switchNotice.kind === 'error' ? 'gemini-desktop-settings-error' : undefined}
      role={switchNotice.kind === 'error' ? 'alert' : 'status'}>{switchNotice.text}</p>
  );
  if (mode === 'switch') {
    return <div className="workspace-picker-action">
      <WorkspaceQuickAction mode={mode} label={switchLabel} busy={switching} disabled={switchDisabled}
        onActivate={handleSwitch} icon={usesAccountPicker ? <UsersRound size={15} /> : undefined} />
      {notice}
    </div>;
  }
  if (mode === 'refresh') {
    return <WorkspaceQuickAction mode={mode} onActivate={handleRefresh} busy={refreshing}
      disabled={switching || !account.has_refresh_token} />;
  }

  return (
    <div className="account-mini-card gemini-desktop-mini-card">
      <div className="account-mini-header">
        <div className="account-info-row">
          <span className="account-email" title={name}>{name}</span>
          <GeminiTierBadge tier={presentation.tier} workspace={presentation.workspace} />
        </div>
      </div>

      <div className="account-mini-quotas">
        <GeminiQuotaSection presentation={presentation} compact />
      </div>

      {notice}
      <div className="account-mini-actions icon-only-row">
        <button
          type="button"
          className="mini-icon-btn"
          onClick={() => void handleSwitch()}
          disabled={switchDisabled}
          title={switchLabel}
          aria-label={switchLabel}
        >
          {switching ? <RotateCw size={14} className="loading-spinner" /> : usesAccountPicker ? <UsersRound size={14} /> : <Play size={14} />}
        </button>
        <button
          type="button"
          className="mini-icon-btn"
          onClick={() => void handleRefresh()}
          disabled={refreshing || switching || !account.has_refresh_token}
          title={t('common.refresh')}
          aria-label={t('common.refresh')}
        >
          <RotateCw size={14} className={refreshing ? 'loading-spinner' : undefined} />
        </button>
      </div>
    </div>
  );
}

export function GeminiDashboardCard({ onNavigate, maskAccountText, hideCardButton }: GeminiDashboardCardProps) {
  const { t } = useTranslation();
  const accounts = useGeminiAccountStore((state) => state.accounts);
  const currentAccountId = useGeminiAccountStore((state) => state.currentAccountId);
  const lastSuccessfulUsage = useGeminiAccountStore((state) => state.lastSuccessfulUsage);
  const loading = useGeminiAccountStore((state) => state.loading);
  const error = useGeminiAccountStore((state) => state.error);
  const accountsChanged = useGeminiAccountStore((state) => state.accountsChanged);
  const [refreshingCard, setRefreshingCard] = useState(false);

  const currentAccount = useMemo(
    () => accounts.find(({ id }) => id === currentAccountId) ?? null,
    [accounts, currentAccountId],
  );

  const recommendedAccount = useMemo(() => recommendedGeminiAccount(accounts, currentAccountId, lastSuccessfulUsage),
    [accounts, currentAccountId, lastSuccessfulUsage]);

  const handleRefreshCard = async () => {
    if (refreshingCard || accounts.length === 0) return;
    setRefreshingCard(true);
    try {
      await refreshAllGeminiDesktopAccounts();
      await accountsChanged('refresh');
    } catch {
      await accountsChanged('refresh').catch(() => {});
    } finally {
      setRefreshingCard(false);
    }
  };

  return (
    <div className="main-card windsurf-card gemini-desktop-dashboard" aria-busy={loading || refreshingCard}>
      <div className="main-card-header">
        <div className="header-title">
          <GeminiIcon size={18} />
          <h3>{t('nav.gemini')}</h3>
        </div>
        <div className="header-action-group">
          <button
            type="button"
            className="header-action-btn"
            onClick={() => void handleRefreshCard()}
            disabled={refreshingCard || accounts.length === 0}
            title={t('common.refresh')}
          >
            <RotateCw size={14} className={refreshingCard ? 'loading-spinner' : undefined} />
            <span>{t('common.refresh')}</span>
          </button>
          {hideCardButton}
        </div>
      </div>

      <div className="split-content">
        <div className="split-half current-half">
          <span className="half-label">
            <CheckCircle2 size={12} aria-hidden="true" /> {t('dashboard.current')}
          </span>
          {currentAccount ? (
            <GeminiDashboardAccountContent account={currentAccount} maskAccountText={maskAccountText} />
          ) : (
            <div className="empty-slot">
              {t(loading ? 'common.loading' : error ? 'geminiDesktop.accountsLoadFailed' : 'geminiDesktop.noCurrentAccount')}
            </div>
          )}
        </div>

        <div className="split-divider" />

        <div className="split-half recommend-half">
          <span className="half-label">
            <Sparkles size={12} aria-hidden="true" /> {t('dashboard.recommended')}
          </span>
          {recommendedAccount ? (
            <GeminiDashboardAccountContent account={recommendedAccount} maskAccountText={maskAccountText} />
          ) : (
            <div className="empty-slot-text">{t('dashboard.noRecommendation')}</div>
          )}
        </div>
      </div>

      <button type="button" className="card-footer-action" onClick={() => onNavigate('gemini-desktop')}>
        {t('dashboard.viewAllAccounts')}
      </button>
    </div>
  );
}
