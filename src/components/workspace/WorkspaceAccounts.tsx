import { useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent } from 'react';
import { useTranslation } from 'react-i18next';
import {
  ArrowDown, ArrowUp, ArrowUpRight, Check, CheckCircle2, ListOrdered, ChevronRight, CircleAlert, Columns2, Inbox, LayoutGrid, RotateCcw, Sparkles, Tag, X,
} from 'lucide-react';
import { PaginationControls } from '../PaginationControls';
import { SingleSelectDropdown } from '../SingleSelectDropdown';
import { useDurableUiSetting } from '../../hooks/useDurableUiSetting';
import { WORKSPACE_ACCOUNT_SORT_KEY } from '../../utils/durableUiSettings';
import { reorderCodexCardIds } from '../../utils/codexCardOrder';
import {
  hydrateUserMemory, mergeIdLists, readUserMemoryList, restoreUserMemoryList, subscribeUserMemory, USER_MEMORY_LISTS,
} from '../../utils/userMemory';
import { useStaticCountdownNow } from '../../hooks/useStaticCountdownNow';
import { quotaResetMs } from './workspaceOverviewModel';
import { buildPaginationPageSizeStorageKey, usePagination } from '../../hooks/usePagination';
import { WorkspaceIdentity, WorkspaceMeter, WorkspacePreviewPlatform } from './WorkspaceAccountSummary';
import { isAccountPlatform, PLATFORM_PAGE_MAP, type PlatformId } from '../../types/platform';
import { getPlatformLabel, renderPlatformIcon } from '../../utils/platformMeta';
import type { WorkspaceHomeProps } from './WorkspaceHome';
import { useWorkspace } from './WorkspaceProvider';
import { WorkspaceActionMode } from './WorkspaceQuickAction';
import { WorkspaceSearch } from './WorkspaceSearch';
import { useWorkspaceCatalog, WorkspaceIcon, type WorkspacePlatform } from './useWorkspaceCatalog';
import {
  filterWorkspaceAccounts, workspaceTagCounts, selectedWorkspaceAccount, workspaceAccountKey, workspaceReadSource,
  type WorkspaceAccount, type WorkspaceFilter,
} from './workspaceAccountModel';

type AccountProps = Pick<WorkspaceHomeProps, 'accounts' | 'pending' | 'unavailable' | 'privacy' | 'mask' | 'onNavigate'> & {
  platform: PlatformId | '';
  setPlatform: (id: PlatformId | '') => void;
  onBrowse: () => void;
};
type DetailProps = Pick<AccountProps, 'mask'> & {
  open: () => void;
  account: WorkspaceAccount;
  source?: WorkspacePlatform;
  id: string;
};
const orderKey = USER_MEMORY_LISTS.workspaceCustomSort;
const sizeKey = buildPaginationPageSizeStorageKey('dashboard');
const filterLabels = {
  all: 'dashboard.actions.viewAll',
  current: 'floatingCard.currentAccount',
  recommended: 'dashboard.badges.recommended',
  attention: 'workspaceUi.attention',
} as const;

export function useWorkspaceMeters(accounts: readonly WorkspaceAccount[]) {
  const rows = accounts.map(account => {
    const info = account.present();
    const meters = info.quotaItems.slice(0, 2).map(item => ({
      item, reset: quotaResetMs(account.platformId, info.planPlatform, item),
    }));
    return { account, info, meters };
  });
  const now = useStaticCountdownNow(rows.flatMap(row => row.meters.map(meter => meter.reset)));
  return { rows, now };
}

export function WorkspaceStatus({ row }: { row: WorkspaceAccount }) {
  const { t } = useTranslation();
  const status = row.issue ?? (row.current ? 'current' : row.recommended ? 'recommended' : null);
  if (!status) return null;
  const label = row.issue ? t(`workspaceUi.${row.issue}`) : t(row.current ? filterLabels.current : filterLabels.recommended);
  const Icon = row.issue ? CircleAlert : row.current ? CheckCircle2 : Sparkles;
  return (
    <span className={`workspace-status${row.issue ? ' is-issue' : row.current ? ' is-current' : ''}`} title={label}>
      <Icon size={13} aria-hidden /><span className="workspace-truncate">{label}</span>
    </span>
  );
}

function sourceIcon(id: PlatformId, source: WorkspacePlatform | undefined, size: number) {
  return source ? <WorkspaceIcon platform={source} size={size} /> : renderPlatformIcon(id, size);
}

function WorkspaceDetail({ account, source, id, open, mask }: DetailProps) {
  const { t } = useTranslation();
  const label = source?.entry.label ?? getPlatformLabel(account.platformId, t);
  const manage = t('workspaceUi.openPlatform', { name: label });
  return (
    <aside className="workspace-detail" id={id} aria-label={label}>
      <WorkspacePreviewPlatform.Provider value={account.platformId}>{account.render()}</WorkspacePreviewPlatform.Provider>
      <div className="workspace-detail-footer">
        {account.tags.length > 0 && (
          <div className="workspace-tags">
            {account.tags.map((tag, i) => <span key={i} className="workspace-truncate" title={mask(tag)}>{mask(tag)}</span>)}
          </div>
        )}
        <button type="button" className="workspace-plain-btn workspace-manage" title={manage}
          onClick={open}>
          <span className="workspace-truncate">{manage}</span><ArrowUpRight size={15} />
        </button>
      </div>
    </aside>
  );
}

export function WorkspaceAccounts({
  accounts, pending, unavailable, privacy, platform, mask, setPlatform, onNavigate, onBrowse,
}: AccountProps) {
  const { t } = useTranslation();
  const detailId = useId();
  const { selection, searchRequest, requestSearch, visit, scope, save } = useWorkspace();
  const preference = useDurableUiSetting(WORKSPACE_ACCOUNT_SORT_KEY);
  const sort = scope === 'remote' && preference === 'custom' ? 'default' : preference ?? 'default';
  const [order, setOrder] = useState(() => readUserMemoryList(orderKey));
  const [editing, setEditing] = useState(false);
  const [savingOrder, setSavingOrder] = useState(false);
  const [orderFailed, setOrderFailed] = useState(false);
  const arranging = editing && sort === 'custom';
  useEffect(() => {
    if (sort !== 'custom') return;
    const sync = () => setOrder(readUserMemoryList(orderKey));
    sync();
    return subscribeUserMemory(sync);
  }, [sort]);
  const [tag, setTag] = useState('');
  const tags = useMemo(() => workspaceTagCounts(accounts, platform), [accounts, platform]);
  // Resume only within this window. Never write search terms, labels or account IDs to preferences.
  const [query, setQuery] = useState(() => searchRequest?.text ?? (privacy ? '' : selection.current?.query ?? ''));
  const [reference, setReference] = useState<string | null>(() => searchRequest ? searchRequest.reference ?? null : selection.current?.reference ?? null);
  const [filter, setFilter] = useState<WorkspaceFilter>(() => searchRequest ? searchRequest.filter ?? 'all' : selection.current?.filter ?? 'all');
  const [selectedKey, setSelectedKey] = useState<string | null>(() => searchRequest ? searchRequest.selectedKey ?? null : selection.current?.selectedKey ?? null);
  const wasPrivate = useRef(privacy);
  useLayoutEffect(() => {
    if (privacy && !wasPrivate.current) setQuery('');
    wasPrivate.current = privacy;
    selection.current = { filter, selectedKey, reference, query: privacy ? '' : query };
  }, [privacy, filter, query, selectedKey, reference, selection]);
  const firstRow = useRef<HTMLDivElement>(null);
  const { catalog } = useWorkspaceCatalog();
  const { sources, labels, searchTerms } = useMemo(() => {
    const sources = new Map(catalog.filter(item => isAccountPlatform(item.id)).map(item => [item.id, item]));
    const ids = new Set(sources.keys());
    for (const account of accounts) ids.add(account.platformId);
    if (platform) ids.add(platform);
    const labels = new Map<PlatformId, string>();
    const searchTerms = new Map<PlatformId, string>();
    for (const id of ids) {
      const source = sources.get(id);
      const name = getPlatformLabel(id, t);
      labels.set(id, source?.entry.label ?? name);
      searchTerms.set(id, [name, source?.entry.label, source?.group].filter(Boolean).join(' '));
    }
    return { sources, labels, searchTerms };
  }, [accounts, platform, catalog, t]);
  const { items, counts } = useMemo(
    () => filterWorkspaceAccounts(accounts, searchTerms, platform, filter, query, tag, sort, order),
    [accounts, searchTerms, platform, filter, query, tag, sort, order],
  );
  const { pageItems, setPageSize, setCurrentPage, ...pagination } = usePagination({ items, storageKey: sizeKey });
  const { rows, now } = useWorkspaceMeters(pageItems);
  const referenceAccount = reference && accounts.find(row => workspaceAccountKey(row) === reference);
  const selected = selectedWorkspaceAccount(pageItems, selectedKey);
  const expandedKey = selected && !referenceAccount ? selectedKey : null;
  useLayoutEffect(() => {
    if (expandedKey) firstRow.current?.querySelector('.workspace-account-row.is-selected')?.scrollIntoView({ block: 'nearest' });
  }, [expandedKey]);
  const incomplete = pending.length > 0 || unavailable.length > 0;
  const awaiting = (key: string | null) =>
    key !== null && pending.includes(workspaceReadSource(key.split(':', 1)[0] as PlatformId));
  const awaitingSelection = awaiting(selectedKey);
  const awaitingReference = awaiting(reference);
  useEffect(() => {
    if (!selectedKey || selected) return;
    // A refresh can move the selected account across a page boundary. Follow
    // its platform-scoped key, never let another row inherit its actions.
    const index = items.findIndex(row => workspaceAccountKey(row) === selectedKey);
    if (index !== -1) setCurrentPage(Math.floor(index / pagination.pageSize) + 1);
    else if (!awaitingSelection) setSelectedKey(null);
  }, [items, pagination.pageSize, awaitingSelection, selected, selectedKey, setCurrentPage]);
  useEffect(() => {
    if (reference && !referenceAccount && !awaitingReference) setReference(null);
  }, [reference, referenceAccount, awaitingReference]);
  useEffect(() => {
    if (!searchRequest) return;
    setQuery(searchRequest.text);
    setTag('');
    setFilter(searchRequest.filter ?? 'all');
    setSelectedKey(searchRequest.selectedKey ?? null);
    setReference(searchRequest.reference ?? null);
    setCurrentPage(1);
    requestSearch(null);
  }, [searchRequest, requestSearch, setCurrentPage]);
  const hasSearch = Boolean(query.trim() || tag);
  const searching = hasSearch || filter !== 'all';
  const attentionClear = filter === 'attention' && !hasSearch && !incomplete && counts.all > 0 && counts.attention === 0;
  const filtersActive = !!platform || searching;
  const emptyLabel = unavailable.length ? 'dashboard.readUnavailable' : searching
    ? 'workspaceUi.noMatches' : 'dashboard.noAccount';
  const resetSelection = () => { setSelectedKey(null); setCurrentPage(1); };
  const clear = () => { setFilter('all'); setQuery(''); setTag(''); setPlatform(''); resetSelection(); };
  const open = (id: PlatformId, key?: string) => {
    if (key && selection.current) selection.current.selectedKey = key;
    onNavigate(PLATFORM_PAGE_MAP[id]);
    visit(id);
  };

  function compare(key: string) {
    if (reference === key) {
      setReference(null);
      setSelectedKey(null);
      return;
    }
    if (!reference) setReference(key);
    setSelectedKey(key);
  }

  async function moveRow(index: number, step: -1 | 1) {
    const target = index + step;
    if (!arranging || savingOrder || !items[index] || !items[target]) return;
    const from = workspaceAccountKey(items[index]);
    const to = workspaceAccountKey(items[target]);
    setSavingOrder(true);
    setOrderFailed(false);
    try {
      // The first click can precede disk hydration. Keep unloaded platforms and
      // only swap the two accounts the user saw when pressing the arrow.
      await hydrateUserMemory();
      const all = mergeIdLists(readUserMemoryList(orderKey), accounts.map(workspaceAccountKey));
      const next = reorderCodexCardIds(all, [from, to], from, to);
      await restoreUserMemoryList(orderKey, next);
      setSelectedKey(null);
      setCurrentPage(Math.floor(target / pagination.pageSize) + 1);
    } catch {
      setOrderFailed(true);
    } finally {
      setSavingOrder(false);
    }
  }

  function changePage(next: number) {
    setSelectedKey(null);
    setCurrentPage(next);
    firstRow.current?.scrollIntoView({ block: 'start' });
  }
  function handleKeyboard(event: KeyboardEvent<HTMLButtonElement>, index: number) {
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey || event.nativeEvent.isComposing) return;
    const next = event.key === 'ArrowDown' ? index + 1 : event.key === 'ArrowUp' ? index - 1
      : event.key === 'Home' ? 0 : event.key === 'End' ? pageItems.length - 1 : null;
    if (next === null) return;
    event.preventDefault();
    if (!pageItems[next]) return;
    const buttons = firstRow.current?.querySelectorAll<HTMLButtonElement>('.workspace-row-btn');
    buttons?.[next]?.focus({ preventScroll: true });
    buttons?.[next]?.scrollIntoView({ block: 'nearest' });
    if (selectedKey || reference) setSelectedKey(workspaceAccountKey(pageItems[next]));
  }

  return (
    <>
      <div className="workspace-account-filters">
        <div className="workspace-segments" role="group" aria-label={t('nav.accounts')}>
          {(Object.keys(filterLabels) as WorkspaceFilter[]).map(id => (
            <button type="button" key={id} className="workspace-segment" aria-pressed={filter === id}
              onClick={() => { setFilter(id); resetSelection(); }} title={t(filterLabels[id])}>
              <span className="workspace-truncate">{t(filterLabels[id])}</span>
              <span className="workspace-count" aria-busy={pending.length > 0}>{incomplete && !counts[id] ? '—' : counts[id]}</span>
            </button>
          ))}
        </div>
        <button type="button" className="workspace-icon-btn" onClick={clear} disabled={!filtersActive}
          title={t('workspaceUi.resetFilters')} aria-label={t('workspaceUi.resetFilters')}>
          <RotateCcw size={15} />
        </button>
        <WorkspaceSearch label={t('workspaceUi.searchAccounts')} value={query}
          onChange={value => { setQuery(value); resetSelection(); }} />
        <SingleSelectDropdown
          className="workspace-platform-select" ariaLabel={t('workspaceUi.allPlatforms')}
          value={platform || 'all'} menuWidth={236} menuMaxHeight={280}
          options={[
            { value: 'all', label: t('workspaceUi.allPlatforms'), leadingIcon: <LayoutGrid size={15} /> },
            ...[...labels].map(([id, label]) => ({ value: id, label, leadingIcon: sourceIcon(id, sources.get(id), 15) })),
          ]}
          search={{ label: t('workspaceUi.searchPlatforms'), emptyLabel: t('workspaceUi.noMatches') }}
          onChange={value => { setPlatform(value === 'all' ? '' : value as PlatformId); setTag(''); resetSelection(); }}
        />
        {tags && (tags.size > 0 || tag) && (
          <SingleSelectDropdown className="workspace-platform-select workspace-library-tags" ariaLabel={t('accounts.filterTags')}
            value={tag} menuWidth={240} menuMaxHeight={280}
            options={[
              { value: '', label: t('accounts.filterTags'), leadingIcon: <Tag size={15} /> },
              ...[...tags].map(([value, count]) => ({
                value, label: mask(value), title: mask(value), badge: <span className="workspace-folder-count">{count}</span>,
              })),
            ]}
            placeholder={tag ? mask(tag) : undefined}
            search={{ label: t('common.search'), emptyLabel: t('workspaceUi.noMatches') }}
            onChange={value => { setTag(value); resetSelection(); }} />
        )}
        <SingleSelectDropdown className="workspace-platform-select workspace-library-sort"
          value={sort} ariaLabel={t('common.shared.sortLabel')} disabled={savingOrder}
          options={[
            { value: 'default', label: t('workspaceUi.currentFirst') },
            { value: 'platform', label: t('workspaceUi.platforms') },
            { value: 'created', label: t('common.shared.sort.createdAt') },
            { value: 'recent', label: t('workspaceUi.recent') },
            { value: 'name', label: t('common.shared.sort.name') },
            ...(scope === 'remote' ? [] : [{ value: 'custom', label: t('common.shared.sort.custom') }]),
          ]}
          onChange={value => {
            save(WORKSPACE_ACCOUNT_SORT_KEY, value);
            setEditing(value === 'custom');
            setOrderFailed(false);
            resetSelection();
          }} />
        {sort === 'custom' && (
          <button type="button" className="workspace-icon-btn" disabled={savingOrder}
            aria-pressed={arranging} onClick={() => { setEditing(!arranging); setOrderFailed(false); }}
            title={t(arranging ? 'common.done' : 'common.shared.sort.customSettingsTooltip')}
            aria-label={t(arranging ? 'common.done' : 'common.shared.sort.customSettingsTooltip')}>
            {arranging ? <Check size={16} /> : <ListOrdered size={16} />}
          </button>
        )}
      </div>
      {orderFailed && <p role="alert">{t('workspaceUi.saveFailed')}</p>}
      {referenceAccount && (
        <WorkspaceComparison first={referenceAccount} second={selected !== referenceAccount ? selected : undefined}
          sources={sources} mask={mask} onClear={() => { setReference(null); setSelectedKey(null); }} />
      )}
      {attentionClear ? (
        <div className="workspace-library-clear" role="status">
          <CheckCircle2 size={20} aria-hidden />
          <h2>{t('workspaceUi.noAttention')}</h2>
        </div>
      ) : !items.length ? (
        <div className="workspace-empty" role="status">
          {pending.length > 0 ? <div className="workspace-skeleton" aria-label={t('common.loading')}>
            <span /><span /><span />
          </div> : <>
            <Inbox size={30} strokeWidth={1.5} />
            <h2>{t(emptyLabel)}</h2>
            {!filtersActive && !unavailable.length && <p>{t('workspaceUi.start')}</p>}
            <div className="workspace-empty-actions">
              {filtersActive && (
                <button className="btn btn-secondary" type="button" onClick={clear}><RotateCcw size={15} />{t('workspaceUi.resetFilters')}</button>
              )}
              {platform && !searching && (
                <button className="btn btn-primary" type="button" onClick={() => open(platform)}>
                  <ArrowUpRight size={16} />{t('workspaceUi.openPlatform', { name: labels.get(platform) })}
                </button>
              )}
              {!filtersActive && (
                <button className="btn btn-primary" type="button" onClick={onBrowse}><LayoutGrid size={16} />{t('workspaceUi.platforms')}</button>
              )}
            </div>
          </>}
        </div>
      ) : (
        <div className="workspace-account-list" role="region" ref={firstRow} aria-label={t('dashboard.actions.viewAll')}>
          <div className="workspace-library-head" aria-hidden="true">
            <span className="workspace-library-titles">
              <span /><span>{t('common.shared.columns.account')}</span>
              <span className="workspace-library-source">{t('workspaceUi.platforms')}</span>
              <span className="workspace-library-status">{t('common.status')}</span>
              <span>{t('accounts.columns.quota')}</span>
            </span>
            <span>{t('common.shared.columns.actions')}</span>
          </div>
          {rows.map(({ account: row, info, meters }, index) => {
            const key = workspaceAccountKey(row);
            const position = (pagination.currentPage - 1) * pagination.pageSize + index;
            const platformName = labels.get(row.platformId)!;
            const chosen = row === selected;
            const expanded = key === expandedKey;
            const tags = row.tags.map(mask).join(' · ');
            const manage = t('workspaceUi.openPlatform', { name: platformName });
            return (
              <div className={`workspace-account-row${chosen ? ' is-selected' : ''}`} key={key}>
                <div className="workspace-account-line">
                  <button type="button" className="workspace-row-btn"
                    aria-expanded={referenceAccount ? undefined : expanded} aria-controls={expanded ? detailId : undefined}
                    aria-pressed={referenceAccount ? chosen : undefined}
                    onClick={() => setSelectedKey(chosen ? null : key)} onKeyDown={event => handleKeyboard(event, index)}>
                    <ChevronRight className="workspace-selector" size={15} aria-hidden />
                    <span className="workspace-identity">
                      <WorkspaceIdentity info={info} platform={row.platformId} mask={mask} />
                      <span className="workspace-account-meta">
                        <span className="workspace-truncate workspace-inline-source" title={platformName}>{platformName}</span>
                        {tags && <span className="workspace-truncate" title={tags}>{tags}</span>}
                      </span>
                    </span>
                    <span className="workspace-library-source" title={platformName}>
                      {sourceIcon(row.platformId, sources.get(row.platformId), 19)}
                      <span className="workspace-truncate">{platformName}</span>
                    </span>
                    <span className="workspace-library-status">
                      {row.current && row.issue && <CheckCircle2 size={13} aria-label={t('dashboard.current')} />}
                      <WorkspaceStatus row={row} />
                    </span>
                    <span className="workspace-meters">
                      {meters.length ? meters.map(({ item, reset }) => (
                        <WorkspaceMeter key={item.key} item={item} reset={expanded ? null : reset} now={now} />
                      )) :
                        <span className="workspace-truncate">{t('dashboard.noData')}</span>}
                    </span>
                  </button>
                  {arranging ? (
                    <div className="workspace-library-actions">
                      <button type="button" className="workspace-icon-btn workspace-move-up"
                        disabled={savingOrder || position === 0} onClick={() => void moveRow(position, -1)}
                        title={t('common.shared.sort.moveUp')} aria-label={t('common.shared.sort.moveUp')}>
                        <ArrowUp size={16} />
                      </button>
                      <button type="button" className="workspace-icon-btn workspace-move-down"
                        disabled={savingOrder || position === items.length - 1} onClick={() => void moveRow(position, 1)}
                        title={t('common.shared.sort.moveDown')} aria-label={t('common.shared.sort.moveDown')}>
                        <ArrowDown size={16} />
                      </button>
                    </div>
                  ) : (
                    <div className="workspace-library-actions">
                      {!expanded && (
                        <WorkspaceActionMode.Provider value={row.current ? 'refresh' : 'switch'}>
                          {row.render()}
                        </WorkspaceActionMode.Provider>
                      )}
                      <button className="workspace-icon-btn workspace-compare-toggle" type="button"
                        aria-label={t(reference === key ? 'workspaceUi.endCompare' : 'workspaceUi.compare')}
                        title={t(reference === key ? 'workspaceUi.endCompare' : 'workspaceUi.compare')}
                        aria-pressed={reference === key} onClick={() => compare(key)}>
                        <Columns2 size={16} />
                      </button>
                      <button className="workspace-icon-btn workspace-open-platform" type="button" title={manage}
                        aria-label={manage} onClick={() => open(row.platformId, key)}><ArrowUpRight size={16} /></button>
                    </div>
                  )}
                </div>
                {expanded && <WorkspaceDetail id={detailId} source={sources.get(row.platformId)} account={row} open={() => open(row.platformId, key)} mask={mask} />}
              </div>
            );
          })}
          <PaginationControls {...pagination} onPageSizeChange={setPageSize}
            onPreviousPage={() => changePage(pagination.currentPage - 1)}
            onNextPage={() => changePage(pagination.currentPage + 1)} />
        </div>
      )}
    </>
  );
}

export function WorkspaceComparison({ first, second, sources, mask, onClear }: {
  sources: ReadonlyMap<PlatformId, WorkspacePlatform>;
  first: WorkspaceAccount; second?: WorkspaceAccount; mask: AccountProps['mask']; onClear: () => void;
}) {
  const { t } = useTranslation();
  return (
    <section className="workspace-comparison" aria-label={t('workspaceUi.compare')}>
      <div className="workspace-compare-top">
        <Columns2 size={16} aria-hidden />
        <strong>{t('workspaceUi.compare')}</strong>
        <button type="button" className="workspace-icon-btn" title={t('workspaceUi.endCompare')}
          aria-label={t('workspaceUi.endCompare')} onClick={onClear}><X size={16} /></button>
      </div>
      <div className="workspace-compare-grid">
        {[first, second].map(row => {
          if (!row) return <p key="prompt">{t('workspaceUi.compareHint')}</p>;
          const info = row.present();
          const displayPlatform = info.planPlatform ?? row.platformId;
          const source = sources.get(displayPlatform);
          const label = source?.entry.label ?? getPlatformLabel(displayPlatform, t);
          return (
            <div className="workspace-compare-col" key={workspaceAccountKey(row)}>
              <div className="workspace-account-meta">
                {sourceIcon(displayPlatform, source, 16)}
                <span className="workspace-truncate" title={label}>{label}</span>
                <WorkspaceStatus row={row} />
              </div>
              <WorkspaceIdentity info={info} platform={row.platformId} mask={mask} />
              {info.quotaItems.length ? info.quotaItems.map(item => (
                <div className="workspace-compare-metric" key={item.key}>
                  <WorkspaceMeter item={item} />
                  {item.resetText && <span className="workspace-truncate" title={item.resetText}>{item.resetText}</span>}
                </div>
              )) : <span>{t('dashboard.noData')}</span>}
              <div className="workspace-compare-actions">
                <WorkspaceActionMode.Provider value={row.current ? 'refresh' : 'switch'}>{row.render()}</WorkspaceActionMode.Provider>
              </div>
            </div>
          );
        })}
      </div>
    </section>
  );
}
