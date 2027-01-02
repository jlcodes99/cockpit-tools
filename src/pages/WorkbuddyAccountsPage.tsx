import { buildWorkbuddyAccountPresentation } from '../presentation/platformAccountPresentation';
import { guideUsed } from '../components/account-guide/model';
import { useEffect, useMemo, useState } from 'react';
import { ChevronRight, Crosshair, Sparkles } from 'lucide-react';
import { PlatformOverviewTabsHeader, PlatformOverviewTab } from '../components/platform/PlatformOverviewTabsHeader';
import { WorkbuddyInstancesContent } from './WorkbuddyInstancesPage';
import { useWorkbuddyAccountStore } from '../stores/useWorkbuddyAccountStore';
import { isWorkbuddyAuthError, workbuddyNeedsReauthorization } from '../utils/workbuddyAuth';
import * as workbuddyService from '../services/workbuddyService';
import { syncWorkbuddyToCodebuddyCn } from '../services/codebuddyCnService';
import {
  WorkbuddyAccount,
  getWorkbuddyAccountDisplayEmail,
  getWorkbuddyUsage,
  getWorkbuddyQuotaCategoryGroups,
} from '../types/workbuddy';
import { getCodebuddySuitePlanBadge } from '../presentation/codebuddyPlanBadge';
import { useProviderAccountsPage } from '../hooks/useProviderAccountsPage';
import { useWorkbuddyProbeAutoRecheck } from '../hooks/useWorkbuddyProbeAutoRecheck';
import { WorkbuddyCheckinModal } from '../components/codebuddy-suite/CodebuddySuiteCheckinModal';
import { CodebuddySessionManager } from '../components/codebuddy/CodebuddySessionManager';
import { CodebuddySuiteAccountsSharedView, type CodebuddySuiteAccountsPlatformConfig } from '../components/codebuddy-suite/CodebuddySuiteAccountsSharedView';
import { useWorkbuddySort, workbuddyDefaultSort } from '../components/workbuddy/WorkbuddyAccountSort';
import { WorkbuddyCreditsDialog, WorkbuddyCreditsSummary } from '../components/codebuddy-suite/WorkbuddyCredits';
import { getWorkbuddyCredits, getWorkbuddyExpiringCredits, hasWorkbuddyExpiringCredits } from '../utils/workbuddyCredits';
import {
  subscribeWorkbuddyProbeStatus,
} from '../utils/workbuddyProbeStatus';
import {
  refreshWorkbuddyLogLimits,
  subscribeWorkbuddyLogLimits,
} from '../utils/workbuddyLogLimits';
import { WorkbuddyProbeNotice } from '../components/workbuddy/WorkbuddyProbeNotice';
import { WorkbuddyCliCreditSummary } from '../components/workbuddy/WorkbuddyCliCreditSummary';
import { useWorkbuddyCliCredits } from '../hooks/useWorkbuddyCliCredits';
import { WorkbuddyModelProbeModal } from '../components/workbuddy/WorkbuddyModelProbeModal';
import { CodexPlatformLaunch } from '../components/codex/CodexPlatformLaunch';

const WORKBUDDY_FLOW_NOTICE_COLLAPSED_KEY = 'agtools.workbuddy.flow_notice_collapsed';

/** 受限提示里的短时间格式：MM/DD HH:mm */


const workbuddyPlatformConfig: CodebuddySuiteAccountsPlatformConfig<WorkbuddyAccount> = {
  pageClassName: 'workbuddy-accounts-page',
  quickSettingsType: 'workbuddy',
  presentForComparison: buildWorkbuddyAccountPresentation,
  searchPlaceholderKey: 'workbuddy.search',
  searchPlaceholderDefault: '搜索 WorkBuddy 账号...',
  flowNotice: {
    titleKey: 'workbuddy.flowNotice.title',
    titleDefault: 'WorkBuddy 账号管理说明（点击展开/收起）',
    descKey: 'workbuddy.flowNotice.desc',
    descDefault: '',
    permissionKey: 'workbuddy.flowNotice.permission',
    permissionDefault: '',
    networkKey: 'workbuddy.flowNotice.network',
    networkDefault: 'OAuth 登录和 Token 刷新会请求 WorkBuddy 服务。积分余额与明细查询使用账号 Token 请求 WorkBuddy 计费服务。本地登录文件和系统密钥保留在本机。',
  },
  noAccountsKey: 'workbuddy.noAccounts',
  noAccountsDefault: '暂无 WorkBuddy 账号',
  addAccountTitleKey: 'workbuddy.addAccount',
  addAccountTitleDefault: '添加 WorkBuddy 账号',
  oauthDescKey: 'workbuddy.oauthDesc',
  oauthDescDefault: '点击下方按钮将在浏览器中打开 WorkBuddy 授权页面。',
  oauthFeatureCardClassName: 'workbuddy-oauth-feature-card',
  oauthFeatureTitleKey: 'workbuddy.oauthFeature.oauth.title',
  oauthFeatureTitleDefault: '仅授权 IDE 登录信息',
  oauthFeatureItem1Key: 'workbuddy.oauthFeature.oauth.item1',
  oauthFeatureItem1Default: '在浏览器完成 OAuth 后即可添加账号并用于 IDE 切换。',
  oauthFeatureItem2Key: 'workbuddy.oauthFeature.oauth.item2',
  oauthFeatureItem2Default: '授权完成后会自动查询积分余额。',
  oauthFeatureItem3Key: 'workbuddy.oauthFeature.oauth.item3',
  oauthFeatureItem3Default: '账号卡片展示积分概览，可打开「积分明细」查看积分记录和到期时间。',
  oauthUrlInputPlaceholderKey: 'workbuddy.oauthUrlInputPlaceholder',
  oauthUrlInputPlaceholderDefault: '可手动输入授权地址',
  oauthWaitingKey: 'workbuddy.oauthWaiting',
  oauthWaitingDefault: '等待授权完成...',
  tokenDescKey: 'workbuddy.tokenDesc',
  tokenDescDefault: '粘贴 WorkBuddy 的 access token：',
  importLocalDescKey: 'workbuddy.import.localDesc',
  importLocalDescDefault: '支持从本机 WorkBuddy 客户端或 JSON 文件导入账号数据。',
  importLocalClientKey: 'workbuddy.import.localClient',
  importLocalClientDefault: '从本机 WorkBuddy 导入',
  accountSync: {
    source: 'WorkBuddy',
    destination: 'WorkBuddy Code CN',
    run: syncWorkbuddyToCodebuddyCn,
    successMessage: (t, count) => t('common.shared.token.importSuccessMsg', '成功导入 {{count}} 个账号', { count }),
    failedMessage: (t, error) => t('common.shared.token.importFailedMsg', '导入失败: {{error}}', { error }),
  },
  getDisplayEmail: (account) => getWorkbuddyAccountDisplayEmail(account),
  getPlanBadge: (account) => getCodebuddySuitePlanBadge('workbuddy', account),
  getUsage: getWorkbuddyUsage,
  isAuthExpired: workbuddyNeedsReauthorization,
  getQuotaGroups: (account, t) => getWorkbuddyQuotaCategoryGroups(account, t),
  hasQuotaData: (_account, groups) => groups.some((g) => g.items.length > 0),
  usagePrefix: 'workbuddy',
  quotaPrefix: 'workbuddy',
  tableUsageClassName: 'workbuddy-table-usage',
  CheckinModal: WorkbuddyCheckinModal,
};

export function WorkbuddyAccountsPage({ onOpenCliLogin }: { onOpenCliLogin: () => void }) {
  const [activeTab, setActiveTab] = useState<PlatformOverviewTab>('overview');
  const [reauthTarget, setReauthTarget] = useState<WorkbuddyAccount | null>(null);
  const [creditAccountId, setCreditAccountId] = useState<string | null>(null);
  const [launchAccountId, setLaunchAccountId] = useState<string | null>(null);
  const [probeAccountId, setProbeAccountId] = useState<string | null>(null);
  const [probeOpen, setProbeOpen] = useState(false);
  const [probeVersion, setProbeVersion] = useState(0);
  const store = useWorkbuddyAccountStore();
  const { lookup: cliCredits, refresh: refreshCliCredits } = useWorkbuddyCliCredits();

  // 探测结果或客户端日志限流变化时刷新卡片上的受限标识
  useEffect(() => {
    const bump = () => setProbeVersion((v) => v + 1);
    const unsubProbe = subscribeWorkbuddyProbeStatus(bump);
    const unsubLog = subscribeWorkbuddyLogLimits(bump);
    void refreshWorkbuddyLogLimits();
    return () => {
      unsubProbe();
      unsubLog();
    };
  }, []);

  // 恢复时间过后自动复测：确认恢复则在卡片提示后标注「已恢复」
  useWorkbuddyProbeAutoRecheck(store.accounts);

  const page = useProviderAccountsPage<WorkbuddyAccount>({
    platformKey: 'WorkBuddy',
    defaultSortBy: workbuddyDefaultSort(),
    oauthLogPrefix: 'WorkbuddyOAuth',
    flowNoticeCollapsedKey: WORKBUDDY_FLOW_NOTICE_COLLAPSED_KEY,
    exportFilePrefix: 'workbuddy_accounts',
    oauthTabKeys: ['oauth'],
    isAuthExpiredError: isWorkbuddyAuthError,
    store: {
      accounts: store.accounts,
      currentAccountId: store.currentAccountId,
      loading: store.loading,
      error: store.error,
      fetchAccounts: store.fetchAccounts,
      fetchCurrentAccountId: store.fetchCurrentAccountId,
      deleteAccounts: store.deleteAccounts,
      refreshToken: store.refreshToken,
      refreshAllTokens: store.refreshAllTokens,
      setCurrentAccountId: store.setCurrentAccountId,
      updateAccountTags: store.updateAccountTags,
    },
    oauthService: {
      startLogin: workbuddyService.startWorkbuddyOAuthLogin,
      completeLogin: (loginId) => workbuddyService.completeWorkbuddyOAuthLogin(loginId, reauthTarget?.id),
      cancelLogin: workbuddyService.cancelWorkbuddyOAuthLogin,
    },
    dataService: {
      importFromJson: workbuddyService.importWorkbuddyFromJson,
      importFromLocal: workbuddyService.importWorkbuddyFromLocal,
      addWithToken: workbuddyService.addWorkbuddyAccountWithToken,
      exportAccounts: workbuddyService.exportWorkbuddyAccounts,
      injectToVSCode: workbuddyService.injectWorkbuddyToVSCode,
      openWebview: workbuddyService.openWorkbuddyWebview,
    },
    getDisplayEmail: (account) => getWorkbuddyAccountDisplayEmail(account),
  });

  useEffect(() => {
    if (!page.showAddModal) setReauthTarget(null);
  }, [page.showAddModal]);

  const sorting = useWorkbuddySort(page, store.accounts, store.currentAccountId);

  const platformConfig = useMemo<CodebuddySuiteAccountsPlatformConfig<WorkbuddyAccount>>(() => ({
    ...workbuddyPlatformConfig,
    allowOauthRestartOnError: !!reauthTarget,
    reauthorizingAccount: reauthTarget,
    onReauthorize: (account) => {
      page.setMessage(null);
      setReauthTarget(account);
      page.openAddModal('oauth');
    },
    getQuotaSourceLabel: account => !account.enterprise_id && cliCredits('workbuddy-oauth:' + account.id)
      ? page.t('codex.apiService.workbuddyCli.desktop') : undefined,
    renderQuotaSummary: (account, variant) => {
      if (account.enterprise_id) return null;
      const credits = getWorkbuddyCredits(account);
      const desktop = credits.left == null ? null : (
        <WorkbuddyCreditsSummary
          credits={credits}
          account={account}
          table={variant === 'table'}
          onDetails={() => setCreditAccountId(account.id)}
        />
      );
      const memberId = 'workbuddy-oauth:' + account.id;
      const cli = cliCredits(memberId);
      if (!cli) return desktop;
      return (
        <>
          <WorkbuddyCliCreditSummary credits={cli} compact={variant === 'table'}
            onRefresh={() => void refreshCliCredits(memberId, cli)} />
          {desktop ? (
            <details className="wb-cli-desktop-credits">
              <summary>{page.t('codex.apiService.workbuddyCli.desktop')} · {page.t('workbuddy.credits.overview')}</summary>
              {desktop}
            </details>
          ) : (
            <button type="button" className="btn btn-sm workbuddy-credit-link" onClick={() => setCreditAccountId(account.id)}>
              {page.t('codex.apiService.workbuddyCli.desktop')} · {page.t('workbuddy.credits.details')} <ChevronRight size={13} aria-hidden="true" />
            </button>
          )}
        </>
      );
    },
    renderQuotaAction: (account) => account.enterprise_id ? null : (
      <button type="button" className="btn btn-sm workbuddy-credit-link" onClick={() => setCreditAccountId(account.id)}>
        {page.t('workbuddy.credits.details')} <ChevronRight size={13} aria-hidden="true" />
      </button>
    ),
    // 每张卡片操作栏里的探测入口：点一下直接带上该账号打开探测弹窗
    onBatchProbe: () => { setProbeAccountId(null); setProbeOpen(true); },
    renderCardActionExtra: (account) => (
      <button data-quick="probe"
        type="button"
        className="card-action-btn"
        onClick={() => { setProbeOpen(false); setProbeAccountId(account.id); }}
        title={page.t('workbuddy.modelProbe.title')}
        aria-label={page.t('workbuddy.modelProbe.title')}
        aria-haspopup="dialog"
      >
        <Crosshair size={14} />
      </button>
    ),
    // 卡片底部「包含即将到期的积分」提示（24h 内已由右上角精确徽章展示时避免重复）
    renderCardFooterHint: (account) => {
      if (
        account.enterprise_id ||
        cliCredits('workbuddy-oauth:' + account.id) ||
        !hasWorkbuddyExpiringCredits(account) ||
        getWorkbuddyExpiringCredits(account).total > 0
      ) {
        return null;
      }
      return (
        <button
          type="button"
          className="workbuddy-credit-expiring-hint"
          onClick={() => setCreditAccountId(account.id)}
          title={page.t('workbuddy.credits.expiringHintTitle', '查看即将到期的积分明细')}
        >
          <Sparkles size={12} aria-hidden="true" />
          {page.t('workbuddy.credits.expiring', '包含即将到期的积分')}
        </button>
      );
    },
    // 卡片内的模型受限标识（切号前一眼确认）：可点 × 关闭
    renderCardNotice: (account) => <WorkbuddyProbeNotice accountId={account.id} />,
  }), [page.openAddModal, page.setMessage, page.t, probeVersion, reauthTarget, cliCredits, refreshCliCredits]);
  const creditAccount = store.accounts.find((account) => account.id === creditAccountId);
  const launchAccount = store.accounts.find((account) => account.id === launchAccountId);
  const launchPlan = launchAccount && getCodebuddySuitePlanBadge('workbuddy', launchAccount);

  return (
    <div className={`ghcp-accounts-page ${workbuddyPlatformConfig.pageClassName}`}>
      <PlatformOverviewTabsHeader
        platform="workbuddy"
        active={activeTab}
        onTabChange={setActiveTab}
      />
      {activeTab === 'sessions' ? (
        <CodebuddySessionManager platform="workbuddy" accounts={store.accounts as any} />
      ) : activeTab === 'instances' ? (
        <WorkbuddyInstancesContent accountsForSelect={sorting.accounts} />
      ) : (
        <CodebuddySuiteAccountsSharedView
          accounts={store.accounts}
          sorting={sorting}
          loading={store.loading}
          page={page}
          platformConfig={platformConfig}
          onLaunchAccount={(account) => setLaunchAccountId(account.id)}
          onRefreshAccounts={() => {
            store.fetchAccounts();
            void refreshWorkbuddyLogLimits(true);
          }}
        />

      )}
      {sorting.dialog}
      {creditAccount && (
        <WorkbuddyCreditsDialog
          key={creditAccount.id}
          account={creditAccount}
          accountLabel={page.maskAccountText(getWorkbuddyAccountDisplayEmail(creditAccount))}
          onClose={() => setCreditAccountId(null)}
        />
      )}
      {launchAccount && (
        <CodexPlatformLaunch key={launchAccount.id} platform="workbuddy"
          accountId={launchAccount.id}
          accountLabel={page.maskAccountText(getWorkbuddyAccountDisplayEmail(launchAccount))}
          maskAccountText={page.maskAccountText}
          badge={launchPlan && <span className={`tier-badge account-picker-plan ${launchPlan.className}`}>{launchPlan.label}</span>}
          onOpenCliLogin={onOpenCliLogin}
          onLaunchOriginal={async () => {
            await store.switchAccount(launchAccount.id);
            guideUsed('workbuddy', launchAccount.id);
          }}
          onClose={() => setLaunchAccountId(null)}
        />
      )}
      {(probeOpen || probeAccountId) && (
        <WorkbuddyModelProbeModal
          mask={page.maskAccountText}
          accounts={store.accounts}
          currentAccountId={store.currentAccountId}
          selectedAccountIds={Array.from(page.selected)}
          lockedAccountId={probeAccountId}
          onClose={() => { setProbeOpen(false); setProbeAccountId(null); }}
        />
      )}
    </div>
  );
}
