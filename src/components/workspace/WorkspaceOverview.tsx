import { useEffect, useRef, useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import {
  ArrowRight, ArrowUpRight, Check, ChevronDown, ChevronRight, CircleAlert, Columns2, LayoutGrid, UsersRound,
} from 'lucide-react';
import { getPlatformLabel, renderPlatformIcon } from '../../utils/platformMeta';
import { PLATFORM_PAGE_MAP, type PlatformId } from '../../types/platform';
import type { UnifiedQuotaMetric } from '../../presentation/platformAccountPresentation';
import { WorkspacePlatformStrip } from './WorkspacePlatformStrip';
import type { WorkspaceHomeProps } from './WorkspaceHome';
import { WorkspaceIdentity, WorkspaceMeter } from './WorkspaceAccountSummary';
import { WorkspaceComparison, WorkspaceStatus, useWorkspaceMeters } from './WorkspaceAccounts';
import { WorkspaceActionMode } from './WorkspaceQuickAction';
import { useWorkspaceCatalog, WorkspaceIcon } from './useWorkspaceCatalog';
import { useWorkspace } from './WorkspaceProvider';
import { workspaceAccountKey, workspaceMessage, type WorkspaceAccount } from './workspaceAccountModel';
import { workspaceGaugePercent, workspaceOverview, workspaceResets } from './workspaceOverviewModel';
import type { WorkspaceDestinationId } from './workspaceNavigation';
import { WorkspaceRelay } from './WorkspaceRelay';
import { WorkspaceCodexServiceStatus } from './WorkspaceCodexServiceStatus';
import './workspaceOverview.css';
import './features/home.css';

type PlatformLabel = { id: WorkspaceDestinationId; label: string; icon: ReactNode };
type OverviewProps = Pick<WorkspaceHomeProps, 'accounts' | 'codexService' | 'pending' | 'unavailable' | 'platformCounts' | 'onNavigate' | 'mask' | 'relayVisible'>;

// A 260° scale with 5% ticks and a longer mark at each quarter.
// The same sweep and origin drive both the scale and the colored track.
const start = -130;
const sweep = 260;
const dialArc = 'M 19.377 129.995 A 70 70 0 1 1 126.623 129.995';
const dialTicks = Array.from({ length: 21 }, (_, index) => (
  <path key={index} d={index % 5 ? 'M73 23v3' : 'M73 23v6'} transform={`rotate(${start + index * sweep / 20} 73 85)`} />
));

function QuotaDial({ metric }: { metric: UnifiedQuotaMetric }) {
  const value = workspaceGaugePercent(metric);
  const label = metric.localizedLabel ?? metric.label;
  const title = [label, metric.valueText, metric.resetText, metric.hintText].filter(Boolean).join(' · ');
  const number = metric.valueText.trim().slice(0, -1).trim();
  return (
    <div className={`workspace-dial ${metric.quotaClass}${value === null ? ' is-text' : ''}`} title={title}>
      <div className="workspace-dial-face">
        {value !== null && (
          <svg viewBox="-7 5 160 136" fill="none" aria-hidden="true">
            <g stroke="currentColor" strokeWidth="1.2">{dialTicks}</g>
            <path className="workspace-dial-rail" d={dialArc} strokeWidth="7" strokeLinecap="round" />
            {value > 0 && <path d={dialArc} stroke="currentColor" strokeWidth="7" pathLength="100"
              strokeDasharray={`${value} 100`} strokeLinecap="round" />}
          </svg>
        )}
        <div className="workspace-dial-reading">
          {value !== null ? <strong>{number}<small>{metric.valueText.trim().slice(-1)}</small></strong> :
            <strong dir="auto">{metric.valueText || '—'}</strong>}
          <span className="workspace-truncate" title={label}>{label}</span>
        </div>
      </div>
      <span className="workspace-dial-reset workspace-truncate" title={metric.resetText}>{metric.resetText}</span>
    </div>
  );
}

function CurrentAccount({ source, account, mask, onNavigate, codexService, emptyLabel, canOpenService }: Pick<OverviewProps, 'mask' | 'onNavigate' | 'codexService'> & {
  source: PlatformLabel & { id: PlatformId }; account?: WorkspaceAccount; emptyLabel: string; canOpenService: boolean;
}) {
  const { t } = useTranslation();
  const { showAccounts, visit } = useWorkspace();
  const info = account?.present();
  const metrics = info?.quotaItems ?? [];
  const message = workspaceMessage(info?.sublineText ?? '', mask);
  const [expanded, setExpanded] = useState(false);
  const open = t('workspaceUi.openPlatform', { name: source.label });
  const service = codexService?.current ? codexService : undefined;
  const name = service ? t('codex.localAccess.title') : source.label;
  const status = service ? t('codex.current') : account ? t('dashboard.panels.current') : emptyLabel;
  const toggle = t(expanded ? 'common.collapse' : 'workspaceUi.moreMetrics', { count: metrics.length - 2 });
  return (
    <>
      <div className={account || service ? "workspace-flight-main" : "workspace-flight-main is-inactive"}>
        <div className="workspace-flight-account">
          <div className="workspace-flight-status">
            {(account || service) && <span><Check size={14} strokeWidth={2.5} /></span>}
            <span className="workspace-truncate" title={status}>{status}</span>
          </div>
          {account && info ? <>
            <button type="button" className="workspace-plain-btn workspace-flight-identity" title={t('workspaceUi.inWorkspace')}
              onClick={() => showAccounts(source.id, '', { selectedKey: workspaceAccountKey(account) })}>
              <WorkspaceIdentity info={info} platform={source.id} mask={mask} />
            </button>
            {account.issue && <WorkspaceStatus row={account} />}
            {message && <span className="workspace-flight-note workspace-truncate" title={message}>{message}</span>}
          </> : <strong className="workspace-truncate" title={name}>{name}</strong>}
          <div className="workspace-flight-actions">
            <button type="button" className="workspace-plain-btn workspace-launch" title={open}
              onClick={() => { visit(source.id); onNavigate(PLATFORM_PAGE_MAP[source.id]); }}>
              <span className="workspace-truncate">{open}</span><ArrowUpRight size={15} />
            </button>
            {service && canOpenService && (
              <button type="button" className="workspace-plain-btn" title={t('codex.apiService.openPage')}
                onClick={() => { visit('codex_api_service'); onNavigate(PLATFORM_PAGE_MAP.codex_api_service); }}>
                <span className="workspace-truncate">{t('codex.apiService.openPage')}</span><ArrowUpRight size={15} />
              </button>
            )}
            {account && <WorkspaceActionMode.Provider value="refresh">{account.render()}</WorkspaceActionMode.Provider>}
          </div>
        </div>
        {service && <WorkspaceCodexServiceStatus service={service} />}
        {account && (metrics.length ? (
          <div className="workspace-instruments">
            {metrics.slice(0, 2).map(item => <QuotaDial key={item.key} metric={item} />)}
            {metrics.length > 2 && (
              <button type="button" className="workspace-plain-btn workspace-more-metrics" aria-expanded={expanded}
                onClick={() => setExpanded(value => !value)} title={toggle}>
                <span className="workspace-truncate">{toggle}</span><ChevronDown size={14} />
              </button>
            )}
          </div>
        ) : <span className="workspace-flight-note">{t('dashboard.noData')}</span>)}
      </div>
      {expanded && metrics.length > 2 && (
        <div className="workspace-flight-extra">
          {metrics.slice(2).map(metric => (
            <div key={metric.key}>
              <WorkspaceMeter item={metric} />
              <span className="workspace-truncate" title={metric.resetText}>{metric.resetText}</span>
            </div>
          ))}
        </div>
      )}
    </>
  );
}

function SwitchRow({ row, now, current, mask, onCompare }: Pick<OverviewProps, 'mask'> & {
  row: ReturnType<typeof useWorkspaceMeters>['rows'][number]; now: number; current?: WorkspaceAccount; onCompare?: () => void;
}) {
  const { t } = useTranslation();
  const { showAccounts } = useWorkspace();
  const { account, info, meters } = row;
  const selectedKey = workspaceAccountKey(account);
  const tags = account.tags.map(mask).join(' · ');
  const hint = workspaceMessage(info.sublineText ?? '', mask);
  return (
    <div className="workspace-candidate">
      <button type="button" className="workspace-plain-btn workspace-candidate-open"
        title={t('workspaceUi.inWorkspace')} onClick={() => showAccounts(account.platformId, '', { selectedKey })}>
        <span className="workspace-candidate-person">
          <WorkspaceIdentity info={info} platform={account.platformId} mask={mask} />
          <span className="workspace-account-meta">
            <WorkspaceStatus row={account} />
            {(hint || tags) && <span className="workspace-truncate" title={hint || tags}>{hint || tags}</span>}
          </span>
        </span>
        <span className="workspace-meters">
          {meters.length ? meters.map(({ item, reset }) =>
            <WorkspaceMeter key={item.key} item={item} reset={reset} now={now} />) : t('dashboard.noData')}
        </span>
      </button>
      {current && (
        <button type="button" className={onCompare ? 'workspace-plain-btn workspace-candidate-compare' : 'workspace-icon-btn workspace-candidate-compare'}
          title={t('workspaceUi.compareCurrent')} aria-label={t('workspaceUi.compareCurrent')}
          onClick={onCompare ?? (() => showAccounts(account.platformId, '', { selectedKey, reference: workspaceAccountKey(current) }))}>
          <Columns2 size={16} />{onCompare && <span className="workspace-truncate">{t('workspaceUi.compare')}</span>}
        </button>
      )}
      <WorkspaceActionMode.Provider value="switch">{account.render()}</WorkspaceActionMode.Provider>
    </div>
  );
}

export function WorkspaceOverview({ accounts, codexService, mask, pending, unavailable, onNavigate, relayVisible }: OverviewProps) {
  const { t, i18n } = useTranslation();
  const { pinned, others, favorites, remaining } = useWorkspaceCatalog();
  const flight = useRef<HTMLElement>(null);
  const { focusPlatform, setFocusPlatform, showAccounts, setView, visit } = useWorkspace();
  const platforms = new Map([...pinned, ...others].map(item => [item.id, item]));
  const hidden = new Set([...platforms.values()].filter(item => item.entry.hidden).map(item => item.id));
  const { active, current, ids, attention } = workspaceOverview(accounts, [...platforms.keys()],
    focusPlatform === 'api-relay' ? '' : focusPlatform, hidden, codexService?.current);
  const options = ids.map(id => {
    const platform = platforms.get(id);
    return {
      id, label: platform?.entry.label ?? getPlatformLabel(id, t),
      icon: platform ? <WorkspaceIcon platform={platform} size={18} /> : renderPlatformIcon(id, 18),
    };
  });
  const source = options.find(item => item.id === active?.id);
  const destinations = [...favorites, ...remaining];
  const relayIndex = destinations.findIndex(item => item.id === 'api-relay');
  const tabs: PlatformLabel[] = [...options];
  if (relayVisible && relayIndex >= 0) {
    const item = destinations[relayIndex];
    const before = new Set(destinations.slice(0, relayIndex).map(destination => destination.id));
    tabs.splice(ids.filter(id => before.has(id)).length, 0, {
      id: 'api-relay', label: item.entry.label, icon: <WorkspaceIcon platform={item} />,
    });
  }
  const showRelay = relayVisible && relayIndex >= 0 && (focusPlatform === 'api-relay' ||
    (!active && !pending.length && !unavailable.length));
  const selected = showRelay ? tabs.find(item => item.id === 'api-relay') : source;
  const [comparison, setComparison] = useState<{ current: string; candidate: string } | null>(null);
  const activeKey = active?.current && workspaceAccountKey(active.current);
  const comparing = active && activeKey && comparison?.current === activeKey
    ? active.candidates.find(row => workspaceAccountKey(row) === comparison.candidate)
    : undefined;
  useEffect(() => {
    if (comparison && !comparing) setComparison(null);
  }, [comparison, comparing]);
  const { rows, now } = useWorkspaceMeters(!showRelay && !comparing && active ? active.candidates : []);
  const events = workspaceResets(current, Date.now());
  const showPeers = showRelay ? current.length > 0 : active && !active.candidates.length
    && current.length > (active.current ? 1 : 0);
  const emptyLabel = active?.id === 'codex' && unavailable.includes('codex') ? t('dashboard.readUnavailable')
    : active?.id === 'codex' && pending.includes('codex') ? t('common.loading') : t('workspaceUi.noCurrent');
  const locale = i18n.resolvedLanguage || i18n.language;
  const date = new Intl.DateTimeFormat(locale, { month: 'short', day: 'numeric' });
  const time = new Intl.DateTimeFormat(locale, { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' });
  const browse = () => setView('platforms');
  function focusAccount(id: PlatformId) {
    setFocusPlatform(id);
    flight.current?.scrollIntoView({ block: 'nearest' });
  }
  return (
    <div className="workspace-overview">
      <div className="workspace-overview-main">
        {selected ? <>
          <section ref={flight} className="workspace-flight" aria-label={selected.label}>
            <WorkspacePlatformStrip options={tabs} active={selected.id}
              label={t('workspaceUi.platforms')} onChange={setFocusPlatform} />
            {showRelay ? <WorkspaceRelay preview={focusPlatform !== 'api-relay'}
              open={() => { visit('api-relay'); onNavigate('api-relay'); }} />
              : active && source && <CurrentAccount key={active.id} source={source} account={active.current}
                codexService={active.serviceCurrent ? codexService : undefined} emptyLabel={emptyLabel}
                canOpenService={platforms.has('codex_api_service')}
                mask={mask} onNavigate={onNavigate} />}
          </section>
          {showPeers ? (
            <section className="workspace-candidates">
              <div className="workspace-section-title">
                <h2>{t('workspaceUi.otherPlatforms')}</h2>
                <button type="button" className="workspace-plain-btn" title={t('dashboard.panels.current')}
                  onClick={() => showAccounts('', '', { filter: 'current' })}>
                  <span className="workspace-truncate">{t('dashboard.panels.current')}</span><ArrowRight size={15} />
                </button>
              </div>
              <div className="workspace-candidate-list">
                {current.filter(row => row.platformId !== selected.id).slice(0, 5).map(row => {
                  const platform = options.find(option => option.id === row.platformId)!;
                  const info = row.present();
                  return (
                    <button type="button" key={row.platformId} className="workspace-plain-btn workspace-peer"
                      title={platform.label} onClick={() => focusAccount(row.platformId)}>
                      {platform.icon}
                      <span className="workspace-candidate-person">
                        <WorkspaceIdentity info={info} platform={row.platformId} mask={mask} />
                        <span className="workspace-account-meta">
                          <span className="workspace-truncate">{platform.label}</span><WorkspaceStatus row={row} />
                        </span>
                      </span>
                      <span className="workspace-meters">
                        {info.quotaItems.length ? info.quotaItems.slice(0, 2).map(metric =>
                          <WorkspaceMeter key={metric.key} item={metric} />) : t('dashboard.noData')}
                      </span>
                      <ChevronRight size={16} />
                    </button>
                  );
                })}
              </div>
            </section>
          ) : !showRelay && active && active.count > 0 && source && (
            <section className="workspace-candidates">
              <div className="workspace-section-title">
                <h2>{t('workspaceUi.switchAccounts')}</h2>
                <button type="button" className="workspace-plain-btn" title={t('dashboard.viewAllAccounts')}
                  onClick={() => showAccounts(active.id)}>
                  <span className="workspace-truncate">{t('workspaceUi.viewAll', { count: active.count })}</span>
                  <ArrowRight size={15} />
                </button>
              </div>
              {comparing && active.current ? (
                <WorkspaceComparison first={active.current} second={comparing} sources={platforms}
                  mask={mask} onClear={() => setComparison(null)} />
              ) : active.candidates.length ? (
                <div className="workspace-candidate-list">
                  {rows.map(row => <SwitchRow key={workspaceAccountKey(row.account)}
                    row={row} now={now} current={active.current} mask={mask} onCompare={activeKey ? () => {
                      setComparison({ current: activeKey, candidate: workspaceAccountKey(row.account) });
                      flight.current?.scrollIntoView({ block: 'nearest' });
                    } : undefined} />)}
                </div>
              ) : (
                <div className="workspace-single-account">
                  <span>{t('workspaceUi.noOtherAccounts')}</span>
                  <button type="button" className="workspace-plain-btn" onClick={() => { visit(active.id); onNavigate(PLATFORM_PAGE_MAP[active.id]); }}>
                    <span className="workspace-truncate">{t('workspaceUi.openPlatform', { name: source.label })}</span>
                    <ArrowUpRight size={15} />
                  </button>
                </div>
              )}
            </section>
          )}
        </> : (
          <div className="workspace-empty workspace-setup" role="status">
            {pending.length ? (
              <div className="workspace-skeleton" aria-label={t('common.loading')}><span /><span /><span /></div>
            ) : <>
              <UsersRound size={30} strokeWidth={1.5} />
              <h2>{t(unavailable.length ? 'dashboard.readUnavailable' : 'dashboard.panels.empty')}</h2>
              {!unavailable.length && <p>{t('workspaceUi.start')}</p>}
              <button type="button" className="btn btn-primary" onClick={browse}>
                <LayoutGrid size={16} />{t('workspaceUi.platforms')}
              </button>
            </>}
          </div>
        )}
      </div>
      <aside className="workspace-overview-side">
        {attention > 0 && (
          <button type="button" className="workspace-plain-btn workspace-attention"
            title={t('workspaceUi.attention') + ' · ' + t('workspaceUi.accountCount', { count: attention })}
            onClick={() => showAccounts('', '', { filter: 'attention' })}>
            <CircleAlert size={17} /><strong>{t('workspaceUi.attention')}</strong>
            <span className="workspace-truncate">{t('workspaceUi.accountCount', { count: attention })}</span>
            <ArrowRight size={15} />
          </button>
        )}
        {events.length > 0 && (
          <section className="workspace-resets">
            <div className="workspace-section-title"><h2>{t('workspaceUi.upcomingResets')}</h2></div>
            {events.map(event => {
              const item = options.find(option => option.id === event.id)!;
              const label = event.metric.resetLabel ?? event.metric.label;
              const details = [item.label, label, event.metric.resetText].filter(Boolean).join(' · ');
              return (
                <button type="button" key={event.id + ':' + event.metric.key} title={details}
                  className="workspace-plain-btn workspace-reset-link" onClick={() => focusAccount(event.id)}>
                  <time dateTime={new Date(event.time).toISOString()}>
                    <strong>{time.format(event.time)}</strong><span>{date.format(event.time)}</span>
                  </time>
                  {item.icon}
                  <span className="workspace-reset-name">
                    <strong className="workspace-truncate">{item.label}</strong>
                    <span className="workspace-truncate">{label}</span>
                  </span>
                </button>
              );
            })}
          </section>
        )}
      </aside>
    </div>
  );
}
