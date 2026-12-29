import { useId, useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import {
  ArrowLeftRight, ArrowUpRight, ChevronDown, ChevronRight, ChevronUp, CircleAlert, Database,
  FolderPlus, LoaderCircle, PanelTopClose, Play, Power, RefreshCw, Server, Shield,
  Terminal, Waypoints, X,
} from 'lucide-react';
import type { CodexLocalAccessState } from '../../types/codexLocalAccess';
import { CODEX_LOCAL_ACCESS_STATUS_KEYS, resolveCodexLocalAccessRuntimeStatus } from '../../utils/codexLocalAccessStatus';
import { getSnapshotPlanBadge, platformPlanBadgeClasses } from '../../presentation/platformPlanBadge';
import { resolveCodexHealthIssueDisplayName } from '../../utils/codexAccountDisplayName';
import { getCodexServiceAccountDisplay } from '../../utils/chatgptPlanOverview';
import { requestCodexAccountProxy } from '../../utils/codexAccountProxy';
import { apiServiceProxyAccount } from '../../services/codexProxyTargetService';
import { QuickActions } from '../quick-actions/QuickActions';
import { ResponsiveDisclosure } from '../ResponsiveDisclosure';
import { CodexAccountPlanBadge } from './CodexAccountPlanBadge';
import { CodexServiceGuide } from './CodexServiceGuide';
import type { AccountPoolHealthSummary, PoolMember, PoolMemberState } from './codexLocalAccessModalModel';
import './CodexServiceBar.css';
import './CodexServiceCard.css';

interface Props {
  card?: boolean;
  classic?: boolean;
  active: boolean;
  guided: boolean;
  state: CodexLocalAccessState | null;
  failed: boolean;
  retry: () => void;
  current: boolean;
  expanded: boolean;
  expand: (value: boolean) => void;
  busy: boolean;
  starting: boolean;
  cliBusy: boolean;
  summary: AccountPoolHealthSummary;
  members: PoolMember[];
  mask: (value: string) => string;
  imported: number | null;
  dismissImport: () => void;
  launch: () => void;
  cli: () => void;
  toggle: () => void;
  manage: () => void;
  add: () => void;
  refresh: () => void;
  panel: () => void;
  diagnostics: () => void;
  gateways: { total: number; issues: number };
  openGateways: () => void;
  hide: () => void;
  children?: ReactNode;
}

const labels = {
  available: 'codex.localAccess.healthAvailable',
  abnormal: 'common.codexUsage.issues',
  cooldown: 'workspaceUi.serviceCooldown',
  paused: 'codex.localAccess.accountPoolHealth.paused',
  unconfirmed: 'common.codexUsage.contextWindowPending',
  quotaLimited: 'codex.localAccess.accountPoolHealth.dialog.quota',
} as const;
const states = Object.keys(labels) as PoolMemberState[];
type Filter = 'all' | PoolMemberState;

function PoolAccounts({ card, filter, members, mask, select, diagnostics, add, close, busy }: Pick<Props,
  'card' | 'members' | 'mask' | 'diagnostics' | 'add' | 'busy'> & {
    filter: Filter; select: (value: Filter) => void; close: () => void;
}) {
  const { t } = useTranslation();
  const [limit, setLimit] = useState(24);
  const matching = filter === 'all' ? members : members.filter(item => item.state === filter);
  const counts = new Map<PoolMemberState, number>();
  if (!card) {
    for (const item of members) counts.set(item.state, (counts.get(item.state) ?? 0) + 1);
  }
  const tab = (state: Filter, count: number) => (
    <button type="button" key={state} className="workspace-plain-btn" aria-pressed={state === filter}
      onClick={() => select(state)}>
      {t(state === 'all' ? 'accounts.filters.all' : labels[state])} {count}
    </button>
  );
  return (
    <section className="codex-shelf-members" aria-label={t('workspaceUi.serviceAccounts')}>
      {!card && <div className="codex-shelf-member-actions">
        {tab('all', members.length)}
        {states.map(state => counts.has(state) || state === filter ? tab(state, counts.get(state) ?? 0) : null)}
        <button type="button" className="workspace-icon-btn" onClick={close} aria-label={t('common.close')}>
          <X size={16} />
        </button>
      </div>}
      <div className="codex-shelf-member-list">
        {matching.slice(0, limit).map(({ sourceId, account, health, state }) => {
          const identity = account && getCodexServiceAccountDisplay(account);
          const name = mask(resolveCodexHealthIssueDisplayName(identity?.account_name, identity?.email,
            health?.email, sourceId, identity, t('common.apiKeyAccount')));
          const unknown = !account && getSnapshotPlanBadge('codex', sourceId, null, t);
          return (
            <div className="codex-shelf-member" key={sourceId}>
              <span className="workspace-truncate" title={name}>{name}</span>
              {account && <CodexAccountPlanBadge account={account} />}
              {unknown && <span className={platformPlanBadgeClasses('codex', unknown.className)}>{unknown.label}</span>}
              <span data-state={state}>{t(labels[state])}</span>
            </div>
          );
        })}
        {matching.length === 0 && <span>{t('workspaceUi.noMatches')}</span>}
        {matching.length > limit && <button type="button" className="workspace-plain-btn" onClick={() => setLimit(limit + 24)}>
          {t('common.codexUsage.more')}
        </button>}
      </div>
      <div className="codex-shelf-member-actions">
        {!card && <button type="button" className="workspace-plain-btn" onClick={add} disabled={busy}>
          <FolderPlus size={14} />{t('common.shared.addAccount')}
        </button>}
        <button type="button" className="workspace-plain-btn" onClick={diagnostics}>
          <CircleAlert size={14} />{t('codex.localAccess.accountPoolHealth.openDetails')}
        </button>
        {card && <button type="button" className="workspace-plain-btn" onClick={close}>
          {t('common.collapse')}<ChevronUp size={14} />
        </button>}
      </div>
    </section>
  );
}

export function CodexServiceBar(props: Props) {
  const { t } = useTranslation();
  const { active, current, expanded, state, failed, summary, members, busy, gateways } = props;
  const [filter, setFilter] = useState<Filter | null>(null);
  const detailsId = useId();
  const collection = state?.collection;
  const service = t('codex.localAccess.title');
  const tone = failed ? 'failed' : !state ? 'loading' : !collection ? 'unconfigured'
    : resolveCodexLocalAccessRuntimeStatus(collection, state);
  const status = t(tone === 'failed' ? 'common.unknown' : tone === 'loading' ? 'common.loading'
    : tone === 'unconfigured' ? 'codex.localAccess.statusUnconfigured' : CODEX_LOCAL_ACCESS_STATUS_KEYS[tone]);
  const switching = tone === 'running' && !current;
  const changeDetails = () => { setFilter(null); props.expand(!expanded); };
  const choose = (value: Filter) => setFilter(previous => previous === value ? null : value);
  const detailsLabel = t(expanded ? 'codex.localAccess.collapseDetails' : 'codex.localAccess.expandDetails');
  const unavailable = busy || !collection;
  const setup = tone === 'unconfigured';
  const actionText = t(setup ? 'common.shared.addAccount' : switching ? 'codex.switch' : 'instances.actions.start');
  const actionTitle = setup ? actionText : t(switching ? 'codex.apiService.useInCodex' : 'codex.localAccess.activateAction');
  const gatewayName = t('codex.instanceGateways.entry');
  const warning = t('codex.instanceGateways.issueCount', { count: gateways.issues });
  const paused = summary.total - summary.available - summary.cooldown - summary.abnormal - summary.unconfirmed - summary.quotaLimited;
  const metric = (key: Filter, label: string, count: number) => (
    <button type="button" className="workspace-plain-btn codex-shelf-count" key={key} data-state={key}
      title={label + ' ' + count} aria-label={label + ' ' + count} aria-pressed={filter === key} onClick={() => choose(key)}>
      <span>{label}</span><strong>{count}</strong>
    </button>
  );
  const item = (id: string, Icon: typeof Play, text: string, onClick: () => void, disabled = false, danger = false) => (
    <button type="button" data-quick={id} data-quick-menu={danger || id === 'toggle'} data-quick-alternate={id === 'toggle' || id === 'cli'} className="workspace-plain-btn codex-shelf-choice" data-danger={danger || undefined}
      title={text} onClick={onClick} disabled={disabled}>
      <Icon size={15} /><span>{text}</span>
    </button>
  );
  const toggleService = collection && item('toggle', Power,
    t(collection.enabled ? 'codex.localAccess.disableService' : 'workspaceUi.serviceOnly'),
    props.toggle, unavailable, !!collection.enabled);
  const launchCli = collection && item('cli', Terminal, t('common.cliQuickLaunch'), props.cli, unavailable || props.cliBusy);
  const launchActions = (
    <div className="codex-shelf-split">
      <button type="button" className="btn btn-primary codex-shelf-primary" onClick={setup ? props.add : props.launch}
        disabled={busy || (!setup && !collection)} title={actionTitle} aria-label={actionTitle}>
        {props.starting ? <LoaderCircle size={15} className="spin" /> :
          setup ? <FolderPlus size={15} /> : switching ? <ArrowLeftRight size={15} /> : <Play size={15} />}
        <span className="workspace-truncate">{actionText}</span>
      </button>
      {collection && <ResponsiveDisclosure variant="row" label={t('workspaceUi.serviceLaunchOptions')} icon={<ChevronDown size={15} />}>
        {item('use', Play, t('workspaceUi.serviceUse'), props.launch, unavailable)}
        {toggleService}
        {launchCli}
      </ResponsiveDisclosure>}
    </div>
  );
  const shortcuts = (
    <QuickActions variant="service" scope="codex.service.bar" priority={['add', 'refresh', 'panel', 'cli']}>
      {!setup && (
        <button type="button" data-quick="add" data-quick-text className="workspace-plain-btn codex-shelf-add" onClick={props.add}
          disabled={busy} title={t('common.shared.addAccount')} aria-label={t('common.shared.addAccount')}>
          <FolderPlus size={15} /><span className="workspace-truncate">{t('common.shared.addAccount')}</span>
        </button>
      )}
      <button type="button" data-quick="manage" data-quick-menu className="workspace-plain-btn codex-shelf-choice" onClick={props.manage}
        title={t('codex.apiService.openPage')}>
        <ArrowUpRight size={15} /><span>{t('accounts.groups.manage')}</span>
      </button>
      {item('refresh', RefreshCw, t('common.shared.refreshQuota'), props.refresh, unavailable)}
      {item('panel', Database, t('codex.localAccess.dashboardAction'), props.panel, busy)}
      {item('gateways', Waypoints, [gatewayName, gateways.total || '', gateways.issues ? warning : ''].filter(Boolean).join(' · '),
        props.openGateways)}
      {item('proxy', Shield, t('codex.proxy.management'), () => requestCodexAccountProxy(apiServiceProxyAccount(service).id))}
      {launchCli}
      {toggleService}
      {item('hide', PanelTopClose, t('workspaceUi.serviceHide'), props.hide, busy, true)}
    </QuickActions>
  );
  if (props.card) {
    const classicAction = (Icon: typeof Play, label: string, click: () => void, disabled = busy) =>
      <button type="button" className="card-action-btn" onClick={click} title={label} aria-label={label} disabled={disabled}>
        <Icon size={15} />
      </button>;
    return (
      <section className={'codex-shelf codex-service-card codex-account-card' + (current ? ' current' : '')}
        aria-label={service} data-current={current || undefined}>
        <header className="codex-service-card-title">
          <strong title={service}>{service}</strong>
          <button type="button" className="workspace-plain-btn codex-service-gateway"
            title={gateways.issues ? warning : gatewayName} onClick={props.openGateways}>
            <Waypoints size={14} />
            <span className="workspace-truncate">{gateways.total ? t('codex.instanceGateways.entryCount', { count: gateways.total }) : gatewayName}</span>
            {gateways.issues > 0 && <CircleAlert className="codex-shelf-warning" size={14} />}
          </button>
          {current && <span className="current-tag">{t('codex.current')}</span>}
          <span className="codex-shelf-state" data-state={tone} title={status} role="status">
            <i aria-hidden /><span className="workspace-truncate">{status}</span>
          </span>
          {props.classic && <button type="button" className="workspace-icon-btn" onClick={props.hide}
            title={t('codex.localAccess.hideEntryAction')} aria-label={t('codex.localAccess.hideEntryAction')} disabled={busy}><X size={15} /></button>}
        </header>
        {failed && <button type="button" className="btn btn-secondary btn-sm" onClick={props.retry} title={t('common.retry')}>
          <RefreshCw size={15} />{t('common.retry')}
        </button>}
        {props.imported !== null && <CodexServiceGuide active={active && props.guided} expanded expand={props.manage}
          imported={props.imported} action={actionText} dismissImport={props.dismissImport} />}
        {collection && summary.total > 0 && (
          <div className="codex-service-card-health">
            {props.classic
              ? <button type="button" className="workspace-plain-btn" onClick={props.diagnostics}>
                  <span>{t('codex.localAccess.accountPoolHealth.title')}</span>
                  <strong>{summary.available === summary.total
                    ? t('codex.localAccess.accountPoolHealth.allAvailable', { count: summary.total })
                    : t('codex.localAccess.accountPoolHealth.availableRatio', { ...summary })}</strong>
                </button>
              : <>
                  {metric('all', t('workspaceUi.serviceAccounts'), summary.total)}
                  {metric('available', t(labels.available), summary.available)}
                  {states.slice(1).map(key => {
                    const count = key === 'paused' ? paused : summary[key];
                    return count > 0 || filter === key ? metric(key, t(labels[key]), count) : null;
                  })}
                </>}
          </div>
        )}
        {!collection
          ? setup && <div className="codex-service-card-setup">
              <p className="codex-service-card-hint">{t('codex.localAccess.configEmpty')}</p>
              {!props.classic && launchActions}
            </div>
          : !props.classic && filter && summary.total > 0
          ? <PoolAccounts card key={filter} filter={filter} members={members} mask={props.mask} select={setFilter}
              diagnostics={props.diagnostics} add={props.add} close={() => setFilter(null)} busy={busy} />
          : props.children}
        <footer className="codex-service-card-controls codex-shelf-main">
          {props.classic ? <>
            {classicAction(FolderPlus, t('common.shared.addAccount'), props.add)}
            {classicAction(Terminal, t('common.cliQuickLaunch'), props.cli, unavailable || props.cliBusy)}
            {classicAction(Database, t('codex.localAccess.dashboardAction'), props.panel)}
            {classicAction(ArrowUpRight, t('codex.apiService.openPage'), props.manage, false)}
            {classicAction(RefreshCw, t('common.shared.refreshQuota'), props.refresh, unavailable)}
            {classicAction(Play, setup ? t('codex.localAccess.activateAction') : actionTitle, props.launch, unavailable)}
            {classicAction(Power, t(collection?.enabled ? 'codex.localAccess.disableService' : 'codex.localAccess.enableService'), props.toggle, unavailable)}
          </> : <>{!setup && launchActions}{shortcuts}</>}
        </footer>
      </section>
    );
  }
  return (
    <section className="codex-shelf" aria-label={service} data-current={current || undefined}>
      <div className="codex-shelf-main">
        <button type="button" className="workspace-plain-btn codex-shelf-identity" onClick={changeDetails}
          title={detailsLabel} aria-expanded={expanded} aria-controls={detailsId}>
          <Server size={17} /><strong className="workspace-truncate" title={service}>{service}</strong>
        </button>
        <span className="codex-shelf-state" data-state={tone} title={status} role="status">
          <i aria-hidden /><span className="workspace-truncate">{status}</span>
        </span>
        {current && <span className="codex-shelf-current" title={t('codex.current')}>{t('codex.current')}</span>}
        {collection && summary.total === 0 && (
          <button type="button" className="workspace-plain-btn codex-shelf-empty" onClick={props.add}
            disabled={busy} title={t('common.shared.addAccount')}>
            <span className="workspace-truncate">{t('workspaceUi.serviceAccounts')}</span> <strong>0</strong>
          </button>
        )}
        {summary.total > 0 && (
          <div className="codex-shelf-counts">
            {metric('all', t('workspaceUi.serviceAccounts'), summary.total)}
            {metric('available', t(labels.available), summary.available)}
            {states.slice(1).map(key => {
              const count = key === 'paused' ? paused : summary[key];
              return count > 0 ? metric(key, t(labels[key]), count) : null;
            })}
            <button type="button" className="workspace-plain-btn codex-shelf-ratio" aria-pressed={filter === 'all'}
              aria-label={t('codex.localAccess.accountPoolHealth.availableRatio', { ...summary })}
              title={t('codex.localAccess.accountPoolHealth.availableRatio', { ...summary })} onClick={() => choose('all')}>
              <span>{t(labels.available)}</span><bdi>{summary.available}/{summary.total}</bdi>
            </button>
          </div>
        )}
        <div className="codex-shelf-actions">
          {gateways.issues > 0 && <button type="button" className="workspace-icon-btn codex-shelf-warning"
            aria-label={gatewayName + ' · ' + warning} title={gatewayName + ' · ' + warning} onClick={props.openGateways}>
            <CircleAlert size={16} />
          </button>}
          {failed && <button type="button" className="workspace-icon-btn" onClick={props.retry}
            aria-label={t('common.retry')} title={t('common.retry')}><RefreshCw size={15} /></button>}
          {launchActions}
          {shortcuts}
          <button type="button" className="workspace-icon-btn codex-shelf-expand" aria-controls={detailsId}
            aria-expanded={expanded} title={detailsLabel} aria-label={detailsLabel} onClick={changeDetails}>
            {expanded ? <ChevronDown size={17} /> : <ChevronRight size={17} />}
          </button>
        </div>
      </div>
      <CodexServiceGuide active={active && props.guided} expanded={expanded} expand={() => props.expand(true)}
        imported={props.imported} action={actionText} dismissImport={props.dismissImport} />
      {filter && summary.total > 0 && <PoolAccounts key={filter} filter={filter} members={members} mask={props.mask} select={setFilter}
        diagnostics={props.diagnostics} add={props.add} close={() => setFilter(null)} busy={busy} />}
      <div id={detailsId} hidden={!expanded}>{expanded && props.children}</div>
    </section>
  );
}
