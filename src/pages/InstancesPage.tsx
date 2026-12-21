import { AntigravityClientTabs } from '../components/AntigravityClientIcon';
import { AntigravityInstanceLaunchDialog } from '../components/AntigravityInstanceLaunchDialog';
import { useEffect, useMemo, useState, useSyncExternalStore } from 'react';
import { useTranslation } from 'react-i18next';
import { InstancesManager } from '../components/InstancesManager';
import { OverviewTabsHeader } from '../components/OverviewTabsHeader';
import { useAntigravityRuntimeTarget } from '../hooks/useAntigravityRuntimeTarget';
import { type AntigravityRuntimeTarget } from '../utils/antigravityRuntimeTarget';
import { useDurableUiSetting } from '../hooks/useDurableUiSetting';
import { useAccountsOverviewFilterState } from '../hooks/useAccountsOverviewFilterState';
import { readAccountsOverviewFilterField, readAccountsOverviewFilterPersistenceEnabled, resolveAccountSortMode } from '../utils/accountsOverviewFilterPersistence';
import { subscribeUserMemory } from '../utils/userMemory';
import { useAccountStore } from '../stores/useAccountStore';
import { useAntigravityLegacyInstanceStore } from '../stores/useAntigravityLegacyInstanceStore';
import { useInstanceStore } from '../stores/useInstanceStore';
import type { Account } from '../types/account';
import { Page } from '../types/navigation';
import { DisplayGroup, getDisplayGroups } from '../services/groupService';
import {
  buildAntigravityAccountPresentation,
  buildQuotaPreviewLines,
} from '../presentation/platformAccountPresentation';
import { scheduleNextAntigravityQuotaReset } from '../utils/antigravityQuotaReset';
import { useStaticCountdownNow } from '../hooks/useStaticCountdownNow';
import { collectAntigravityResetTargetMs } from '../utils/staticCountdownClock';
import {
  createAntigravityAccountComparator,
  DEFAULT_ANTIGRAVITY_SORT_BY,
  normalizeAntigravitySortBy,
  normalizeAntigravitySortDirection,
} from '../utils/antigravityAccountSort';
import {
  ANTIGRAVITY_CUSTOM_SORT_ACTIVE_KEY,
  ANTIGRAVITY_FILTER_FIELD_SORT_BY,
  ANTIGRAVITY_FILTER_FIELD_SORT_DIRECTION,
  ANTIGRAVITY_FILTER_PERSISTENCE_SCOPE,
  readAntigravityCustomSortOrder,
} from './antigravityAccountOverviewModel';

interface InstancesPageProps {
  onNavigate?: (page: Page) => void;
}

export function InstancesPage({ onNavigate }: InstancesPageProps) {
  const { t } = useTranslation();
  const preferredTarget = useAntigravityRuntimeTarget();
  const [selectedTarget, setSelectedTarget] = useState<AntigravityRuntimeTarget>();
  const runtimeTarget = selectedTarget ?? preferredTarget;
  const [launchRequest, setLaunchRequest] = useState<{ target: AntigravityRuntimeTarget; instanceId: string }>();
  const legacyInstanceStore = useAntigravityLegacyInstanceStore();
  const ideInstanceStore = useInstanceStore();
  const instanceStore =
    runtimeTarget === 'antigravity' ? legacyInstanceStore : ideInstanceStore;
  const { accounts, currentAccountsByTarget, fetchAccounts, fetchCurrentAccount } = useAccountStore();
  const currentAccount = currentAccountsByTarget[runtimeTarget] ?? null;
  const [displayGroups, setDisplayGroups] = useState<DisplayGroup[]>([]);
  const [agQuotaResetTick, setAgQuotaResetTick] = useState(0);
  const countdownTargets = useMemo(() => collectAntigravityResetTargetMs(accounts), [accounts]);
  const countdownNowMs = useStaticCountdownNow(countdownTargets);

  useEffect(
    () => scheduleNextAntigravityQuotaReset(accounts, () => setAgQuotaResetTick((tick) => tick + 1)),
    [accounts, agQuotaResetTick],
  );

  const [rememberedSortBy] = useAccountsOverviewFilterState(
    ANTIGRAVITY_FILTER_PERSISTENCE_SCOPE, ANTIGRAVITY_FILTER_FIELD_SORT_BY,
    () => readAccountsOverviewFilterPersistenceEnabled(ANTIGRAVITY_FILTER_PERSISTENCE_SCOPE)
      ? normalizeAntigravitySortBy(readAccountsOverviewFilterField<string | null>(
          ANTIGRAVITY_FILTER_PERSISTENCE_SCOPE, ANTIGRAVITY_FILTER_FIELD_SORT_BY, null,
        ))
      : DEFAULT_ANTIGRAVITY_SORT_BY,
  );
  const sortBy = resolveAccountSortMode(
    rememberedSortBy, useDurableUiSetting(ANTIGRAVITY_CUSTOM_SORT_ACTIVE_KEY), DEFAULT_ANTIGRAVITY_SORT_BY,
  );
  const [sortDirection] = useAccountsOverviewFilterState(
    ANTIGRAVITY_FILTER_PERSISTENCE_SCOPE, ANTIGRAVITY_FILTER_FIELD_SORT_DIRECTION,
    () => normalizeAntigravitySortDirection(readAccountsOverviewFilterPersistenceEnabled(ANTIGRAVITY_FILTER_PERSISTENCE_SCOPE)
      ? readAccountsOverviewFilterField<string | null>(
          ANTIGRAVITY_FILTER_PERSISTENCE_SCOPE, ANTIGRAVITY_FILTER_FIELD_SORT_DIRECTION, null,
        )
      : null),
  );
  const getOrderSnapshot = () => JSON.stringify(readAntigravityCustomSortOrder());
  const order = useSyncExternalStore(subscribeUserMemory, getOrderSnapshot, getOrderSnapshot);
  const customSortOrderIndex = useMemo(
    () => new Map((JSON.parse(order) as string[]).map((id, index) => [id, index])),
    [order],
  );

  const sortedAccountsForSelect = useMemo(
    () => [...accounts].sort(createAntigravityAccountComparator({
      sortBy,
      sortDirection,
      displayGroups,
      currentAccountId: currentAccount?.id ?? null,
      customSortOrderIndex,
    })),
    [accounts, agQuotaResetTick, currentAccount?.id, customSortOrderIndex, displayGroups, sortBy, sortDirection],
  );

  useEffect(() => {
    fetchAccounts();
    fetchCurrentAccount(runtimeTarget);
  }, [fetchAccounts, fetchCurrentAccount, runtimeTarget]);

  useEffect(() => {
    getDisplayGroups()
      .then((groups) => {
        setDisplayGroups(groups);
      })
      .catch((error) => {
        console.error('Failed to load display groups:', error);
      });
  }, []);

  const renderAccountQuotaPreview = (account: Account) => {
    const presentation = buildAntigravityAccountPresentation(account, displayGroups, t, countdownNowMs);
    const lines = buildQuotaPreviewLines(presentation.quotaItems, 3);
    if (lines.length === 0) {
      return <span className="account-quota-empty">{t('instances.quota.empty', '暂无配额缓存')}</span>;
    }
    return (
      <div className="account-quota-preview">
        {lines.map((line) => (
          <span className="account-quota-item" key={`${account.id}-${line.key}`}>
            <span className={`quota-dot ${line.quotaClass}`} />
            <span className={`quota-text ${line.quotaClass}`}>
              {line.text}
            </span>
          </span>
        ))}
      </div>
    );
  };

  return (
    <div className="instances-page">
      <OverviewTabsHeader
        active="instances"
        onNavigate={onNavigate}
        subtitle={t('instances.subtitle')}
      />
      <AntigravityClientTabs selected={runtimeTarget} onSelect={setSelectedTarget} />
      <InstancesManager
        key={runtimeTarget}
        instanceStore={instanceStore}
        accounts={sortedAccountsForSelect}
        fetchAccounts={fetchAccounts}
        renderAccountQuotaPreview={renderAccountQuotaPreview}
        renderAccountBadge={(account) => {
          const presentation = buildAntigravityAccountPresentation(account, displayGroups, t, countdownNowMs);
          return (
            <span className={`tier-badge ${presentation.planClass}`} title={presentation.planTitle || presentation.planLabel}>{presentation.planLabel}</span>
          );
        }}
        getAccountSearchText={(account) => {
          const presentation = buildAntigravityAccountPresentation(account, displayGroups, t, countdownNowMs);
          return `${presentation.displayName} ${presentation.planLabel} ${account.name ?? ''}`;
        }}
        appType={runtimeTarget}
        onLaunchRequest={(instance) => setLaunchRequest({ target: runtimeTarget, instanceId: instance.id })}
      />
      {launchRequest && <AntigravityInstanceLaunchDialog source={launchRequest} onClose={() => setLaunchRequest(undefined)} />}
    </div>
  );
}
