import { buildCodebuddyAccountPresentation } from '../presentation/platformAccountPresentation';
import { guideUsed } from '../components/account-guide/model';
import { useEffect, useMemo, useState } from 'react';
import { CheckCircle2, Crosshair, X } from 'lucide-react';
import { PlatformOverviewTabsHeader, PlatformOverviewTab } from '../components/platform/PlatformOverviewTabsHeader';
import { CodebuddyCnInstancesContent } from './CodebuddyCnInstancesPage';
import { useCodebuddyCnAccountStore } from '../stores/useCodebuddyCnAccountStore';
import * as codebuddyCnService from '../services/codebuddyCnService';
import * as jetbrainsService from '../services/jetbrainsService';
import {
  CodebuddyAccount,
  type CodebuddyOfficialQuotaResource,
  getCodebuddyAccountDisplayEmail,
  getCodebuddyOfficialQuotaModel,
  getCodebuddyQuotaCategoryGroups,
} from '../types/codebuddy';
import { getCodebuddySuitePlanBadge } from '../presentation/codebuddyPlanBadge';
import { getUsage as getCodebuddyUsage } from '../utils/codebuddy-suite/quota-model';
import { useProviderAccountsPage } from '../hooks/useProviderAccountsPage';
import { useWorkbuddyProbeAutoRecheck } from '../hooks/useWorkbuddyProbeAutoRecheck';
import { CodebuddySuiteAccountsSharedView, type CodebuddySuiteAccountsPlatformConfig } from '../components/codebuddy-suite/CodebuddySuiteAccountsSharedView';
import { CodebuddyQuotaCreditsSummary } from '../components/codebuddy-suite/CodebuddyQuotaCreditsSummary';
import { CodebuddyLaunchDialog } from '../components/codebuddy/CodebuddyLaunchDialog';
import { CodebuddySessionManager } from '../components/codebuddy/CodebuddySessionManager';
import { emitCurrentAccountChanged } from '../utils/accountSyncEvents';
import { formatInjectNotice } from '../utils/codebuddyInjectNotice';
import { compareCurrentAccountFirst } from '../utils/currentAccountSort';
import { WorkbuddyModelProbeModal } from '../components/workbuddy/WorkbuddyModelProbeModal';
import { WorkbuddyProbeNotice } from '../components/workbuddy/WorkbuddyProbeNotice';
import { subscribeWorkbuddyProbeStatus } from '../utils/workbuddyProbeStatus';

const CB_FLOW_NOTICE_COLLAPSED_KEY = 'agtools.codebuddycn.flow_notice_collapsed';

const codebuddyCnWxideOauthService = {
  startLogin: codebuddyCnService.startCodebuddyCnWxideOAuthLogin,
  completeLogin: codebuddyCnService.completeCodebuddyCnWxideOAuthLogin,
  cancelLogin: codebuddyCnService.cancelCodebuddyCnWxideOAuthLogin,
};

function compareQuotaItems(a: CodebuddyOfficialQuotaResource, b: CodebuddyOfficialQuotaResource): number {
  const aAvailable = !!a.unlimited || a.remain > 0;
  const bAvailable = !!b.unlimited || b.remain > 0;
  if (aAvailable !== bAvailable) return aAvailable ? -1 : 1;

  const aExpires = a.expireAt ?? Number.POSITIVE_INFINITY;
  const bExpires = b.expireAt ?? Number.POSITIVE_INFINITY;
  if (aExpires !== bExpires) return aExpires - bExpires;

  return b.remain - a.remain;
}

const codebuddyCnPlatformConfig: CodebuddySuiteAccountsPlatformConfig<CodebuddyAccount> = {
  pageClassName: 'codebuddy-accounts-page',
  quickSettingsType: 'codebuddy_cn',
  presentForComparison: (account, t) => buildCodebuddyAccountPresentation(account, t, true),
  searchPlaceholderKey: 'codebuddyCn.search',
  searchPlaceholderDefault: '搜索 WorkBuddy Code CN 账号...',
  flowNotice: {
    titleKey: 'codebuddyCn.flowNotice.title',
    titleDefault: 'WorkBuddy Code CN 账号管理说明（点击展开/收起）',
    descKey: 'codebuddyCn.flowNotice.desc',
    descDefault: '切换账号需读取 WorkBuddy Code CN 本地认证存储并调用系统凭据服务进行加解密，数据仅在本地处理。',
    permissionKey: 'codebuddyCn.flowNotice.permission',
    permissionDefault: '权限范围：读取 WorkBuddy Code CN 认证数据库 (state.vscdb)，调用系统凭据能力（macOS Keychain / Windows DPAPI / Linux Secret Service）进行解密/回写。',
    networkKey: 'codebuddyCn.flowNotice.network',
    networkDefault: '',
  },
  noAccountsKey: 'codebuddyCn.noAccounts',
  noAccountsDefault: '暂无 WorkBuddy Code CN 账号',
  addAccountTitleKey: 'codebuddyCn.addAccount',
  addAccountTitleDefault: '添加 WorkBuddy Code CN 账号',
  oauthDescKey: 'codebuddyCn.oauthDesc',
  oauthDescDefault: '点击下方按钮将在浏览器中打开 WorkBuddy Code CN 授权页面。',
  oauthFeatureCardClassName: 'codebuddy-oauth-feature-card',
  oauthFeatureTitleKey: 'codebuddy.oauthFeature.oauth.title',
  oauthFeatureTitleDefault: '仅授权 IDE 登录信息',
  oauthFeatureItem1Key: 'codebuddy.oauthFeature.oauth.item1',
  oauthFeatureItem1Default: '在浏览器完成 OAuth 后即可添加账号并用于 IDE 切换。',
  oauthFeatureItem2Key: 'codebuddy.oauthFeature.oauth.item2',
  oauthFeatureItem2Default: '授权完成后会自动刷新资源包配额数据。',
  oauthFeatureItem3Key: 'codebuddy.oauthFeature.oauth.item3',
  oauthFeatureItem3Default: '账号卡片将按资源包展示额度、进度和刷新/到期时间。',
  oauthUrlInputPlaceholderKey: 'codebuddy.oauthUrlInputPlaceholder',
  oauthUrlInputPlaceholderDefault: '可手动输入授权地址',
  oauthWaitingKey: 'codebuddy.oauthWaiting',
  oauthWaitingDefault: '等待授权完成...',
  showDevtoolsOauth: true,
  tokenDescKey: 'codebuddyCn.tokenDesc',
  tokenDescDefault: '粘贴 WorkBuddy Code CN 的 access token：',
  importLocalDescKey: 'codebuddyCn.import.localDesc',
  importLocalDescDefault: '支持从本机 WorkBuddy Code CN 客户端或 JSON 文件导入账号数据。',
  importLocalClientKey: 'codebuddyCn.import.localClient',
  importLocalClientDefault: '从本机 WorkBuddy Code CN 导入',
  accountSync: {
    source: 'WorkBuddy Code CN',
    destination: 'WorkBuddy',
    run: codebuddyCnService.syncCodebuddyCnToWorkbuddy,
    successMessage: (t, count) => t('codebuddyCn.syncSuccess', '成功同步 {{count}} 个账号到 WorkBuddy', { count }),
    failedMessage: (t, error) => t('codebuddyCn.syncFailed', '同步失败: {{error}}', { error }),
  },
  getDisplayEmail: (account) => getCodebuddyAccountDisplayEmail(account),
  getPlanBadge: (account) => getCodebuddySuitePlanBadge('codebuddy_cn', account),
  getUsage: getCodebuddyUsage,
  isAuthExpired: (account) => account.status === 'expired',
  getQuotaGroups: (account, t) => getCodebuddyQuotaCategoryGroups(account, t).map((group) => ({
    ...group,
    items: [...group.items].sort(compareQuotaItems),
  })),
  hasQuotaData: (account) => {
    const model = getCodebuddyOfficialQuotaModel(account);
    return model.resources.length > 0 || model.extra.total > 0 || model.extra.remain > 0 || model.extra.used > 0;
  },
  usagePrefix: 'codebuddy',
  quotaPrefix: 'codebuddy',
  tableUsageClassName: 'codebuddy-table-usage',
};

export function CodebuddyCnAccountsPage() {
  const [activeTab, setActiveTab] = useState<PlatformOverviewTab>('overview');
  const [probeAccountId, setProbeAccountId] = useState<string | null>(null);
  const [probeOpen, setProbeOpen] = useState(false);
  const [probeVersion, setProbeVersion] = useState(0);
  const [launchAccountId, setLaunchAccountId] = useState<string | null>(null);
  const [reauthTarget, setReauthTarget] = useState<CodebuddyAccount | null>(null);
  // 注入结果用内联提示（与页面其他 role="status" 提示同一视觉语言），不用全局浮层。
  const [injectNotice, setInjectNotice] = useState<string | null>(null);

  const store = useCodebuddyCnAccountStore();

  // JetBrains 注入：检测到已装插件的 IDE 才显示注入入口。
  const [hasJetBrainsTarget, setHasJetBrainsTarget] = useState(false);

  useEffect(() => {
    let cancelled = false;
    jetbrainsService
      .jetbrainsListTargets()
      .then((targets) => {
        if (!cancelled) setHasJetBrainsTarget(targets.some((t) => t.pluginInstalled));
      })
      .catch(() => {
        if (!cancelled) setHasJetBrainsTarget(false);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  // 注入到 JetBrains IDE。不关闭 IDE：写盘后提示用户重启 IDE 生效，避免打断工作。
  async function handleInjectToJetBrains(accountId: string): Promise<string> {
    const outcome = await jetbrainsService.injectCodebuddyCnToJetBrains(accountId);
    const notice = formatInjectNotice(outcome, page.t);
    setInjectNotice(notice);
    return notice;
  }

  // 注入到 VS Code CodeBuddy 插件（与 CN 桌面 IDE 启动流分离）。
  // 不关闭 VS Code：写盘后由提示引导用户完全退出再启动（Reload Window 实测无效）。
  async function handleInjectToVSCodeExt(accountId: string): Promise<string> {
    const outcome = await codebuddyCnService.injectCodebuddyCnToVSCodeExt(accountId);
    const notice = formatInjectNotice(outcome, page.t);
    setInjectNotice(notice);
    return notice;
  }

  // 注入到 CodeBuddy CLI（cbc）：写全局登录态文件，本机所有 cbc 进程共用。
  async function handleInjectToCli(accountId: string): Promise<string> {
    const outcome = await codebuddyCnService.injectCodebuddyCnToCli(accountId);
    const notice = formatInjectNotice(outcome, page.t);
    setInjectNotice(notice);
    return notice;
  }

  // 探测结果变化时刷新卡片上的受限标识
  useEffect(() => subscribeWorkbuddyProbeStatus(() => setProbeVersion((v) => v + 1)), []);

  // 恢复时间过后自动复测：确认恢复则在卡片提示后标注「已恢复」（CN 与 WorkBuddy 额度共享、同一套逻辑）
  useWorkbuddyProbeAutoRecheck(store.accounts, 'codebuddy_cn');

  const page = useProviderAccountsPage<CodebuddyAccount>({
    platformKey: 'CodeBuddy CN',
    oauthLogPrefix: 'CodebuddyCnOAuth',
    flowNoticeCollapsedKey: CB_FLOW_NOTICE_COLLAPSED_KEY,
    exportFilePrefix: 'codebuddy_cn_accounts',
    oauthTabKeys: ['oauth'],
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
      startLogin: codebuddyCnService.startCodebuddyCnOAuthLogin,
      completeLogin: (loginId) =>
        codebuddyCnService.completeCodebuddyCnOAuthLogin(loginId, reauthTarget?.id),
      cancelLogin: codebuddyCnService.cancelCodebuddyCnOAuthLogin,
    },
    secondaryOauth: codebuddyCnWxideOauthService,
    dataService: {
      importFromJson: codebuddyCnService.importCodebuddyCnFromJson,
      importFromLocal: codebuddyCnService.importCodebuddyCnFromLocal,
      addWithToken: codebuddyCnService.addCodebuddyCnAccountWithToken,
      exportAccounts: codebuddyCnService.exportCodebuddyCnAccounts,
      injectToVSCode: codebuddyCnService.injectCodebuddyCnToVSCode,
      openWebview: codebuddyCnService.openCodebuddyCnWebview,
    },
    getDisplayEmail: (account) => getCodebuddyAccountDisplayEmail(account),
    isAccountAuthExpired: (accountId) => useCodebuddyCnAccountStore.getState().accounts.some(
      (account) => account.id === accountId && account.status === 'expired',
    ),
  });

  useEffect(() => {
    if (!page.showAddModal) setReauthTarget(null);
  }, [page.showAddModal]);

  const launchAccount = store.accounts.find((account) => account.id === launchAccountId);
  const launchPlan = launchAccount && getCodebuddySuitePlanBadge('codebuddy_cn', launchAccount);

  async function launchDesktop(accountId: string) {
    try {
      await codebuddyCnService.injectCodebuddyCnToVSCode(accountId, true, true);
      store.setCurrentAccountId(accountId);
      void emitCurrentAccountChanged({ platformId: 'codebuddy_cn', accountId, reason: 'switch' });
    } finally {
      void store.fetchAccounts();
    }
  }

  const accountsForInstances = useMemo(
    () =>
      [...store.accounts].sort((a, b) => {
        const currentFirstDiff = compareCurrentAccountFirst(a.id, b.id, store.currentAccountId);
        if (currentFirstDiff !== 0) {
          return currentFirstDiff;
        }
        const diff = b.created_at - a.created_at;
        return page.sortDirection === 'desc' ? diff : -diff;
      }),
    [page.sortDirection, store.accounts, store.currentAccountId],
  );

  const platformConfig = useMemo<
    CodebuddySuiteAccountsPlatformConfig<CodebuddyAccount>
  >(
    () => ({
      ...codebuddyCnPlatformConfig,
      allowOauthRestartOnError: !!reauthTarget,
      reauthorizingAccount: reauthTarget,
      onReauthorize: (account) => {
        page.setMessage(null);
        setReauthTarget(account);
        page.openAddModal('oauth');
      },
      // 与 WorkBuddy 一致：用「总剩余额度 + 分组明细」的新版概览替换平铺资源包列表
      renderQuotaSummary: (account, variant) => {
        const groups = getCodebuddyQuotaCategoryGroups(
          account,
          page.t as (key: string, defaultValue?: string) => string,
        );
        return groups.some((group) => group.visible) ? (
          <CodebuddyQuotaCreditsSummary groups={groups} table={variant === 'table'} />
        ) : null;
      },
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
      renderCardNotice: (account) => <WorkbuddyProbeNotice accountId={account.id} />,
    }),
    [page.t, page.setMessage, page.openAddModal, probeVersion, reauthTarget],
  );

  return (
    <div className={`ghcp-accounts-page ${codebuddyCnPlatformConfig.pageClassName}`}>
      <PlatformOverviewTabsHeader
        platform="codebuddy_cn"
        active={activeTab}
        onTabChange={setActiveTab}
      />
      {injectNotice && (
        <div className="inject-result-notice" role="status">
          <CheckCircle2 size={14} aria-hidden="true" />
          <span className="inject-result-notice-text">{injectNotice}</span>
          <button
            type="button"
            className="inject-result-notice-close"
            aria-label={page.t('common.close', '关闭')}
            onClick={() => setInjectNotice(null)}
          >
            <X size={14} />
          </button>
        </div>
      )}
      {activeTab === 'instances' ? (
        <CodebuddyCnInstancesContent accountsForSelect={accountsForInstances} />
      ) : activeTab === 'sessions' ? (
        <CodebuddySessionManager platform="cn" accounts={store.accounts as any} />
      ) : (
        <CodebuddySuiteAccountsSharedView
          accounts={store.accounts}
          loading={store.loading}
          page={page}
          platformConfig={platformConfig}
          onLaunchAccount={(account) => setLaunchAccountId(account.id)}
          onRefreshAccounts={() => { store.fetchAccounts(); }}
        />

      )}
      {(probeOpen || probeAccountId) && (
        <WorkbuddyModelProbeModal
          mask={page.maskAccountText}
          platform="codebuddy_cn"
          accounts={store.accounts}
          currentAccountId={store.currentAccountId}
          selectedAccountIds={Array.from(page.selected)}
          lockedAccountId={probeAccountId}
          onClose={() => { setProbeOpen(false); setProbeAccountId(null); }}
        />
      )}
      {launchAccount && launchPlan && (
        <CodebuddyLaunchDialog
          key={launchAccount.id}
          account={{ region: 'china', accountId: launchAccount.id }}
          accountLabel={page.maskAccountText(getCodebuddyAccountDisplayEmail(launchAccount))}
          plan={launchPlan.label}
          planClass={launchPlan.className}
          onLaunchDesktop={() => launchDesktop(launchAccount.id)}
          onInjectVscodeExt={() => handleInjectToVSCodeExt(launchAccount.id)}
          onInjectJetBrains={hasJetBrainsTarget ? () => handleInjectToJetBrains(launchAccount.id) : undefined}
          onInjectCli={() => handleInjectToCli(launchAccount.id)}
          onClose={(launched) => {
            if (launched) guideUsed('codebuddy_cn', launchAccount.id);
            setLaunchAccountId(null);
          }}
        />
      )}
    </div>
  );
}
