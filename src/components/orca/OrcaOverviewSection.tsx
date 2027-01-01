import { AccountGuide, EmptyGuide } from '../account-guide/AccountGuide';
import { getSnapshotPlanBadge } from '../../presentation/platformPlanBadge';
import { useMemo, useState, type ReactNode } from 'react';
import {
  CheckCircle2,
  Download,
  Eye,
  EyeOff,
  Play,
  Plus,
  RefreshCw,
  RotateCw,
  Search,
  Settings2,
} from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useBindingGroups } from '../workspace/features/useBindingGroups';
import { useDurableUiSetting } from '../../hooks/useDurableUiSetting';
import type {
  OrcaDriverKind,
  OrcaProviderBindingView,
  OrcaWorkspaceView,
} from '../../types/orca';
import { ORCA_PLATFORM_ORDER_STORAGE_KEY } from '../../utils/durableUiSettings';
import { renderPlatformIcon } from '../../utils/platformMeta';
import { AccountOverviewToolbar } from '../AccountOverviewToolbar';
import { QuickSettingsPopover } from '../QuickSettingsPopover';
import { QuickActions } from '../quick-actions/QuickActions';
import { T3codeQuotaSection } from '../t3code/t3codePresentation';
import { OrcaCommonSettings } from './OrcaNativeSettings';
import { getOrderedOrcaPlatforms } from './orcaPlatformRegistry';

interface OrcaOverviewSectionProps {
  adding: boolean;
  closeAdd: () => void;
  workspace: OrcaWorkspaceView | null;
  loading: boolean;
  busyKey: string | null;
  refreshingAll: boolean;
  restarting: boolean;
  importingLocal: boolean;
  gatewayName: string;
  privacyModeEnabled: boolean;
  onTogglePrivacyMode: () => void;
  maskAccountText: (value?: string | null) => string;
  renderPlanBadge: (
    driver: OrcaDriverKind,
    id?: string,
    plan?: string,
    apiService?: boolean,
  ) => ReactNode;
  onAdd: (driver: OrcaDriverKind) => void;
  onActivate: (binding: OrcaProviderBindingView) => void;
  onSwitch: (binding: OrcaProviderBindingView) => void;
  onRemove: (binding: OrcaProviderBindingView) => void;
  onConfigureRuntime: (driver: OrcaDriverKind) => void;
  onRefreshAll: () => void;
  onStartOrRestart: () => void;
  onImportFromLocalOrca: () => void;
}

export function OrcaOverviewSection({
  adding, closeAdd,
  workspace,
  loading,
  busyKey,
  refreshingAll,
  restarting,
  importingLocal,
  gatewayName,
  privacyModeEnabled,
  onTogglePrivacyMode,
  maskAccountText,
  renderPlanBadge,
  onAdd,
  onActivate,
  onSwitch,
  onRemove,
  onConfigureRuntime,
  onRefreshAll,
  onStartOrRestart,
  onImportFromLocalOrca,
}: OrcaOverviewSectionProps) {
  const { t } = useTranslation();
  const [search, setSearch] = useState('');
  const savedOrder = useDurableUiSetting(ORCA_PLATFORM_ORDER_STORAGE_KEY);
  const busy = Boolean(busyKey) || restarting || importingLocal;

  const groups = useMemo(() => {
    const query = search.trim().toLowerCase();
    const allBindings = workspace?.bindings ?? [];
    return getOrderedOrcaPlatforms(savedOrder).flatMap((spec) => {
      const bindings = allBindings.filter((item) => item.driver === spec.driver);
      const accounts = spec.getAccounts(workspace);
      if (!bindings.length && !accounts.length) return [];

      const rows = bindings.map((binding) => {
        const matched = accounts.find((item) => item.id === binding.boundAccountId);
        const email = binding.boundAccountEmail?.trim() || matched?.email?.trim() || '';
        const displayName =
          binding.boundAccountDisplayName?.trim() || matched?.displayName?.trim() || '';
        const primary = binding.boundIsApiService
          ? gatewayName
          : maskAccountText(displayName || email || binding.displayName);
        const secondary =
          !binding.boundIsApiService &&
          displayName &&
          email &&
          email.toLowerCase() !== displayName.toLowerCase()
            ? maskAccountText(email)
            : '';
        return {
          binding,
          matched,
          primary,
          secondary,
          email,
          displayName,
        };
      });

      const visible = rows.filter(({ primary, secondary, email, displayName, binding }) =>
        !query || [spec.label, primary, secondary, email, displayName, binding.boundAccountPlan]
          .some((value) => value?.toLowerCase().includes(query))
        || (!binding.boundIsApiService && getSnapshotPlanBadge(binding.driver, binding.boundAccountId, binding.boundAccountPlan, t)
          .label.toLowerCase().includes(query)));
      if (query && !visible.length && !spec.label.toLowerCase().includes(query)) return [];
      visible.sort((a, b) => Number(b.binding.isActiveDefault) - Number(a.binding.isActiveDefault));
      return [{ spec, count: rows.length, rows: visible }];
    });
  }, [gatewayName, maskAccountText, savedOrder, search, t, workspace]);

  const orcaRunning = Boolean(workspace?.orcaRunning);
  const runtimeConnected = Boolean(workspace?.runtimeConnected);
  const { visibleGroups, groupNavigation, clearDriver } = useBindingGroups(groups);
  const privacyLabel = t(privacyModeEnabled ? 'privacy.showSensitive' : 'privacy.hideSensitive');
  const refreshLabel = t('common.shared.refreshAll');
  const linkedAccounts = workspace?.bindings.map(binding => ({ id: binding.bindingId })) ?? [];
  const launchLabel = t(orcaRunning ? 'instances.actions.restart' : 'instances.actions.start');
  const defaultLabel = t('t3code.providerWorkspace.builtinTag');
  const LaunchIcon = restarting ? RefreshCw : orcaRunning ? RotateCw : Play;

  return (
    <>
      <AccountOverviewToolbar className="t3code-overview-toolbar orca-overview-toolbar">
        <div className="toolbar-left">
          <div className="search-box">
            <Search size={16} className="search-icon" />
            <input
              type="search"
              aria-label={t('orca.overview.searchPlaceholder')}
              placeholder={t('orca.overview.searchPlaceholder')}
              value={search}
              onChange={(event) => { clearDriver(); setSearch(event.target.value); }}
            />
          </div>
          {workspace && (
            <span
              className={`pill t3code-runtime-pill orca-runtime-pill ${orcaRunning ? 'pill-success' : 'pill-secondary'}`}
            >
              <span className="t3code-runtime-dot orca-runtime-dot" aria-hidden="true" />
              {t(orcaRunning ? 'instances.status.running' : 'instances.status.stopped')}
              {orcaRunning && runtimeConnected && ` · ${t('orca.overview.rpcConnected')}`}
            </span>
          )}
        </div>
        <div className="toolbar-right">
          <AccountGuide platform="orca" ready={Boolean(workspace) && !loading} accounts={linkedAccounts}
            open={adding} close={closeAdd} busy={busy} />
          <button
            type="button"
            className="btn btn-primary btn-sm t3code-overview-launch orca-overview-launch"
            disabled={busy || !workspace}
            aria-busy={restarting}
            onClick={onStartOrRestart}
          >
            <LaunchIcon
              size={14}
              className={restarting ? 'loading-spinner' : undefined}
              aria-hidden="true"
            />
            {launchLabel}
          </button>
          <button
            type="button"
            className="btn btn-secondary btn-sm orca-toolbar-import-btn"
            disabled={busy || loading}
            onClick={onImportFromLocalOrca}
            title={t('orca.localImport.buttonDesc')}
          >
            {importingLocal ? (
              <RefreshCw size={14} className="loading-spinner" aria-hidden="true" />
            ) : (
              <Download size={14} aria-hidden="true" />
            )}
            <span>{t('orca.localImport.button')}</span>
          </button>
          <OrcaCommonSettings />
          <QuickActions variant="toolbar" scope="orca.toolbar">
            <button data-quick="refresh"
              type="button"
              className="btn btn-secondary icon-only t3code-toolbar-icon-btn orca-toolbar-icon-btn"
              disabled={loading || refreshingAll || busy}
              title={refreshLabel}
              aria-label={refreshLabel}
              onClick={onRefreshAll}
            >
              <RefreshCw size={14} className={refreshingAll ? 'loading-spinner' : undefined} />
            </button>
            <button data-quick="privacy"
              type="button"
              className="btn btn-secondary icon-only t3code-toolbar-icon-btn orca-toolbar-icon-btn"
              onClick={onTogglePrivacyMode}
              title={privacyLabel}
              aria-label={privacyLabel}
            >
              {privacyModeEnabled ? <EyeOff size={14} /> : <Eye size={14} />}
            </button>
            <QuickSettingsPopover data-quick="settings" data-quick-label={t("nav.settings")} type="orca" />
          </QuickActions>
        </div>
      </AccountOverviewToolbar>

      {loading && !workspace && (
        <div className="loading-container" role="status">
          <RefreshCw size={20} className="loading-spinner" />
          <p>{t('common.loading')}</p>
        </div>
      )}

      {workspace && linkedAccounts.length === 0 && <div className="account-guide-empty"><EmptyGuide platform="orca" /></div>}
      {workspace && groups.length === 0 && (
        <div className="empty-state">
          {search.trim() ? <h3>{t('common.shared.noMatch.title')}</h3> : (
            <>
              <p>{t('accountGuide.methods.link')}</p>
              <div className="account-guide-sources">
                {getOrderedOrcaPlatforms(savedOrder).map(spec => (
                  <button key={spec.driver} type="button" className="btn btn-secondary btn-sm"
                    data-guide-add disabled={busy} onClick={() => onAdd(spec.driver)}>
                    <Plus size={14} />{spec.label}
                  </button>
                ))}
              </div>
            </>
          )}
        </div>
      )}
      {groupNavigation}
      {groups.length > 0 && (
        <div className="t3code-overview-list">
          <div className="t3code-overview-columns t3code-overview-aligned" aria-hidden="true">
            <span>{t('t3code.providerWorkspace.platformAccount')}</span>
            <span>{t('t3code.providerWorkspace.quotaLabel')}</span>
            <span>{t('t3code.providerWorkspace.runtimeStatus')}</span>
            <span>{t('t3code.overview.actions')}</span>
          </div>

          {visibleGroups.map(({ spec, count, rows }) => {
            const overrideCfg = workspace?.runtimeOverrides?.[spec.driver];
            const hasCustomRuntime = Boolean(
              overrideCfg &&
                (overrideCfg.commandOverride.trim() ||
                  overrideCfg.extraArgs.trim() ||
                  overrideCfg.extraEnv.length > 0),
            );
            return (
              <section
                key={spec.driver}
                className={`t3code-overview-group ${rows.length > 0 ? 'has-accounts' : 'is-empty'}`}
                aria-label={spec.label}
              >
                <header className="t3code-overview-group-header">
                  <h3 className="t3code-overview-heading">
                    <span className="t3code-group-icon" aria-hidden="true">
                      {renderPlatformIcon(spec.platformId, 16)}
                    </span>
                    <span className="t3code-overview-platform-name" title={spec.label}>
                      {spec.label}
                    </span>
                    <span className={`t3code-overview-count${count > 0 ? ' is-active' : ''}`}>
                      {count}
                    </span>
                    {spec.sharedSlotGroup && (
                      <span
                        className="orca-slot-badge"
                        title={t('orca.overview.sharedCodebuddySlotDesc')}
                      >
                        {t('orca.overview.sharedCodebuddySlot')}
                      </span>
                    )}
                  </h3>
                  <div className="orca-overview-header-actions">
                    <button
                      type="button"
                      className={`btn btn-secondary btn-sm t3code-overview-action orca-runtime-btn${hasCustomRuntime ? ' is-configured' : ''}`}
                      disabled={busy}
                      onClick={() => onConfigureRuntime(spec.driver)}
                      title={t('orca.runtimeModal.title')}
                    >
                      <Settings2 size={13} aria-hidden="true" />
                      <span>{t('orca.runtimeModal.shortButton')}</span>
                    </button>
                    <button
                      type="button"
                      data-guide-add className="btn btn-secondary btn-sm t3code-overview-action t3code-overview-add-btn"
                      disabled={busy}
                      onClick={() => onAdd(spec.driver)}
                    >
                      <Plus size={14} aria-hidden="true" />
                      {t('t3code.providerWorkspace.addAccount')}
                    </button>
                  </div>
                </header>

                {rows.length === 0 && (
                  <p className="t3code-overview-empty">{t('t3code.overview.noLinkedAccounts')}</p>
                )}

                {rows.map(({ binding, matched, primary, secondary }) => {
                  const rowBusy = busyKey === binding.bindingId;
                  const isDefault = binding.isActiveDefault;
                  const isolatedCodex = binding.integrationMode === 'isolated_codex';
                  const syncedStatus = isolatedCodex ? 'orca.status.isolatedCodex' : 'orca.status.liveActive';
                  const retrySync = Boolean(workspace?.runtimeConnected && isDefault && !binding.appliedLive);
                  const setDefaultLabel = t(retrySync ? 'common.retry' : 't3code.overview.setDefaultAccount');
                  const removeLabel = t('t3code.overview.removeAccount');
                  const switchLabel = t('t3code.providerWorkspace.switchAccount');
                  const supportsSwitch =
                    binding.driver === 'qoder' || binding.driver === 'qoder_cn';
                  const cliMissing = !binding.cliInstalled && spec.driver !== 'codex';
                  const authExpired = matched?.authExpired === true;
                  const statusTone = authExpired || cliMissing || binding.statusMessage
                    ? 'warning'
                    : binding.appliedLive
                      ? 'ready'
                      : 'neutral';
                  const statusKey = binding.statusMessage
                    ? 'common.failed'
                    : cliMissing
                      ? 'orca.status.cliNotDetected'
                      : binding.appliedLive
                        ? syncedStatus
                        : isDefault
                          ? 'orca.status.readyOnLaunch'
                          : 'orca.status.standby';
                  const statusText = t(authExpired ? 'common.shared.quota.authExpired' : statusKey);
                  const statusTitle = authExpired ? t('common.shared.quota.authExpiredHint') : binding.statusMessage || (cliMissing
                    ? t('orca.status.cliNotDetectedDesc')
                    : isolatedCodex && binding.appliedLive
                      ? t('orca.status.isolatedCodexDesc')
                      : binding.wrapperPath || binding.homePath || statusText);

                  return (
                    <div
                      key={binding.bindingId}
                      className={`t3code-overview-entry t3code-overview-aligned${isDefault ? ' is-default' : ''}`}
                    >
                      <div className="t3code-overview-account">
                        <div className="t3code-overview-account-heading">
                          <span className="t3code-overview-account-name" title={primary}>
                            {primary}
                          </span>
                          <span className="t3code-overview-account-plan">
                            {renderPlanBadge(
                              spec.driver,
                              binding.boundAccountId,
                              binding.boundAccountPlan,
                              binding.boundIsApiService,
                            )}
                          </span>
                        </div>
                        {secondary && (
                          <span className="t3code-overview-account-email" title={secondary}>
                            {secondary}
                          </span>
                        )}
                      </div>

                      <T3codeQuotaSection
                        driver={spec.driver}
                        windows={binding.windows}
                        quotaSummaryGroups={binding.quotaSummaryGroups}
                        providerQuota={binding.providerQuota}
                        cached={authExpired}
                        allowQuotaOverflow={binding.boundIsApiService}
                        compact
                        emptyLabel={t('t3code.quotaQuery.empty')}
                      />

                      <div className="t3code-overview-runtime">
                        <span
                          className={`t3code-overview-entry-status t3code-status-pill is-${statusTone}`}
                          title={statusTitle}
                        >
                          {statusTone === 'ready' && (
                            <CheckCircle2 size={13} aria-hidden="true" />
                          )}
                          <span>{statusText}</span>
                        </span>
                        {cliMissing && (
                          <button
                            type="button"
                            className="btn btn-secondary btn-sm t3code-overview-action"
                            disabled={busy}
                            onClick={() => onConfigureRuntime(spec.driver)}
                          >
                            {t('appPath.missing.configurePath')}
                          </button>
                        )}
                      </div>

                      <div className="t3code-overview-entry-actions">
                        {isDefault && (
                          <span
                            data-guide-use={binding.bindingId} className="tag-pill t3code-overview-default-tag"
                            title={defaultLabel}
                          >
                            {defaultLabel}
                          </span>
                        )}
                        {(!isDefault || retrySync) && (
                          <button
                            type="button"
                            data-guide-use={binding.bindingId} className="btn btn-secondary btn-sm t3code-overview-action t3code-overview-default-btn"
                            disabled={busy}
                            aria-busy={rowBusy}
                            aria-label={`${setDefaultLabel} · ${primary}`}
                            onClick={() => onActivate(binding)}
                          >
                            {rowBusy && <RefreshCw size={13} className="loading-spinner" />}
                            {setDefaultLabel}
                          </button>
                        )}
                        {supportsSwitch && (
                          <button
                            type="button"
                            data-guide-use={binding.bindingId} className="btn btn-secondary btn-sm t3code-overview-action t3code-overview-switch"
                            disabled={busy}
                            aria-label={`${switchLabel} · ${primary}`}
                            onClick={() => onSwitch(binding)}
                          >
                            {switchLabel}
                          </button>
                        )}
                        <button
                          type="button"
                          className="btn btn-ghost btn-sm t3code-overview-action t3code-overview-remove"
                          disabled={busy}
                          aria-label={`${removeLabel} · ${primary}`}
                          onClick={() => onRemove(binding)}
                        >
                          {removeLabel}
                        </button>
                      </div>
                    </div>
                  );
                })}
              </section>
            );
          })}
        </div>
      )}
    </>
  );
}
