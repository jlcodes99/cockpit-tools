import { useState } from 'react';
import { AlertCircle, BarChart3, ChevronDown, CircleAlert, RefreshCw, RotateCw, X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { OrcaIcon } from '../components/icons/OrcaIcon';
import { OrcaModals, type OrcaModalState } from '../components/orca/OrcaModals';
import { OrcaCodexSwitchConfirmation } from '../components/orca/OrcaCodexSwitchConfirmation';
import { OrcaOverviewSection } from '../components/orca/OrcaOverviewSection';
import { OrcaUsageSection } from '../components/orca/OrcaUsageSection';
import { useOrcaWorkspaceController } from '../components/orca/useOrcaWorkspaceController';
import { PlatformOverviewTabsHeader } from '../components/platform/PlatformOverviewTabsHeader';
import type { Page } from '../types/navigation';
import './T3codeAccountLinkPage.css';
import './OrcaAccountsPage.css';

interface OrcaAccountsPageProps {
  onNavigate?: (page: Page) => void;
}

export function OrcaAccountsPage({ onNavigate }: OrcaAccountsPageProps = {}) {
  const { t } = useTranslation();
  const controller = useOrcaWorkspaceController();
  const [activeTab, setActiveTab] = useState<'overview' | 'usage'>('overview');
  const [modal, setModal] = useState<OrcaModalState | null>(null);

  return (
    <div className="ghcp-accounts-page t3code-accounts-page orca-accounts-page">
      <PlatformOverviewTabsHeader<'overview' | 'usage'>
        platform="orca"
        active={activeTab}
        onTabChange={setActiveTab}
        tabs={['overview', 'usage']}
        pageRegistry={[
          {
            id: 'overview',
            label: t('overview.title'),
            icon: <OrcaIcon size={16} className="tab-icon" />,
          },
          {
            id: 'usage',
            label: t('t3code.usageStats.tab'),
            icon: <BarChart3 className="tab-icon" />,
          },
        ]}
      />

      {activeTab === 'usage' ? (
        <OrcaUsageSection
          orcaRunning={Boolean(controller.activeWorkspace?.orcaRunning)}
          onStartOrca={controller.handleStartOrRestart}
        />
      ) : (
        <>

      <div
        className={`ghcp-flow-notice ${controller.isFlowNoticeCollapsed ? 'collapsed' : ''}`}
        role="note"
        aria-live="polite"
      >
        <button
          type="button"
          className="ghcp-flow-notice-toggle"
          onClick={() => controller.setIsFlowNoticeCollapsed((prev) => !prev)}
          aria-expanded={!controller.isFlowNoticeCollapsed}
        >
          <div className="ghcp-flow-notice-title">
            <CircleAlert size={16} />
            <span>{t('orca.flowNotice.title')}</span>
          </div>
          <ChevronDown
            size={16}
            className={`ghcp-flow-notice-arrow ${controller.isFlowNoticeCollapsed ? 'collapsed' : ''}`}
          />
        </button>
        {!controller.isFlowNoticeCollapsed && (
          <div className="ghcp-flow-notice-body">
            <div className="ghcp-flow-notice-desc">{t('orca.flowNotice.desc')}</div>
            <ul className="ghcp-flow-notice-list">
              <li>{t('orca.flowNotice.isolation')}</li>
              <li>{t('orca.flowNotice.modes')}</li>
            </ul>
          </div>
        )}
      </div>

      {controller.needsRestartNotice && (
        <div className="orca-restart-banner" role="status">
          <div className="orca-restart-banner-text">
            <AlertCircle size={15} />
            <span>{t('orca.messages.restartBanner')}</span>
          </div>
          <button
            className="btn btn-primary btn-sm"
            type="button"
            disabled={
              controller.restarting ||
              Boolean(controller.busyKey) ||
              controller.loading
            }
            onClick={() => void controller.handleStartOrRestart()}
          >
            {controller.restarting ? (
              <RefreshCw size={14} className="loading-spinner" />
            ) : (
              <RotateCw size={14} />
            )}
            <span>
              {controller.restarting
                ? t('instances.status.restarting')
                : t('t3code.quotaQuery.restartToApply')}
            </span>
          </button>
        </div>
      )}

      {controller.loadError && (
        <div className="message-bar error" role="alert">
          <span>{controller.loadError}</span>
          <button
            type="button"
            onClick={() => void controller.loadWorkspace()}
            title={t('common.retry')}
          >
            <RefreshCw size={14} />
          </button>
        </div>
      )}

      {controller.message && (
        <div
          className={`message-bar ${controller.message.tone === 'error' ? 'error' : 'success'}`}
          role={controller.message.tone === 'error' ? 'alert' : 'status'}
        >
          <span>{controller.message.text}</span>
          <button
            type="button"
            onClick={() => controller.setMessage(null)}
            aria-label={t('common.close')}
          >
            <X size={14} />
          </button>
        </div>
      )}

      <OrcaOverviewSection
        adding={modal?.kind === 'add'}
        closeAdd={() => setModal(null)}
        workspace={controller.activeWorkspace}
        loading={controller.loading}
        busyKey={controller.busyKey}
        refreshingAll={controller.refreshingAll}
        restarting={controller.restarting}
        importingLocal={controller.importingLocal}
        gatewayName={controller.gatewayName}
        privacyModeEnabled={controller.privacyModeEnabled}
        onTogglePrivacyMode={controller.togglePrivacyMode}
        maskAccountText={controller.maskAccountText}
        renderPlanBadge={controller.renderPlanBadge}
        onAdd={(driver) => {
          setModal({ kind: 'add', driver });
          if (driver === 'codex') void controller.loadApiServiceQuota();
        }}
        onActivate={(binding) => void controller.activateBinding(binding)}
        onSwitch={(binding) => setModal({ kind: 'switch', binding })}
        onRemove={(binding) => setModal({ kind: 'remove', binding })}
        onConfigureRuntime={(driver) => setModal({ kind: 'runtime', driver })}
        onRefreshAll={() => void controller.handleRefreshAll()}
        onStartOrRestart={() => void controller.handleStartOrRestart()}
        onImportFromLocalOrca={() => void controller.handleImportFromLocalOrca()}
      />
        </>
      )}

      {modal && (
        <OrcaModals
          modal={modal}
          suspended={Boolean(controller.codexConfirmation)}
          workspace={controller.activeWorkspace}
          gatewayName={controller.gatewayName}
          maskAccountText={controller.maskAccountText}
          renderPlanBadge={controller.renderPlanBadge}
          onClose={() => setModal(null)}
          onAdd={controller.addAccount}
          onSwitch={controller.switchBindingAccount}
          onRemove={controller.removeBinding}
          onSaveRuntime={controller.saveRuntimeOverride}
          onNavigate={onNavigate}
        />
      )}
      {controller.codexConfirmation && <OrcaCodexSwitchConfirmation {...controller.codexConfirmation} />}
    </div>
  );
}
