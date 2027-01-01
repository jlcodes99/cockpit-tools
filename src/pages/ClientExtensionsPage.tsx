import { useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import {
  AlertTriangle,
  Blocks,
  Check,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  CircleHelp,
  Columns3,
  FileCode2,
  FolderSymlink,
  GitCompareArrows,
  Globe2,
  Layers3,
  Loader2,
  Pin,
  PlugZap,
  Plus,
  RefreshCw,
  Search,
  Terminal,
  Trash2,
  X,
} from 'lucide-react';
import { ResultSegments } from '../components/workspace/features/ResultSegments';
import { useSideNavEntries } from '../components/layout/useSideNavEntries';
import { SingleSelectDropdown } from '../components/SingleSelectDropdown';
import {
  CheckBox,
  IconButton,
  PlatformIcon,
  targetName,
  targetPath,
} from '../components/client-extensions/Elements';
import {
  DeployDialog,
  PlatformLayout,
  RemoveDialog,
  type DeployState,
} from '../components/client-extensions/MatrixDialogs';
import { McpEditor, type EditorState } from '../components/client-extensions/McpEditor';
import { SkillImport } from '../components/client-extensions/SkillImport';
import { ReloadNotice } from '../components/client-extensions/ReloadNotice';
import { RowDetails } from '../components/client-extensions/RowDetails';
import { useInventory } from '../components/client-extensions/useInventory';
import { Switch } from '../components/ui/Switch';
import {
  buildPlan,
  byPlatform,
  menuOrder,
  expandImpact,
  filterRows,
  groupCounts,
  isActive,
  physicalGroups,
  readLayout,
  rowsFor,
  matrixColumnLimit,
  splitMatrixTitle,
  visibleWindow,
  unknownServer,
  type Column,
  type Kind,
  type Row,
  type SkillOrder,
  type Target,
} from '../components/client-extensions/matrix';
import * as api from '../services/clientExtensionsService';
import './ClientExtensionsPage.css';

type Modal =
  | { type: 'layout' }
  | { type: 'deploy'; plan: DeployState }
  | { type: 'remove'; row: Row; site: Target | null }
  | { type: 'mcp'; editor: EditorState }
  | { type: 'skills' };
const PAGE_SIZE = 50;
const noTargets: Target[] = [];

function Pager({
  index,
  pages,
  onChange,
  label,
}: {
  index: number;
  pages: number;
  onChange: (v: number) => void;
  label: string;
}) {
  if (pages <= 1) return null;
  return (
    <div className="cx-pager" role="group" aria-label={label}>
      <IconButton label={label + ' − 1'} disabled={!index} onClick={() => onChange(index - 1)}>
        <ChevronLeft size={16} />
      </IconButton>
      <span className="cx-pager-label cx-truncate" title={label}>
        {label}
      </span>
      <span>
        {index + 1} / {pages}
      </span>
      <IconButton
        label={label + ' + 1'}
        disabled={index + 1 >= pages}
        onClick={() => onChange(index + 1)}
      >
        <ChevronRight size={16} />
      </IconButton>
    </div>
  );
}

export default function ClientExtensionsPage({ kind }: { kind: Kind }) {
  const { t } = useTranslation();
  const mcp = kind === 'mcp';
  const heading = t(mcp ? 'clientExtensions.mcp.pageTitle' : 'clientExtensions.skills.pageTitle');
  const noun = t(mcp ? 'clientExtensions.mcp.serversTab' : 'clientExtensions.skills.skillsTab');
  const { data, reading, busy, error, dialogError, refresh, save, clearDialogError, clearError } =
    useInventory(kind);
  const [query, setQuery] = useState('');
  const [diff, setDiff] = useState(false);
  const [activity, setActivity] = useState<'all' | 'active' | 'inactive'>('all');
  const [scope, setScope] = useState('');
  const [onlyOn, setOnlyOn] = useState(false);
  const [checked, setChecked] = useState<string[]>([]);
  const [expanded, setExpanded] = useState<{ id: string; key: string } | null>(null);
  const [modal, setModal] = useState<Modal | null>(null);
  const [page, setPage] = useState(0);
  const [start, setStart] = useState(0);
  const [limit, setLimit] = useState(5);
  const storage = 'cockpit.extensions.layout.' + kind;
  const [layout, setLayout] = useState(() => {
    try {
      return readLayout(localStorage.getItem(storage));
    } catch {
      return readLayout(null);
    }
  });
  const scroll = useRef<HTMLDivElement>(null);
  const [skillOrder, setSkillOrder] = useState<SkillOrder>('name');
  const rows = useMemo(() => rowsFor(data, mcp ? 'name' : skillOrder), [data, mcp, skillOrder]);
  const { sidebarMenuEntries, moreMenuEntries } = useSideNavEntries();
  const inventory = data?.targets ?? noTargets;
  const all = useMemo(
    () =>
      byPlatform(inventory, kind, menuOrder(sidebarMenuEntries, moreMenuEntries)).map((col) =>
        col.key === 'plugin_cache' ? { ...col, title: t('clientExtensions.matrix.pluginCache') } : col,
      ),
    [inventory, kind, sidebarMenuEntries, moreMenuEntries, t],
  );
  const targets = useMemo(() => all.flatMap((col) => col.targets), [all]);
  const focused = all.find((c) => c.key === scope);
  const selectedLayout = useMemo(
    () =>
      layout ?? {
        pinned: [],
        hidden: all.some((c) => c.detected) ? all.filter((c) => !c.detected).map((c) => c.key) : [],
      },
    [all, layout],
  );
  const active = all.filter((c) => !selectedLayout.hidden.includes(c.key));
  const visible = focused
    ? physicalGroups(focused.targets, kind).map((group) => ({
        key: group[0].targetId,
        targets: group,
        detected: group[0].detected,
        title: group
          .map((tg) =>
            tg.isDefaultInstance && focused.targets.length > 1
              ? t('clientExtensions.common.defaultInstance')
              : tg.displayName,
          )
          .join(' / '),
      }))
    : active;
  const windowed = visibleWindow(visible, focused ? [] : selectedLayout.pinned, limit, start);
  const columns = windowed.columns;
  const diffCount = rows.filter((r) => r.differs).length;
  const matching = useMemo(
    () => filterRows(rows, query, diff, onlyOn && focused ? focused.targets : null),
    [rows, query, diff, onlyOn, focused],
  );
  const activityFilter = !focused ? activity : 'all';
  const filtered = useMemo(() => activityFilter === 'all' ? matching
    : matching.filter(row => (row.activeCount > 0) === (activityFilter === 'active')), [matching, activityFilter]);
  const activeRows = !focused ? matching.reduce((total, row) => total + Number(row.activeCount > 0), 0) : 0;
  const pages = Math.max(1, Math.ceil(filtered.length / PAGE_SIZE));
  const index = Math.min(page, pages - 1);
  const displayed = filtered.slice(index * PAGE_SIZE, (index + 1) * PAGE_SIZE);
  const checkedSet = new Set(checked);
  const selection = filtered.filter((r) => checkedSet.has(r.id));

  useEffect(() => {
    const el = scroll.current;
    if (!el) return;
    const resize = () => {
      setLimit(matrixColumnLimit(el.clientWidth, Boolean(focused)));
    };
    resize();
    const ro = new ResizeObserver(resize);
    ro.observe(el);
    return () => ro.disconnect();
  }, [focused?.key]);

  useEffect(() => {
    if (scroll.current) scroll.current.scrollTop = 0;
  }, [query, diff, index, onlyOn, activityFilter, skillOrder]);
  const resetRows = () => {
    setPage(0);
    setChecked([]);
    setExpanded(null);
  };
  const focus = (key: string) => {
    setStart(0);
    setExpanded(null);
    setScope(key);
    setActivity('all');
    setOnlyOn(false);
    if (onlyOn || activityFilter !== 'all') resetRows();
  };
  const open = (next: Modal | null) => {
    clearDialogError();
    setModal(next);
  };
  const close = () => open(null);
  const shared = {
    kind,
    columns: all,
    targets,
    onClose: close,
    save,
    busy,
    error: dialogError,
    clearError: clearDialogError,
  };
  const expand = (row: Row, key: string) =>
    setExpanded((v) => (v?.id === row.id && v.key === key ? null : { id: row.id, key }));
  const deploy = (plan: DeployState) => open({ type: 'deploy', plan });
  const quickInstall = async (row: Row, site: Target) => {
    const plan = buildPlan([row], [site], new Map(), false);
    if (plan.shared.length || plan.missing.length || plan.unavailable) {
      deploy({ rows: [row], initial: [site], replace: false });
    } else {
      await save(() => (mcp ? api.syncMcp(plan.mcp) : api.syncSkill(plan.skills)));
    }
  };
  const remove = (row: Row, site: Target | null) => open({ type: 'remove', row, site });
  const status = (row: Row, site: Target) => {
    if (site.readError || unknownServer(row.sites.get(site.targetId))) return t('common.unknown');
    const placement = row.sites.get(site.targetId);
    if (!placement)
      return t(mcp ? 'clientExtensions.matrix.unconfigured' : 'clientExtensions.status.notInstalled');
    if ('skillPath' in placement)
      return site.platformKey === 'plugin_cache'
        ? t('clientExtensions.matrix.pluginCache')
        : placement.disabled
          ? t('clientExtensions.status.disabled')
          : t('clientExtensions.matrix.installed');
    return t(isActive(placement) ? 'common.enabled' : 'clientExtensions.status.disabled');
  };
  const control = (row: Row, site: Target) => {
    const placement = row.sites.get(site.targetId);
    const name = targetName(site, all) + ' · ' + row.title;
    const locked = mcp ? site.mcpReadOnly : site.skillsReadOnly;
    const tip =
      placement && !placement.matchesCanonical
        ? t(
            placement.pendingUpdate
              ? 'clientExtensions.library.pending'
              : 'clientExtensions.status.variantConflict',
          )
        : '';
    const cls = 'cx-action' + (tip ? ' cx-variant' : '');
    const switchCls = 'cx-switch' + (tip ? ' cx-variant' : '');
    if (site.readError || unknownServer(placement))
      return (
        <span
          className="cx-amber"
          title={site.readError || t('common.unknown')}
          aria-label={t('common.unknown')}
        >
          <CircleHelp size={17} />
        </span>
      );
    if (placement && 'enabled' in placement) {
      const label = [
        name,
        t(placement.enabled ? 'common.disable' : 'common.enable'),
        tip,
        site.mcpLocalDisable ? t('clientExtensions.matrix.pauseNote') : '',
      ]
        .filter(Boolean)
        .join(' · ');
      return (
        <span className="cx-switch-wrap" title={label}>
          <Switch
            labelClassName={switchCls}
            aria-label={label}
            checked={placement.enabled}
            disabled={busy || locked}
            onChange={(event) => {
              // React restores the controlled input before save runs its deferred callback.
              const enabled = event.currentTarget.checked;
              void save(() => api.toggleMcp({ serverId: row.id, targetId: site.targetId, enabled }));
            }}
          />
        </span>
      );
    }
    if (locked)
      return (
        <span title={name + ' · ' + status(row, site)} className="cx-locked">
          {placement ? <Check size={18} /> : '—'}
        </span>
      );
    const inherited = placement && 'skillPath' in placement ? placement.inheritedFrom : null;
    const disabled = placement && 'skillPath' in placement && placement.disabled;
    const installedAt = inherited ? (targets.find((t) => t.targetId === inherited) ?? site) : site;
    const label = [
      name,
      disabled ? t('clientExtensions.status.disabled') : '',
      inherited ? '~/.agents/skills' : '',
      t(
        placement
          ? 'clientExtensions.library.removeFromClients'
          : mcp
            ? 'clientExtensions.matrix.addEnable'
            : 'clientExtensions.matrix.install',
      ),
      tip,
    ]
      .filter(Boolean)
      .join(' · ');
    return (
      <button
        type="button"
        className={cls + (placement ? ' cx-installed' : '')}
        title={label}
        aria-label={label}
        disabled={busy}
        onClick={() => (placement ? remove(row, installedAt) : void quickInstall(row, site))}
      >
        {disabled ? (
          <small className="cx-amber cx-truncate">{t('clientExtensions.status.disabled')}</small>
        ) : inherited ? (
          <FolderSymlink size={17} />
        ) : placement ? (
          <Check size={19} />
        ) : (
          <Plus size={16} />
        )}
      </button>
    );
  };

  const groupControl = (row: Row, col: Column) => {
    const { on, unknown, total } = groupCounts(row, col.targets);
    const cache = col.key === 'plugin_cache';
    if (cache && !on) return <span className="cx-locked">—</span>;
    const label =
      col.title + ' · ' + row.title + ' · ' + (unknown ? t('common.unknown') : on + '/' + total);
    return (
      <button
        type="button"
        title={label}
        aria-label={label}
        className={'cx-group' + (on ? ' cx-has' : '')}
        aria-expanded={expanded?.id === row.id && expanded.key === col.key}
        onClick={() => expand(row, col.key)}
      >
        {unknown ? '?' : on}
        {!cache && ' / ' + total}
        <ChevronDown size={13} />
      </button>
    );
  };

  function inline(row: Row) {
    if (row.id !== expanded?.id) return null;
    const group = all.find((c) => c.key === expanded.key);
    const list = group
      ? group.targets.filter((site) => !site.skillsReadOnly || row.sites.has(site.targetId))
      : all.flatMap((c) =>
          c.targets.filter(
            (site) =>
              row.sites.has(site.targetId) || (!site.skillsReadOnly && (site.detected || site.readError)),
          ),
        );
    return (
      <div className="cx-inline">
        <header className="cx-split">
          <strong className="cx-truncate" title={row.title}>
            {row.title} · {group?.title ?? t('common.detail')}
          </strong>
          <IconButton label={t('common.collapse')} onClick={() => setExpanded(null)}>
            <X size={16} />
          </IconButton>
        </header>
        {!group && (
          <RowDetails
            row={row}
            columns={all}
            targets={targets}
            busy={busy}
            save={save}
            edit={(editor) => open({ type: 'mcp', editor })}
            removeLibrary={() => remove(row, null)}
            sync={(source) => deploy({ rows: [row], initial: [], replace: true, source })}
          />
        )}
        <div className="cx-inline-targets">
          {physicalGroups(list, kind).map((items) => {
            const site = items[0];
            const names = expandImpact(site, targets, kind)
              .map((item) => targetName(item, all))
              .join(' / ');
            const placement = row.sites.get(site.targetId);
            const path =
              placement && 'skillPath' in placement ? placement.skillPath : targetPath(site, kind);
            const detail = site.readError || [status(row, site), path].filter(Boolean).join(' · ');
            return (
              <div className="cx-site" key={site.targetId}>
                <PlatformIcon name={site.platformKey} size={17} />
                <div className="cx-wide">
                  <span className="cx-truncate" title={names}>
                    {names}
                  </span>
                  <small className="cx-truncate" title={detail}>
                    {detail}
                  </small>
                </div>
                {items.length > 1 && (
                  <FolderSymlink
                    size={15}
                    aria-label={t('clientExtensions.skills.sharedGroupBadge', { count: items.length })}
                  />
                )}
                {control(row, site)}
                {mcp && row.sites.has(site.targetId) && !site.mcpReadOnly && (
                  <IconButton
                    label={t('clientExtensions.library.removeFromClients') + ' · ' + names}
                    disabled={busy}
                    onClick={() => remove(row, site)}
                  >
                    <Trash2 size={14} />
                  </IconButton>
                )}
              </div>
            );
          })}
        </div>
      </div>
    );
  }

  const add = () => open(mcp ? { type: 'mcp', editor: { create: true } } : { type: 'skills' });
  const platformOptions = [
    { value: '', label: t('clientExtensions.matrix.platforms'), leadingIcon: <Layers3 size={16} /> },
    ...all.map((col) => ({
      value: col.key,
      label: col.title,
      leadingIcon: <PlatformIcon name={col.key} size={16} />,
      badge: (
        <small>
          {col.detected
            ? col.targets.length > 1
              ? col.targets.length
              : ''
            : t('clientExtensions.common.notDetected')}
        </small>
      ),
    })),
  ];
  const titleCell = t(mcp ? 'clientExtensions.matrix.services' : 'clientExtensions.skills.pageTitle');
  const unavailable = error || (!modal && dialogError);
  return (
    <main className="main-content cx-page" aria-label={heading}>
      <header className="cx-toolbar">
        <div className="cx-caption">
          {mcp ? <PlugZap size={22} /> : <Blocks size={22} />}
          <h1>{heading}</h1>
          <span>{rows.length}</span>
        </div>
        <div className="cx-actions">
          <IconButton
            label={t('common.refresh')}
            onClick={() => void refresh()}
            disabled={reading || busy}
          >
            <RefreshCw size={16} className={reading ? 'cx-spin' : ''} />
          </IconButton>
          <button type="button" className="btn btn-primary" onClick={add} disabled={busy}>
            <Plus size={16} />
            <span className="cx-truncate">
              {t(mcp ? 'clientExtensions.mcp.addServer' : 'clientExtensions.matrix.addSkill')}
            </span>
          </button>
        </div>
      </header>
      {!focused && rows.length > 0 && (
        <ResultSegments<typeof activity> name={t('common.status')} value={activity}
          onChange={value => { setActivity(value); resetRows(); }} items={[
            { value: 'all', label: t('accounts.filters.all'), count: matching.length },
            { value: 'active', label: t(mcp ? 'common.enabled' : 'clientExtensions.matrix.installed'), count: activeRows },
            { value: 'inactive', label: t(mcp ? 'workspaceUi.notEnabled' : 'clientExtensions.status.notInstalled'), count: matching.length - activeRows },
          ]} />
      )}
      <section className="cx-sheet">
        <div className="cx-tools">
          <label className="cx-search">
            <Search size={16} />
            <input
              type="search"
              value={query}
              onChange={(e) => {
                setQuery(e.target.value);
                resetRows();
              }}
              aria-label={t('common.search')}
              placeholder={t('clientExtensions.common.searchPlaceholder')}
            />
          </label>
          <div className="cx-tools-end">
            {!mcp && (
              <SingleSelectDropdown
                className="cx-picker cx-sort-picker"
                ariaLabel={t('common.shared.sortLabel')}
                variant="compact"
                menuWidth={230}
                value={skillOrder}
                options={[
                  { value: 'name', label: t('common.shared.sort.name') },
                  { value: 'installed', label: t('clientExtensions.matrix.installedFirst') },
                  { value: 'platforms', label: t('clientExtensions.matrix.mostPlatforms') },
                ]}
                onChange={(value) => {
                  setSkillOrder(value as SkillOrder);
                  setPage(0);
                  setExpanded(null);
                }}
              />
            )}
            {focused && (
              <IconButton label={t('clientExtensions.matrix.platforms')} onClick={() => focus('')}>
                <ChevronLeft size={16} />
              </IconButton>
            )}
            <SingleSelectDropdown
              className="cx-picker cx-platform-picker"
              options={platformOptions}
              value={focused?.key ?? ''}
              variant="compact"
              onChange={focus}
              menuWidth={275}
              ariaLabel={t('clientExtensions.matrix.platforms')}
              search={{
                label: t('common.search'),
                emptyLabel: t('clientExtensions.common.noMatchingTitle'),
              }}
            />
            {focused && (
              <button
                type="button"
                className="cx-filter"
                aria-pressed={onlyOn}
                onClick={() => {
                  setOnlyOn(!onlyOn);
                  resetRows();
                }}
              >
                <span className="cx-truncate">
                  {t(mcp ? 'common.enabled' : 'clientExtensions.matrix.installed')}
                </span>
              </button>
            )}
            <button
              type="button"
              className="cx-filter"
              aria-pressed={diff}
              aria-label={`${t('clientExtensions.matrix.different')} ${diffCount}`}
              title={t('clientExtensions.status.variantConflict')}
              onClick={() => {
                setDiff(!diff);
                resetRows();
              }}
            >
              <GitCompareArrows size={15} />
              <span className="cx-truncate">{t('clientExtensions.matrix.diffFilter')}</span>
              {diffCount}
            </button>
            <IconButton
              label={t('clientExtensions.matrix.columns')}
              onClick={() => open({ type: 'layout' })}
            >
              <Columns3 size={16} />
            </IconButton>
          </div>
        </div>
        {!!selection.length && (
          <div className="cx-batch">
            <span>{t('clientExtensions.matrix.selected', { count: selection.length })}</span>
            <button type="button" className="cx-text" onClick={() => setChecked([])}>
              {t('common.clearAll')}
            </button>
            <button
              type="button"
              className="btn btn-primary btn-sm"
              disabled={busy}
              onClick={() =>
                deploy({
                  rows: selection,
                  initial: focused?.targets.length === 1 ? focused.targets : [],
                  replace: false,
                })
              }
            >
              {t(mcp ? 'clientExtensions.matrix.enableTo' : 'clientExtensions.matrix.installTo')}
            </button>
          </div>
        )}
        {!!unavailable && (
          <div role="alert" className="cx-error">
            <AlertTriangle size={16} />
            <span>{unavailable}</span>
            <IconButton
              label={t('common.retry')}
              onClick={() => {
                clearDialogError();
                void refresh();
              }}
            >
              <RefreshCw size={14} />
            </IconButton>
            <IconButton
              label={t('common.close')}
              onClick={() => {
                clearError();
                clearDialogError();
              }}
            >
              <X size={15} />
            </IconButton>
          </div>
        )}
        <ReloadNotice kind={kind} columns={all} />
        {!!data?.warnings.length && (
          <details className="cx-warnings">
            <summary>
              <AlertTriangle size={14} />
              {t('clientExtensions.common.warningsTitle')} · {data.warnings.length}
            </summary>
            <div>{data.warnings.join('\n')}</div>
          </details>
        )}
        <div ref={scroll} className="cx-scroll" aria-busy={busy || reading}>
          {data && (
            <table className="cx-matrix" aria-label={noun}>
              <colgroup>
                <col className={columns.length === 1 ? 'cx-single' : 'cx-first'} />
                {columns.map((c) => (
                  <col key={c.key} />
                ))}
              </colgroup>
              <thead>
                <tr>
                  <th scope="col">
                    <div className="cx-resource">
                      <CheckBox
                        title={t('common.selectAll')}
                        disabled={!filtered.length}
                        checked={
                          selection.length === 0
                            ? false
                            : selection.length === filtered.length
                              ? true
                              : 'mixed'
                        }
                        onClick={() =>
                          setChecked(
                            selection.length === filtered.length ? [] : filtered.map((r) => r.id),
                          )
                        }
                      />
                      <span className="cx-truncate" title={titleCell}>
                        {titleCell}
                      </span>
                      {!focused && !columns.length && (
                        <button className="cx-text" onClick={() => open({ type: 'layout' })}>
                          {t('clientExtensions.matrix.columns')}
                        </button>
                      )}
                    </div>
                  </th>
                  {columns.map((col) => {
                    const label =
                      col.title + (col.targets.length > 1 && !focused ? ' · ' + col.targets.length : '');
                    return (
                      <th scope="col" key={col.key}>
                        <button
                          type="button"
                          className="cx-col"
                          title={label + ' · ' + targetPath(col.targets[0], kind)}
                          onClick={() => focus(focused ? '' : col.key)}
                        >
                          <PlatformIcon name={col.targets[0].platformKey} size={17} />
                          <span className="cx-truncate">{label}</span>
                          {focused ? (
                            col.targets.length > 1 && <FolderSymlink size={14} />
                          ) : selectedLayout.pinned.includes(col.key) ? (
                            <Pin size={12} />
                          ) : (
                            <ChevronRight size={13} />
                          )}
                        </button>
                      </th>
                    );
                  })}
                </tr>
              </thead>
              <tbody>
                {displayed.map((row) => (
                  <MatrixRow
                    key={row.id}
                    row={row}
                    checked={checkedSet.has(row.id)}
                    onSelect={() =>
                      setChecked((prev) =>
                        prev.includes(row.id) ? prev.filter((id) => id !== row.id) : prev.concat(row.id),
                      )
                    }
                    onExpand={() => expand(row, '')}
                    expanded={expanded?.id === row.id}
                    columns={columns}
                    focused={!!focused}
                    control={control}
                    groupControl={groupControl}
                    status={status}
                    details={inline(row)}
                  />
                ))}
              </tbody>
            </table>
          )}
          {!data && reading ? (
            <div className="cx-empty" role="status">
              <Loader2 size={20} className="cx-spin" />
              {t('common.loading')}
            </div>
          ) : data && rows.length === 0 ? (
            <div className="cx-empty" role="status">
              {mcp ? <PlugZap size={24} /> : <Blocks size={24} />}
              <strong>{t(mcp ? 'clientExtensions.common.emptyMcp' : 'clientExtensions.common.emptySkills')}</strong>
              <button type="button" className="cx-text" onClick={add} disabled={busy}>
                {t(mcp ? 'clientExtensions.mcp.addServer' : 'clientExtensions.matrix.addSkill')}
              </button>
            </div>
          ) : (
            data &&
            !displayed.length && (
              <div className="cx-empty" role="status">
                <Search size={24} />
                <strong>{t('clientExtensions.common.noMatchingTitle')}</strong>
                <button
                  className="cx-text"
                  onClick={() => {
                    setQuery('');
                    setDiff(false);
                    setActivity('all');
                    setOnlyOn(false);
                    resetRows();
                  }}
                >
                  {t('clientExtensions.common.resetFilters')}
                </button>
              </div>
            )
          )}
        </div>
        <footer className="cx-foot">
          <div className="cx-legend">
            {busy ? (
              <span role="status">
                <Loader2 size={14} className="cx-spin" />
                {t('common.processing')}
              </span>
            ) : (
              <>
                <span>
                  {mcp ? <i className="cx-track cx-on" /> : <Check size={15} />}
                  {t(mcp ? 'common.enabled' : 'clientExtensions.matrix.installed')}
                </span>
                {mcp && (
                  <span>
                    <i className="cx-track" />
                    {t('clientExtensions.status.disabled')}
                  </span>
                )}
                <span>
                  <Plus size={14} />
                  {t(
                    mcp ? 'clientExtensions.matrix.unconfigured' : 'clientExtensions.status.notInstalled',
                  )}
                </span>
              </>
            )}
            <span
              className="cx-hint"
              title={t(
                mcp
                  ? 'clientExtensions.mcp.runtimeBoundaryNote'
                  : 'clientExtensions.skills.sharedBoundaryNote',
              )}
            >
              <CircleHelp size={14} />
              {t('clientExtensions.matrix.ratio', {
                state: t(mcp ? 'common.enabled' : 'clientExtensions.matrix.installed'),
              })}
            </span>
          </div>
          <div className="cx-navigation">
            <Pager label={noun} pages={pages} index={index} onChange={setPage} />
            <Pager
              label={t('clientExtensions.matrix.columns')}
              pages={windowed.pages}
              index={windowed.index}
              onChange={setStart}
            />
          </div>
        </footer>
      </section>
      {modal?.type === 'layout' && (
        <PlatformLayout
          columns={all}
          layout={selectedLayout}
          onClose={close}
          onSave={(settings) => {
            localStorage.setItem(storage, JSON.stringify(settings));
            setLayout(settings);
            focus('');
            close();
          }}
        />
      )}
      {modal?.type === 'mcp' && <McpEditor {...shared} editor={modal.editor} />}
      {modal?.type === 'skills' && <SkillImport {...shared} />}
      {modal?.type === 'deploy' && (
        <DeployDialog
          {...shared}
          plan={modal.plan}
          onApplied={() => {
            setChecked([]);
            close();
          }}
        />
      )}
      {modal?.type === 'remove' && <RemoveDialog {...shared} row={modal.row} site={modal.site} />}
    </main>
  );
}

function MatrixRow({
  row,
  checked,
  onSelect,
  onExpand,
  expanded,
  columns,
  focused,
  control,
  groupControl,
  status,
  details,
}: {
  row: Row;
  checked: boolean;
  onSelect: () => void;
  onExpand: () => void;
  expanded: boolean;
  columns: Column[];
  focused: boolean;
  control: (row: Row, t: Target) => React.ReactNode;
  groupControl: (row: Row, col: Column) => React.ReactNode;
  status: (row: Row, t: Target) => string;
  details: React.ReactNode;
}) {
  const { t } = useTranslation();
  const { entry } = row;
  const type = 'serverId' in entry ? entry.canonicalSpec.transport : null;
  const meta = entry.isBuiltin
    ? t('clientExtensions.common.builtin')
    : type
      ? type.toUpperCase()
      : entry.inLibrary
        ? t('clientExtensions.library.title')
        : t('clientExtensions.library.clientOnly');
  const Icon = entry.isBuiltin ? PlugZap : type === 'stdio' ? Terminal : type ? Globe2 : FileCode2;
  const [prefix, suffix] = splitMatrixTitle(row.title);
  const sub = [
    row.differs ? t('clientExtensions.matrix.different') : meta,
    t('clientExtensions.matrix.platformCount', { count: row.platformCount }),
  ].join(' · ');
  return (
    <>
      <tr className={'cx-entry' + (expanded || checked ? ' cx-selected' : '')}>
        <th scope="row">
          <div className="cx-resource">
            <CheckBox checked={checked} title={row.title} onClick={onSelect} />
            <button
              type="button"
              className="cx-name"
              aria-expanded={expanded}
              aria-label={row.title + ' · ' + sub}
              title={row.title + ' · ' + row.id + ' · ' + sub}
              onClick={onExpand}
            >
              <span className="cx-art">
                <Icon size={17} />
              </span>
              <span className="cx-wide">
                <span className="cx-resource-title">
                  <span className="cx-truncate">{prefix}</span>
                  {suffix && <span className="cx-resource-suffix">{suffix}</span>}
                </span>
                <small className={'cx-truncate' + (row.differs ? ' cx-amber' : '')}>{sub}</small>
              </span>
            </button>
          </div>
        </th>
        {columns.map((col) => {
          const site = col.targets[0];
          return (
            <td key={col.key}>
              <div className="cx-cell">
                {focused && columns.length === 1 && (
                  <small className="cx-truncate">{status(row, site)}</small>
                )}
                {!focused && col.targets.length > 1 ? groupControl(row, col) : control(row, site)}
              </div>
            </td>
          );
        })}
      </tr>
      {details && (
        <tr>
          <td colSpan={columns.length + 1}>{details}</td>
        </tr>
      )}
    </>
  );
}
