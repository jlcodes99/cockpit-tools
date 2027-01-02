import { useEffect, useState } from 'react';
import { AlertCircle, BarChart3, ChevronDown, CircleAlert, RefreshCw, RotateCw, X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { T3CodeIcon } from '../components/icons/T3CodeIcon';
import { PlatformOverviewTabsHeader } from '../components/platform/PlatformOverviewTabsHeader';
import { T3codeModals, type T3codeModalState } from '../components/t3code/T3codeModals';
import { T3codeOverviewSection } from '../components/t3code/T3codeOverviewSection';
import { T3codeUsageSection } from '../components/t3code/T3codeUsageSection';
import { useT3codeWorkspaceController } from '../components/t3code/useT3codeWorkspaceController';
import type { Page } from '../types/navigation';
import './T3codeAccountLinkPage.css';

export interface T3codeAccountLinkPageProps {
  cliAccount?: string;
  onCliHandled?: () => void;
  onNavigate?: (page: Page) => void;
}

export function T3codeAccountLinkPage({ onNavigate, cliAccount, onCliHandled }: T3codeAccountLinkPageProps = {}) {
  const { t } = useTranslation();
  const controller = useT3codeWorkspaceController();
  const [activeTab, setActiveTab] = useState<'overview' | 'usage'>('overview');
  const [modal, setModal] = useState<T3codeModalState | null>(null);

  useEffect(() => {
    if (!cliAccount || !controller.activeWorkspace) return;
    setActiveTab('overview');
    const bound = controller.activeWorkspace.providerInstances.some(
      item => item.driver === 'workbuddy' && item.boundAccountId === cliAccount,
    );
    if (!bound) setModal({ kind: 'add', driver: 'workbuddy', accountId: cliAccount });
    onCliHandled?.();
  }, [cliAccount, controller.activeWorkspace, onCliHandled]);

  const instanceOptions = controller.instances.map((instance) => ({
    value: instance.id,
    label: instance.isDefault ? t('t3code.providerWorkspace.defaultInstance') : instance.name,
  }));

  return (
    <div className="ghcp-accounts-page t3code-accounts-page">
      <PlatformOverviewTabsHeader<'overview' | 'usage'>
        platform="t3code"
        active={activeTab}
        onTabChange={setActiveTab}
        tabs={['overview', 'usage']}
        pageRegistry={[
          {
            id: 'overview',
            label: t('overview.title', '账号总览'),
            icon: <T3CodeIcon className="tab-icon" />,
          },
          {
            id: 'usage',
            label: t('t3code.usageStats.tab', 'Token 用量'),
            icon: <BarChart3 className="tab-icon" />,
          },
        ]}
      />
      {activeTab === 'usage' ? (
        <T3codeUsageSection
          targetId={controller.targetId}
          instanceOptions={instanceOptions}
          onSelectTarget={controller.selectTarget}
          t3Running={controller.t3Running}
          onStartT3={controller.handleStartOrRestart}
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
            <span>{t('t3code.flowNotice.title')}</span>
          </div>
          <ChevronDown
            size={16}
            className={`ghcp-flow-notice-arrow ${controller.isFlowNoticeCollapsed ? 'collapsed' : ''}`}
          />
        </button>
        {!controller.isFlowNoticeCollapsed && (
          <div className="ghcp-flow-notice-body">
            <div className="ghcp-flow-notice-desc">{t('t3code.flowNotice.desc')}</div>
            <ul className="ghcp-flow-notice-list">
              <li>{t('t3code.flowNotice.permission')}</li>
              <li>{t('t3code.flowNotice.network')}</li>
            </ul>
          </div>
        )}
      </div>

      {controller.showRestartBanner && (
        <div className="t3code-restart-banner" role="status">
          <div className="t3code-restart-banner-text">
            <AlertCircle size={15} />
            <span>{t('t3code.providerWorkspace.needsRestartNotice')}</span>
          </div>
          <button
            className="btn btn-primary btn-sm"
            type="button"
            disabled={
              controller.restarting ||
              Boolean(controller.busyInstanceId) ||
              controller.loading
            }
            onClick={() => void controller.handleStartOrRestart()}
          >
            {controller.restarting ? (
              <RefreshCw size={14} className="loading-spinner" />
            ) : (
              <RotateCw size={14} />
            )}
            {controller.restarting
              ? t('instances.status.restarting')
              : t('t3code.quotaQuery.restartToApply')}
          </button>
        </div>
      )}

      {controller.loadError && (
        <div className="message-bar error" role="alert">
          <span>{controller.loadError}</span>
          <button
            type="button"
            onClick={() => void controller.loadWorkspace(controller.targetId)}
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

      <T3codeOverviewSection
        adding={modal?.kind === 'add'}
        closeAdd={() => setModal(null)}
        workspace={controller.activeWorkspace}
        instanceOptions={instanceOptions}
        targetId={controller.targetId}
        onSelectTarget={controller.selectTarget}
        providers={controller.providers}
        t3Running={controller.t3Running}
        injectionConnected={controller.injectionConnected}
        loading={controller.loading}
        busyInstanceId={controller.busyInstanceId}
        refreshingAll={controller.refreshingAll}
        restarting={controller.restarting}
        gatewayName={controller.gatewayName}
        privacyModeEnabled={controller.privacyModeEnabled}
        onTogglePrivacyMode={controller.togglePrivacyMode}
        maskAccountText={controller.maskAccountText}
        renderPlanBadge={controller.renderPlanBadge}
        onAdd={(driver) => {
          setModal({ kind: 'add', driver });
          if (driver === 'codex') void controller.loadApiServiceQuota();
        }}
        onOpenCliLogin={onNavigate && (() => onNavigate('codebuddy-cli'))}
        onSetDefault={(instance) => void controller.promoteProviderAccount(instance)}
        onSwitch={(instance) => setModal({ kind: 'switch', instance })}
        onRemove={(instance) => setModal({ kind: 'remove', instance })}
        onConfigureRuntime={(instance) => setModal({ kind: 'runtime', instance })}
        onRetryModels={(instance) => void controller.retryProviderModels(instance)}
        onRefreshAll={() => void controller.handleRefreshAll()}
        onStartOrRestart={() => void controller.handleStartOrRestart()}
      />

      {modal && (
        <T3codeModals
          modal={modal}
          workspace={controller.activeWorkspace}
          gatewayName={controller.gatewayName}
          maskAccountText={controller.maskAccountText}
          renderPlanBadge={controller.renderPlanBadge}
          onClose={() => setModal(null)}
          onAdd={controller.addProviderAccount}
          onSwitch={controller.switchProviderAccount}
          onRemove={controller.removeProviderInstance}
          onNavigate={onNavigate}
        />
      )}
      </>
      )}
    </div>
  );
}
